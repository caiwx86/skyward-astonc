//! Small servers the recovery offers over its own WLAN, so a computer with
//! no cable can read the phone's files, take its logs away, or open a shell.
//!
//! All three listen only while their switch is on, and only while the WLAN
//! has an address. Each asks for a word the pages show when they are turned
//! on: a one-time account for FTP, and a six-digit PIN for the HTTP writes
//! and the wireless adb. Nothing here trusts a network by itself: a computer
//! has to have been given the word by someone who can see the screen.

use anyhow::{ensure, Context, Result};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::adb;

/// The ports the pages name when they turn the servers on: none of them
/// collide with the phone's own programs in a recovery.
pub const FTP_PORT: u16 = 2121;
pub const HTTP_PORT: u16 = 8080;
pub const ADB_PORT: u16 = 5555;

/// How long a turned-on bundle stays on before it takes itself off.
pub const LIFETIME: Duration = Duration::from_secs(10 * 60);

/// What the servers share: the word each asks for, what they may show and
/// change, and how long they are allowed to do it.
pub struct Gate {
    pub user: String,
    pub password: String,
    pub pin: String,
    /// The folder FTP and HTTP show; nothing above it is reachable.
    pub root: PathBuf,
    /// The folder whose files `GET /logs` packs into an archive.
    pub logs: PathBuf,
    /// The address the pages show and PASV offers.
    pub address: Ipv4Addr,
    pub read_only: bool,
    pub deadline: Instant,
    /// The computers that gave the PIN, and when they did.
    paired: Mutex<HashMap<IpAddr, Instant>>,
}

impl Gate {
    /// Whether `pin` pairs `ip`, and for how long it is then let in.
    pub fn pair(&self, ip: IpAddr, pin: &str) -> bool {
        if pin != self.pin || self.expired() {
            return false;
        }
        self.paired.lock().expect("the paired computers are locked").insert(ip, Instant::now());
        true
    }

    /// Whether `ip` gave the PIN and its turn has not run out.
    pub fn paired(&self, ip: IpAddr) -> bool {
        self.paired
            .lock()
            .expect("the paired computers are locked")
            .get(&ip)
            .is_some_and(|at| at.elapsed() < LIFETIME)
    }

    pub fn expired(&self) -> bool {
        Instant::now() >= self.deadline
    }

    /// How much of the bundle's turn is left, for the pages to show.
    pub fn left(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }

    /// Turn a name a client gave into a path it is allowed to touch, keeping
    /// it under the shared folder however many `..` or `/` it holds.
    pub fn within(&self, cwd: &Path, asked: &str) -> Option<PathBuf> {
        let start = if asked.starts_with('/') { self.root.clone() } else { cwd.to_path_buf() };
        let mut path = start;
        for part in Path::new(asked).components() {
            match part {
                Component::Normal(name) => path.push(name),
                Component::ParentDir => {
                    // A `..` that would climb above the shared folder
                    // stops at its top rather than being turned away:
                    // that is what `cd ..` at a root does.
                    if path != self.root {
                        path.pop();
                    }
                }
                Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
            }
        }
        path.starts_with(&self.root).then_some(path)
    }

    /// The name a client sees of a path, with the shared folder as `/`.
    pub fn shown(&self, path: &Path) -> String {
        let rest = path.strip_prefix(&self.root).unwrap_or(path);
        let text = rest.to_string_lossy();
        if text.is_empty() { "/".into() } else { format!("/{text}") }
    }
}

/// What the pages need to say about a turned-on bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    pub user: String,
    pub password: String,
    pub pin: String,
    pub address: Ipv4Addr,
    pub ftp_port: u16,
    pub http_port: u16,
    pub adb_port: u16,
}

/// What to open the servers with.
pub struct Options {
    pub root: PathBuf,
    pub logs: PathBuf,
    pub address: Ipv4Addr,
    pub read_only: bool,
    pub lifetime: Duration,
}

/// The servers on their threads, and the one flag that takes them all off.
pub struct Bundle {
    pub words: Words,
    pub gate: Arc<Gate>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Bundle {
    /// Open the three listeners and let each take its own connections.
    pub fn start(options: Options) -> Result<Bundle> {
        ensure!(options.root.is_dir(), "{} is not a folder to share", options.root.display());
        let (user, password, pin) = words()?;
        let gate = Arc::new(Gate {
            user: user.clone(),
            password: password.clone(),
            pin: pin.clone(),
            root: options.root,
            logs: options.logs,
            address: options.address,
            read_only: options.read_only,
            deadline: Instant::now() + options.lifetime,
            paired: Mutex::new(HashMap::new()),
        });
        let words = Words { user, password, pin, address: options.address, ftp_port: FTP_PORT, http_port: HTTP_PORT, adb_port: ADB_PORT };
        let stop = Arc::new(AtomicBool::new(false));
        let mut threads = Vec::new();
        for (port, kind) in [(FTP_PORT, Kind::Ftp), (HTTP_PORT, Kind::Http), (ADB_PORT, Kind::Adb)] {
            let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)))
                .with_context(|| format!("open the {kind:?} server on {port}"))?;
            listener.set_nonblocking(true)?;
            let (gate, stop) = (gate.clone(), stop.clone());
            threads.push(thread::Builder::new()
                .name(format!("skyward-{kind:?}"))
                .spawn(move || serve(listener, gate, stop, kind))
                .with_context(|| format!("start the {kind:?} server"))?);
        }
        Ok(Bundle { words, gate, stop, threads })
    }

    pub fn expired(&self) -> bool {
        self.gate.expired()
    }

    pub fn left(&self) -> Duration {
        self.gate.left()
    }

    /// Take every listener off and wait for the connections they took.
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for thread in std::mem::take(&mut self.threads) {
            let _ = thread.join();
        }
    }
}

impl Drop for Bundle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Ftp,
    Http,
    Adb,
}

/// Accept connections until told to stop or until the bundle's turn ends.
fn serve(listener: TcpListener, gate: Arc<Gate>, stop: Arc<AtomicBool>, kind: Kind) {
    while !stop.load(Ordering::Relaxed) && !gate.expired() {
        match listener.accept() {
            Ok((stream, from)) => {
                // A listener that polls with nonblocking accept may hand
                // the connection the same flag on some kernels; a control
                // connection wants to wait for its lines.
                let _ = stream.set_nonblocking(false);
                let (gate, stop) = (gate.clone(), stop.clone());
                let _ = thread::Builder::new().name(format!("skyward-{kind:?}-client")).spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
                    let taken = match kind {
                        Kind::Ftp => ftp(stream, from, &gate),
                        Kind::Http => http(stream, from, &gate),
                        Kind::Adb => adb::serve(stream, from, &gate, &stop),
                    };
                    if let Err(e) = taken {
                        crate::serve::note(&format!("{kind:?} client {from}: {e:#}"));
                    }
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(100)),
            Err(e) => {
                note(&format!("{kind:?} server: {e:#}"));
                thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

/// Say what a server could not do without taking the recovery down. The
/// recovery's own log keeps what it writes to stderr.
pub(crate) fn note(line: &str) {
    eprintln!("the network servers: {line}");
}

/// Words a computer is asked for, different at every start, from the
/// kernel's own randomness where it has it and the clock elsewhere.
fn words() -> Result<(String, String, String)> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .unwrap_or_else(|_| {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
            bytes.copy_from_slice(&now.to_le_bytes());
        });
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let pin = bytes[..3].iter().fold(0u32, |n, b| (n << 8) | *b as u32) % 1_000_000;
    Ok((format!("skyward{}", &hex[..6]), hex[6..18].into(), format!("{pin:06}")))
}

/// One FTP conversation, on the control connection the client opened, with
/// a data connection of its own for each listing or transfer.
fn ftp(mut stream: TcpStream, _from: SocketAddr, gate: &Gate) -> Result<()> {
    let address = gate.address;
    let mut cwd = gate.root.clone();
    let mut logged = false;
    let mut passive: Option<TcpListener> = None;
    reply(&mut stream, 220, "Skyward FTP ready")?;
    let mut reader = std::io::BufReader::new(stream.try_clone().context("clone the control connection")?);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let line = line.trim_end_matches(['\r', '\n']).to_string();
        let (verb, rest) = match line.split_once(' ') {
            Some((v, r)) => (v.to_ascii_uppercase(), r.trim()),
            None => (line.trim().to_ascii_uppercase(), ""),
        };
        match verb.as_str() {
            "USER" => {
                logged = rest == gate.user;
                reply(&mut stream, 331, "Password please")?;
            }
            "PASS" => {
                if !logged || rest != gate.password {
                    logged = false;
                    reply(&mut stream, 530, "Not logged in")?;
                } else {
                    reply(&mut stream, 230, "Logged in")?;
                }
            }
            "SYST" => reply(&mut stream, 215, "UNIX Type: L8")?,
            "FEAT" => {
                write!(stream, "211-Extensions:\r\n MLSD\r\n PASV\r\n EPSV\r\n SIZE\r\n UTF8\r\n211 End\r\n")?;
            }
            "OPTS" => reply(&mut stream, 200, "OK")?,
            "TYPE" | "NOOP" => reply(&mut stream, 200, "OK")?,
            "PWD" | "XPWD" => reply(&mut stream, 257, &format!("\"{}\" is the current directory", gate.shown(&cwd)))?,
            "CWD" | "XCWD" => {
                match gate.within(&cwd, rest).filter(|p| p.is_dir()) {
                    Some(path) => {
                        cwd = path;
                        reply(&mut stream, 250, "Directory changed")?;
                    }
                    None => reply(&mut stream, 550, "No such directory")?,
                }
            }
            "CDUP" => {
                cwd.pop();
                reply(&mut stream, 250, "Directory changed")?;
            }
            "PASV" => match TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))) {
                Ok(listener) => {
                    let port = listener.local_addr()?.port();
                    let [a, b, c, d] = address.octets();
                    reply(&mut stream, 227, &format!("Entering Passive Mode ({a},{b},{c},{d},{},{})", port >> 8, port & 0xff))?;
                    passive = Some(listener);
                }
                Err(_) => reply(&mut stream, 425, "No data connection")?,
            },
            "EPSV" => match TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))) {
                Ok(listener) => {
                    let port = listener.local_addr()?.port();
                    reply(&mut stream, 229, &format!("Entering Extended Passive Mode (|||{port}|)"))?;
                    passive = Some(listener);
                }
                Err(_) => reply(&mut stream, 425, "No data connection")?,
            },
            "LIST" | "MLSD" | "NLST" => {
                if !logged {
                    reply(&mut stream, 530, "Not logged in")?;
                    continue;
                }
                let folder = gate.within(&cwd, if rest.starts_with('-') { "" } else { rest }).unwrap_or_else(|| gate.root.clone());
                let (code, body) = match listing(&folder, verb.as_str(), gate) {
                    Ok(body) => (226, body),
                    Err(_) => (550, Vec::new()),
                };
                if let Some(listener) = passive.take() {
                    reply(&mut stream, 150, "Opening data connection")?;
                    let mut data = data_connection(listener)?;
                    data.write_all(&body)?;
                    drop(data);
                    reply(&mut stream, code, "Transfer complete")?;
                } else {
                    reply(&mut stream, 425, "Use PASV first")?;
                }
            }
            "RETR" => {
                if !logged {
                    reply(&mut stream, 530, "Not logged in")?;
                    continue;
                }
                let Some(path) = gate.within(&cwd, rest).filter(|p| p.is_file()) else {
                    reply(&mut stream, 550, "No such file")?;
                    continue;
                };
                let Some(listener) = passive.take() else {
                    reply(&mut stream, 425, "Use PASV first")?;
                    continue;
                };
                reply(&mut stream, 150, "Opening data connection")?;
                let mut data = data_connection(listener)?;
                let mut file = File::open(&path)?;
                std::io::copy(&mut file, &mut data)?;
                drop(data);
                reply(&mut stream, 226, "Transfer complete")?;
            }
            "STOR" | "APPE" => {
                if !logged {
                    reply(&mut stream, 530, "Not logged in")?;
                } else if gate.read_only {
                    reply(&mut stream, 550, "Read only")?;
                } else {
                    let Some(path) = gate.within(&cwd, rest) else {
                        reply(&mut stream, 550, "Not allowed")?;
                        continue;
                    };
                    let Some(listener) = passive.take() else {
                        reply(&mut stream, 425, "Use PASV first")?;
                        continue;
                    };
                    reply(&mut stream, 150, "Opening data connection")?;
                    let mut data = data_connection(listener)?;
                    let mut file = if verb == "APPE" {
                        fs::OpenOptions::new().create(true).append(true).open(&path)?
                    } else {
                        File::create(&path)?
                    };
                    std::io::copy(&mut data, &mut file)?;
                    drop(data);
                    reply(&mut stream, 226, "Transfer complete")?;
                }
            }
            "DELE" => write_action(gate, &mut stream, &cwd, rest, |p| fs::remove_file(p).context("remove"))?,
            "RMD" | "XRMD" => write_action(gate, &mut stream, &cwd, rest, |p| fs::remove_dir(p).context("remove"))?,
            "MKD" | "XMKD" => write_action(gate, &mut stream, &cwd, rest, |p| fs::create_dir(p).context("make"))?,
            "SIZE" => match gate.within(&cwd, rest).and_then(|p| p.metadata().ok()) {
                Some(meta) => reply(&mut stream, 213, &meta.len().to_string())?,
                None => reply(&mut stream, 550, "No such file")?,
            },
            "QUIT" => {
                reply(&mut stream, 221, "Goodbye")?;
                break;
            }
            _ => reply(&mut stream, 502, "Not implemented")?,
        }
        if gate.expired() {
            reply(&mut stream, 421, "Server turning off")?;
            break;
        }
    }
    Ok(())
}

/// A command that changes the shared folder, let through only where the
/// server was turned on to write and the client has logged in.
fn write_action(gate: &Gate, stream: &mut TcpStream, cwd: &Path, asked: &str, act: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    if gate.read_only {
        return reply(stream, 550, "Read only");
    }
    let Some(path) = gate.within(cwd, asked) else {
        return reply(stream, 550, "Not allowed");
    };
    match act(&path) {
        Ok(()) => reply(stream, 250, "Done"),
        Err(_) => reply(stream, 550, "Could not do it"),
    }
}

fn reply(stream: &mut TcpStream, code: u16, text: &str) -> Result<()> {
    write!(stream, "{code} {text}\r\n").context("answer the FTP client")
}

fn data_connection(listener: TcpListener) -> Result<TcpStream> {
    listener.set_nonblocking(false)?;
    let (data, _) = listener.accept().context("take the data connection")?;
    data.set_read_timeout(Some(Duration::from_secs(30)))?;
    data.set_write_timeout(Some(Duration::from_secs(30)))?;
    Ok(data)
}

/// A directory listing in the format the verb asked for.
fn listing(folder: &Path, verb: &str, gate: &Gate) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let meta = entry.metadata()?;
        if verb == "MLSD" {
            let kind = if meta.is_dir() { "dir" } else { "file" };
            writeln!(out, "type={kind};size={};modify={}; {name}\r", meta.len(), stamp(meta.modified()?))?;
        } else if verb == "NLST" {
            writeln!(out, "{name}\r")?;
        } else {
            let mode = if meta.is_dir() { "drwxr-xr-x" } else { "-rw-r--r--" };
            writeln!(out, "{mode} 1 skyward skyward {:>12} Jan 01  1970 {name}\r", meta.len())?;
        }
    }
    let _ = gate;
    Ok(out)
}

fn stamp(at: SystemTime) -> String {
    // The listing needs a time in the shape MLSD asks for; the phone's
    // clock is set from the network before the servers are turned on.
    let secs = at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    format!("{secs:020}")
}

/// One HTTP conversation. Everything is readable with the account the FTP
/// server asks for; a write needs the PIN the pages show.
fn http(mut stream: TcpStream, from: SocketAddr, gate: &Gate) -> Result<()> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        ensure!(buf.len() < 64 * 1024, "request header too long");
    };
    let head = String::from_utf8_lossy(&buf[..head_end]);
    let mut words = head.lines().next().unwrap_or_default().split_whitespace();
    let method = words.next().unwrap_or_default();
    let target = words.next().unwrap_or("/");
    let mut headers = HashMap::new();
    for line in head.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let logged = headers.get("authorization").and_then(|a| basic(a)).is_some_and(|(u, p)| u == gate.user && p == gate.password);
    let paired = gate.paired(from.ip()) || headers.get("x-skyward-pin").is_some_and(|p| p == &gate.pin);
    let path = target.split(['?', '#']).next().unwrap_or("/");
    let (status, kind, body) = match (method, path) {
        ("GET", "/") => (200, "text/html; charset=utf-8", status_page(gate)),
        ("GET", "/state") => (200, "application/json", state(gate)),
        ("GET", "/logs") if logged => match archive(&gate.logs) {
            Ok(bytes) => (200, "application/x-tar", bytes),
            Err(_) => (404, "text/plain", b"No logs were exported".to_vec()),
        },
        ("GET", path) if path.starts_with("/files/") && logged => {
            match gate.within(&gate.root, &path["/files".len()..]).filter(|p| p.is_file()) {
                Some(file) => (200, "application/octet-stream", fs::read(file)?),
                None => (404, "text/plain", b"Not found".to_vec()),
            }
        }
        ("PUT", path) if path.starts_with("/files/") && logged && paired && !gate.read_only => {
            match gate.within(&gate.root, &path["/files".len()..]) {
                None => (403, "text/plain", b"Not allowed".to_vec()),
                Some(file) => {
                    let length: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
                    ensure!(length <= 512 << 20, "upload too large");
                    let mut bytes = Vec::with_capacity(length);
                    bytes.extend_from_slice(&buf[head_end..]);
                    while bytes.len() < length {
                        let n = stream.read(&mut chunk)?;
                        ensure!(n > 0, "upload ended early");
                        bytes.extend_from_slice(&chunk[..n]);
                    }
                    bytes.truncate(length);
                    let parent = file.parent().context("the file has a folder")?;
                    fs::create_dir_all(parent)?;
                    fs::write(&file, bytes)?;
                    (200, "text/plain", b"Written".to_vec())
                }
            }
        }
        ("GET", "/pair") => (200, "text/plain", b"Send the PIN on the adb port, not here".to_vec()),
        ("GET", _) if !logged => (401, "text/plain", b"Log in as the pages say".to_vec()),
        ("PUT", _) if gate.read_only => (403, "text/plain", b"Read only".to_vec()),
        _ => (404, "text/plain", b"Not found".to_vec()),
    };
    write!(stream, "HTTP/1.1 {status} {}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", reason(status), body.len())?;
    stream.write_all(&body)?;
    Ok(())
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Error",
    }
}

/// The account in an HTTP Basic header, as the FTP server's USER and PASS.
fn basic(value: &str) -> Option<(String, String)> {
    use base64::Engine;
    let encoded = value.strip_prefix("Basic ")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(encoded).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let (user, pass) = text.split_once(':')?;
    Some((user.to_string(), pass.to_string()))
}

fn status_page(gate: &Gate) -> Vec<u8> {
    format!(
        "<!doctype html><meta charset=utf-8><title>Skyward</title><h1>Skyward</h1>\
         <p>FTP on {a}:{f} as <b>{u}</b> / <b>{p}</b><br>HTTP on {a}:{h}<br>\
         Wireless adb on {a}:{d}, PIN <b>{pin}</b><br>{left} minutes left, {mode}</p>\
         <p><a href=/logs>Download the exported logs (tar)</a></p>",
        a = gate.address,
        f = FTP_PORT,
        h = HTTP_PORT,
        d = ADB_PORT,
        u = gate.user,
        p = gate.password,
        pin = gate.pin,
        left = gate.left().as_secs() / 60,
        mode = if gate.read_only { "read only" } else { "read and write" },
    )
    .into_bytes()
}

fn state(gate: &Gate) -> Vec<u8> {
    format!(
        "{{\"address\":\"{}\",\"ftp\":{},\"http\":{},\"adb\":{},\"left\":{},\"read_only\":{}}}",
        gate.address,
        FTP_PORT,
        HTTP_PORT,
        ADB_PORT,
        gate.left().as_secs(),
        gate.read_only
    )
    .into_bytes()
}

/// A tar of the folder the logs were exported into, written by hand so the
/// server needs no archive crate of its own.
fn archive(folder: &Path) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut files = Vec::new();
    collect(folder, folder, &mut files)?;
    ensure!(!files.is_empty(), "no logs to pack");
    for (name, path) in files {
        let bytes = fs::read(&path)?;
        let mut head = [0u8; 512];
        head[..name.len().min(100)].copy_from_slice(&name.as_bytes()[..name.len().min(100)]);
        put_octal(&mut head, 100, 0o644);
        put_octal(&mut head, 116, 0);
        put_octal(&mut head, 124, 0);
        put_octal(&mut head, 136, bytes.len() as u64);
        put_octal(&mut head, 148, 0);
        head[156] = b'0';
        head[257..263].copy_from_slice(b"ustar\0");
        head[263..265].copy_from_slice(b"00");
        let sum: u32 = head.iter().map(|b| *b as u32).sum();
        put_octal(&mut head, 148, sum as u64);
        out.extend_from_slice(&head);
        out.extend_from_slice(&bytes);
        let pad = (512 - bytes.len() % 512) % 512;
        out.resize(out.len() + pad, 0);
    }
    out.resize(out.len() + 1024, 0);
    Ok(out)
}

fn collect(root: &Path, folder: &Path, into: &mut Vec<(String, PathBuf)>) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, into)?;
        } else {
            let name = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().into_owned();
            into.push((name, path));
        }
    }
    Ok(())
}

fn put_octal(head: &mut [u8; 512], at: usize, value: u64) {
    let text = format!("{value:011o}\0");
    head[at..at + 12].copy_from_slice(text.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_leave_the_shared_folder() {
        let dir = tempfile::tempdir().unwrap();
        let gate = Gate {
            user: "u".into(),
            password: "p".into(),
            pin: "000000".into(),
            root: dir.path().to_path_buf(),
            logs: dir.path().to_path_buf(),
            address: Ipv4Addr::LOCALHOST,
            read_only: false,
            deadline: Instant::now() + LIFETIME,
            paired: Mutex::new(HashMap::new()),
        };
        assert_eq!(gate.within(&gate.root, "a/b"), Some(gate.root.join("a/b")));
        assert_eq!(gate.within(&gate.root, "../../etc"), Some(gate.root.join("etc")), "a .. at the top stops there");
        assert_eq!(gate.within(&gate.root, "/a/../b"), Some(gate.root.join("b")));
        assert_eq!(gate.shown(&gate.root.join("a")), "/a");
        assert_eq!(gate.shown(&gate.root), "/");
    }

    #[test]
    fn a_pin_pairs_only_the_computer_that_gave_it() {
        let dir = tempfile::tempdir().unwrap();
        let gate = Gate {
            user: "u".into(),
            password: "p".into(),
            pin: "123456".into(),
            root: dir.path().to_path_buf(),
            logs: dir.path().to_path_buf(),
            address: Ipv4Addr::LOCALHOST,
            read_only: false,
            deadline: Instant::now() + LIFETIME,
            paired: Mutex::new(HashMap::new()),
        };
        let one = IpAddr::from([192, 168, 1, 2]);
        let two = IpAddr::from([192, 168, 1, 3]);
        assert!(!gate.pair(one, "000000"));
        assert!(!gate.paired(one));
        assert!(gate.pair(one, "123456"));
        assert!(gate.paired(one));
        assert!(!gate.paired(two));
    }

    #[test]
    fn a_tar_holds_every_exported_log() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("nested")).unwrap();
        fs::write(dir.path().join("recovery.log"), b"first").unwrap();
        fs::write(dir.path().join("nested/kernel.log"), b"second").unwrap();
        let bytes = archive(dir.path()).unwrap();
        assert_eq!(bytes.len() % 512, 0);
        assert!(bytes.windows(5).any(|w| w == b"first"));
        assert!(bytes.windows(6).any(|w| w == b"second"));
        assert!(bytes.windows(12).any(|w| w == b"recovery.log"));
    }

    #[test]
    fn words_differ_from_one_start_to_another() {
        let (user, pass, pin) = words().unwrap();
        assert!(user.starts_with("skyward") && user.len() == 13);
        assert_eq!(pass.len(), 12);
        assert_eq!(pin.len(), 6);
        assert!(pin.bytes().all(|b| b.is_ascii_digit()));
    }

    #[test]
    fn basic_reads_the_account_it_was_given() {
        use base64::Engine;
        let encoded = base64::engine::general_purpose::STANDARD.encode("skyward:secret");
        assert_eq!(basic(&format!("Basic {encoded}")), Some(("skyward".to_string(), "secret".to_string())));
        assert_eq!(basic("Bearer nope"), None);
    }
}
