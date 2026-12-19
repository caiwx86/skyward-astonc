//! An adb of the recovery's own over the WLAN.
//!
//! The stock adbd in this recovery is started by init for the USB gadget
//! alone and has no TCP mode of its own, so a computer that can reach the
//! phone over the air gets its shell from here instead. The transport is
//! the one `adb connect` speaks: a CNXN handshake, OPEN for a service,
//! WRTE/OKAY/CLSE for its bytes, and the sync protocol inside `sync:`.
//!
//! A computer is let in only after it has sent the PIN the pages show to
//! this same port (`SKYWARD <pin>`), which pairs its address for the rest
//! of the bundle's turn. The USB adbd is never touched.

use crate::serve::{note, Gate};
use anyhow::{ensure, Context, Result};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CNXN: u32 = 0x4e584e43;
const OPEN: u32 = 0x4e45504f;
const OKAY: u32 = 0x59414b4f;
const CLSE: u32 = 0x45534c43;
const WRTE: u32 = 0x45545257;

/// The version with 4 KiB payloads and the plain shell and sync protocols,
/// which is all a recovery's wireless shell needs.
const VERSION: u32 = 0x01000000;
const MAX_DATA: usize = 4096;

/// The banner the host reads of the device it connected to.
const BANNER: &str = "device::ro.product.name=ossi;ro.product.model=ossi;ro.product.device=ossi;features=";

/// What a service sends back over the connection: a packet, or the end of
/// the service.
struct Packet {
    command: u32,
    arg0: u32,
    arg1: u32,
    data: Vec<u8>,
}

impl Packet {
    fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(24 + self.data.len());
        for value in [self.command, self.arg0, self.arg1, self.data.len() as u32, sum(&self.data), self.command ^ 0xffff_ffff] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&self.data);
        out
    }
}

fn sum(data: &[u8]) -> u32 {
    data.iter().map(|b| *b as u32).sum()
}

/// One conversation with a computer that has the port. Unpaired computers
/// get only the pairing answer; a paired one gets the adb transport.
pub fn serve(mut stream: TcpStream, from: SocketAddr, gate: &Gate, stop: &AtomicBool) -> Result<()> {
    if !gate.paired(from.ip()) {
        let mut given = [0u8; 64];
        let n = stream.read(&mut given)?;
        let line = String::from_utf8_lossy(&given[..n]);
        let pin = line.trim().strip_prefix("SKYWARD ").unwrap_or("").trim();
        let ok = gate.pair(from.ip(), pin);
        stream.write_all(if ok { b"OK\n" } else { b"NO\n" })?;
        return Ok(());
    }
    session(stream.try_clone()?, from, gate, stop)
}

fn session(mut reader: TcpStream, from: SocketAddr, gate: &Gate, stop: &AtomicBool) -> Result<()> {
    // Hosts keep an idle transport open without saying anything for as
    // long as `adb connect` holds it. A short read timeout lets us check
    // whether the switch went off every second, but is not a reason to
    // take the connection down: the old 30-second timeout dropped an
    // otherwise healthy `adb shell` session after half a minute of quiet.
    let _ = reader.set_read_timeout(Some(Duration::from_secs(1)));
    let writer = Arc::new(Mutex::new(reader.try_clone()?));
    send(&writer, Packet { command: CNXN, arg0: VERSION, arg1: MAX_DATA as u32, data: BANNER.as_bytes().to_vec() })?;
    let (tx, rx) = mpsc::channel::<Packet>();
    let out = Arc::clone(&writer);
    let writing = thread::Builder::new().name("skyward-adb-write".into()).spawn(move || {
        for packet in rx {
            if send(&out, packet).is_err() {
                break;
            }
        }
    })?;
    let mut services: HashMap<u32, mpsc::Sender<Vec<u8>>> = HashMap::new();
    let mut next_id = 1u32;
    let mut head = [0u8; 24];
    while !stop.load(Ordering::Relaxed) && !gate.expired() {
        match reader.read_exact(&mut head) {
            Ok(()) => {}
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(_) => break,
        }
        let command = word(&head, 0);
        let arg0 = word(&head, 4);
        let arg1 = word(&head, 8);
        let length = word(&head, 12) as usize;
        if command ^ 0xffff_ffff != word(&head, 20) || length > MAX_DATA * 64 {
            break;
        }
        let mut data = vec![0u8; length];
        if !data.is_empty() {
            loop {
                match reader.read_exact(&mut data) {
                    Ok(()) => break,
                    // The host writes a header and its payload together,
                    // so a pause here is almost always the switch going
                    // off; do not let a slow read end the transport.
                    Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                        if stop.load(Ordering::Relaxed) || gate.expired() {
                            return Ok(());
                        }
                    }
                    Err(e) => return Err(e.into()),
                }
            }
        }
        match command {
            // A host's adb server restarted and handshook again: streams
            // from the old connection are no longer of any use.
            CNXN => {
                services.clear();
                next_id = 1;
            }
            OKAY => {} // The host's flow control for our WRTE packets.
            OPEN => {
                let id = next_id;
                next_id += 1;
                let service = String::from_utf8_lossy(&data).trim_end_matches('\0').to_string();
                tx.send(Packet { command: OKAY, arg0: id, arg1: arg0, data: Vec::new() })?;
                let (input, incoming) = mpsc::channel::<Vec<u8>>();
                services.insert(id, input);
                let (tx, writer, gate) = (tx.clone(), Arc::clone(&writer), gate_root(gate));
                let _ = thread::Builder::new().name("skyward-adb-service".into()).spawn(move || {
                    let outcome = service_thread(&service, id, arg0, incoming, &tx, &writer, &gate);
                    // CLSE carries our own local id first and the host's
                    // second, exactly as WRTE does; the host looks its
                    // stream up by the second word.
                    let _ = tx.send(Packet { command: CLSE, arg0: id, arg1: arg0, data: Vec::new() });
                    if let Err(e) = outcome {
                        note(&format!("adb service {service}: {e:#}"));
                    }
                });
            }
            WRTE => {
                if let Some(input) = services.get(&arg1) {
                    let _ = input.send(data);
                }
                tx.send(Packet { command: OKAY, arg0: arg1, arg1: arg0, data: Vec::new() })?;
            }
            CLSE => {
                // Only answer a stream we know: echoing a CLSE for an
                // unknown id makes the host and this side close forever.
                if services.remove(&arg1).is_some() {
                    tx.send(Packet { command: CLSE, arg0: arg1, arg1: arg0, data: Vec::new() })?;
                }
            }
            // Anything a newer host offers that this transport does not
            // speak is left alone, not answered by taking the whole
            // connection down.
            _ => {},
        }
    }
    services.clear();
    drop(tx);
    // The writing thread and the service threads let go of their senders
    // once the socket is closed; waiting for them here could hold the
    // bundle's stop for as long as a sync service waits for its host.
    drop(writing);
    let _ = from;
    Ok(())
}

/// What a service needs of the shared gate: the folder it may touch.
fn gate_root(gate: &Gate) -> PathBuf {
    gate.root.clone()
}

fn send(writer: &Arc<Mutex<TcpStream>>, packet: Packet) -> Result<()> {
    let mut stream = writer.lock().expect("the connection is locked");
    stream.write_all(&packet.bytes()).context("write to the adb host")
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

/// Run one service, taking the host's WRTE payloads from `incoming` and
/// giving it ours as WRTE packets.
fn service_thread(
    service: &str,
    id: u32,
    local: u32,
    incoming: mpsc::Receiver<Vec<u8>>,
    tx: &mpsc::Sender<Packet>,
    writer: &Arc<Mutex<TcpStream>>,
    root: &Path,
) -> Result<()> {
    let _ = writer;
    if let Some(command) = service.strip_prefix("shell:").or_else(|| service.strip_prefix("exec:")) {
        shell(command, id, local, incoming, tx)
    } else if service == "sync:" {
        sync_service(id, local, incoming, tx, root)
    } else {
        // An unknown service is closed at once, as a stock adbd does.
        Ok(())
    }
}

fn wrte(tx: &mpsc::Sender<Packet>, id: u32, local: u32, data: Vec<u8>) -> Result<()> {
    tx.send(Packet { command: WRTE, arg0: id, arg1: local, data }).context("the adb host went away")
}

/// `shell:` with a piped `/system/bin/sh`: its output goes to the host, the
/// host's WRTE payloads go to its input.
fn shell(command: &str, id: u32, local: u32, incoming: mpsc::Receiver<Vec<u8>>, tx: &mpsc::Sender<Packet>) -> Result<()> {
    // The shell itself sends its errors to its output, as a stock adbd's
    // shell does; std has no way to merge the two pipes itself.
    // The recovery's own shell on the phone, and the host's when the
    // servers are tried on a computer.
    let program = if Path::new("/system/bin/sh").exists() { "/system/bin/sh" } else { "/bin/sh" };
    let mut child: Child = Command::new(program)
        .arg("-c")
        .arg(format!("{{ {command}; }} 2>&1"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("start the shell")?;
    let mut stdin = child.stdin.take().context("the shell's input")?;
    let sender = tx.clone();
    // The host keeps its side of the stream open until we send CLSE, so
    // nothing closes `incoming` when the command finishes. Give the
    // feeding thread its own stop signal instead of joining a channel
    // that would otherwise never end: a finished shell must be able to
    // reach CLSE while the host is still holding the stream open.
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let feeding = thread::Builder::new().name("skyward-adb-shell-in".into()).spawn(move || {
        loop {
            if done_rx.try_recv().is_ok() {
                break;
            }
            match incoming.recv_timeout(Duration::from_millis(50)) {
                Ok(bytes) => {
                    if stdin.write_all(&bytes).is_err() {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        drop(stdin);
    })?;
    let mut stdout = child.stdout.take().context("the shell's output")?;
    let mut buf = [0u8; MAX_DATA];
    loop {
        let n = stdout.read(&mut buf)?;
        if n == 0 {
            break;
        }
        wrte(&sender, id, local, buf[..n].to_vec())?;
    }
    let _ = done_tx.send(());
    let _ = feeding.join();
    let _ = child.wait();
    drop(sender);
    Ok(())
}

/// The sync protocol within `sync:`, enough for `adb push`, `adb pull`,
/// `adb shell`'s file listing and `adb install`'s temporary copy.
fn sync_service(id: u32, local: u32, incoming: mpsc::Receiver<Vec<u8>>, tx: &mpsc::Sender<Packet>, root: &Path) -> Result<()> {
    let mut stream = ByteStream { incoming, held: Vec::new() };
    loop {
        let mut id_bytes = [0u8; 4];
        if !stream.read(&mut id_bytes)? {
            return Ok(());
        }
        let mut length = [0u8; 4];
        stream.read(&mut length)?;
        let length = u32::from_le_bytes(length) as usize;
        ensure!(length <= 64 * 1024 * 1024, "sync length too large");
        match &id_bytes {
            b"STAT" => {
                let name = stream.take(length)?;
                let path = within(root, &name);
                let mut out = Vec::new();
                // The host reads STAT's answer as a fixed 16 bytes: the
                // four-byte id and mode, size and time, with no length.
                out.extend_from_slice(b"STAT");
                let meta = path.as_ref().and_then(|p| p.metadata().ok());
                let (mode, size, time) = meta.map(|m| (m.permissions().mode(), m.len(), stamp(m.modified().ok()))).unwrap_or((0, 0, 0));
                out.extend_from_slice(&mode.to_le_bytes());
                out.extend_from_slice(&(size as u32).to_le_bytes());
                out.extend_from_slice(&time.to_le_bytes());
                wrte(tx, id, local, out)?;
            }
            b"LIST" => {
                let name = stream.take(length)?;
                let path = within(root, &name);
                let mut out = Vec::new();
                if let Some(path) = path.filter(|p| p.is_dir()) {
                    for entry in fs::read_dir(&path).into_iter().flatten().flatten() {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        let meta = entry.metadata()?;
                        let mut dent = Vec::new();
                        // DENT is id, mode, size, time and a name length,
                        // not a length of the whole packet.
                        dent.extend_from_slice(b"DENT");
                        dent.extend_from_slice(&meta.permissions().mode().to_le_bytes());
                        dent.extend_from_slice(&(meta.len() as u32).to_le_bytes());
                        dent.extend_from_slice(&stamp(meta.modified().ok()).to_le_bytes());
                        dent.extend_from_slice(&(name.len() as u32).to_le_bytes());
                        dent.extend_from_slice(name.as_bytes());
                        out.extend_from_slice(&dent);
                    }
                }
                out.extend_from_slice(b"DONE\0\0\0\0");
                wrte(tx, id, local, out)?;
            }
            b"SEND" => {
                let asked = stream.take(length)?;
                let text = String::from_utf8_lossy(&asked);
                let (name, mode) = text.split_once(',').unwrap_or((&text, "0644"));
                let path = within(root, name.as_bytes()).context("the destination is outside the shared folder")?;
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut file = File::create(&path)?;
                loop {
                    let mut chunk_id = [0u8; 4];
                    if !stream.read(&mut chunk_id)? {
                        break;
                    }
                    let mut length = [0u8; 4];
                    stream.read(&mut length)?;
                    let length = u32::from_le_bytes(length) as usize;
                    if &chunk_id == b"DONE" {
                        break;
                    }
                    ensure!(&chunk_id == b"DATA", "sync expected DATA");
                    let bytes = stream.take(length)?;
                    file.write_all(&bytes)?;
                }
                drop(file);
                let mode = u32::from_str_radix(mode, 8).unwrap_or(0o644);
                fs::set_permissions(&path, fs::Permissions::from_mode(mode))?;
                let mut out = Vec::from(b"OKAY".as_slice());
                out.extend_from_slice(&0u32.to_le_bytes());
                wrte(tx, id, local, out)?;
            }
            b"RECV" => {
                let name = stream.take(length)?;
                let path = within(root, &name);
                let mut out = Vec::new();
                match path.filter(|p| p.is_file()) {
                    None => {
                        let text = b"No such file";
                        out.extend_from_slice(b"FAIL");
                        out.extend_from_slice(&(text.len() as u32).to_le_bytes());
                        out.extend_from_slice(text);
                    }
                    Some(path) => {
                        let mut file = File::open(&path)?;
                        let mut buf = [0u8; MAX_DATA];
                        loop {
                            let n = file.read(&mut buf)?;
                            if n == 0 {
                                break;
                            }
                            out.extend_from_slice(b"DATA");
                            out.extend_from_slice(&(n as u32).to_le_bytes());
                            out.extend_from_slice(&buf[..n]);
                            if out.len() >= MAX_DATA {
                                wrte(tx, id, local, std::mem::take(&mut out))?;
                            }
                        }
                        out.extend_from_slice(b"DONE\0\0\0\0");
                        out.extend_from_slice(b"OKAY\0\0\0\0");
                    }
                }
                wrte(tx, id, local, out)?;
            }
            b"QUIT" => return Ok(()),
            _ => return Ok(()),
        }
    }
}

/// A byte stream over the WRTE payloads a service is given.
struct ByteStream {
    incoming: mpsc::Receiver<Vec<u8>>,
    held: Vec<u8>,
}

impl ByteStream {
    fn read(&mut self, into: &mut [u8]) -> Result<bool> {
        let mut filled = 0;
        while filled < into.len() {
            if !self.held.is_empty() {
                let n = self.held.len().min(into.len() - filled);
                into[filled..filled + n].copy_from_slice(&self.held[..n]);
                self.held.drain(..n);
                filled += n;
                continue;
            }
            match self.incoming.recv_timeout(Duration::from_secs(120)) {
                Ok(bytes) => self.held = bytes,
                Err(_) => return Ok(false),
            }
        }
        Ok(true)
    }

    fn take(&mut self, length: usize) -> Result<Vec<u8>> {
        let mut out = vec![0u8; length];
        ensure!(self.read(&mut out)?, "the sync stream ended early");
        Ok(out)
    }
}

/// A name a sync command gives, kept under the shared folder. `adb push`
/// and `adb pull` name the folder by its path on the phone (`/sdcard/...`),
/// while this service holds it as its own root: take that prefix off so
/// the two agree on where a file goes.
fn within(root: &Path, asked: &[u8]) -> Option<PathBuf> {
    let text = String::from_utf8_lossy(asked);
    let mut asked = text.as_ref();
    let shown = root.to_string_lossy();
    if let Some(rest) = asked.strip_prefix(shown.as_ref())
        && (rest.is_empty() || rest.starts_with('/'))
    {
        asked = rest.trim_start_matches('/');
    }
    let mut path = root.to_path_buf();
    for part in Path::new(asked).components() {
        match part {
            std::path::Component::Normal(name) => path.push(name),
            std::path::Component::ParentDir if path != root => {
                path.pop();
            }
            _ => {}
        }
    }
    path.starts_with(root).then_some(path)
}

fn stamp(at: Option<SystemTime>) -> u32 {
    at.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as u32).unwrap_or(0)
}

/// Host-side helpers the pages' tests use to check the pairing words.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_is_written_the_way_the_host_reads_it() {
        let packet = Packet { command: WRTE, arg0: 7, arg1: 9, data: b"hello".to_vec() };
        let bytes = packet.bytes();
        assert_eq!(&bytes[..4], &WRTE.to_le_bytes());
        assert_eq!(word(&bytes, 4), 7);
        assert_eq!(word(&bytes, 8), 9);
        assert_eq!(word(&bytes, 12), 5);
        assert_eq!(word(&bytes, 16), b"hello".iter().map(|b| *b as u32).sum::<u32>());
        assert_eq!(word(&bytes, 20), WRTE ^ 0xffff_ffff);
        assert_eq!(&bytes[24..], b"hello");
    }

    #[test]
    fn a_sync_name_cannot_leave_the_shared_folder() {
        let root = Path::new("/sdcard");
        assert_eq!(within(root, b"a/b"), Some(root.join("a/b")));
        assert_eq!(within(root, b"../../etc"), Some(root.join("etc")));
        assert_eq!(within(root, b"/a/../b"), Some(root.join("b")));
        assert_eq!(within(root, b"/sdcard/a/b"), Some(root.join("a/b")), "adb names the shared folder by its own path");
        assert_eq!(within(root, b"/sdcard"), Some(root.to_path_buf()));
        assert_eq!(within(root, b"/sdcardish/a"), Some(root.join("sdcardish/a")), "a lookalike is an ordinary name");
    }
}
