//! Small servers the recovery offers over its own WLAN, so a computer with
//! no cable can read the phone's files, take its logs away, or open a shell.
//!
//! All three listen only while their switch is on, and only while the WLAN
//! has an address. Each asks for the account and the PIN the pages let the
//! user type, with a plain default until they do. Nothing here trusts a
//! network by itself: a computer has to have been given those words.

use anyhow::{ensure, Context, Result};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{BufRead, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::adb;

/// The ports the pages name when they turn the servers on. ADB_PORT is
/// the one `adb connect` uses by convention, but the stock adbd can be
/// told to listen on it for TCP too: when something already has 5555 the
/// wireless shell steps to the next free port rather than fight adbd for
/// it, and the pages show the port it took.
pub const FTP_PORT: u16 = 2121;
pub const HTTP_PORT: u16 = 8080;
pub const ADB_PORT: u16 = 5555;
const ADB_PORT_SPAN: u16 = 8;

/// How long a turned-on bundle stays on before it takes itself off.
pub const LIFETIME: Duration = Duration::from_secs(10 * 60);

/// The words the pages start with until the user types their own. They are
/// plain on purpose: the servers live ten minutes on a WLAN the user chose,
/// and a screen nobody has to copy random words off is worth more here.
pub const DEFAULT_USER: &str = "skyward";
pub const DEFAULT_PASSWORD: &str = "123";
pub const DEFAULT_PIN: &str = "123456";

/// What the servers share: the word each asks for, what they may show and
/// change, and how long they are allowed to do it.
pub struct Gate {
    /// What the pages ask for. They can be typed while the servers are on.
    user: RwLock<String>,
    password: RwLock<String>,
    pin: RwLock<String>,
    /// The folder FTP and HTTP show; nothing above it is reachable.
    pub root: PathBuf,
    /// The folder whose files `GET /logs` packs into an archive.
    pub logs: PathBuf,
    /// The address the pages show and PASV offers.
    pub address: Ipv4Addr,
    /// The port the wireless adb took, when 5555 belonged to adbd already.
    pub adb_port: u16,
    /// Changes the pages' read-only switch makes while the servers are on.
    read_only: AtomicBool,
    pub deadline: Instant,
    /// The computers that gave the PIN, and when they did.
    paired: Mutex<HashMap<IpAddr, Instant>>,
    /// Addresses a browser left for the recovery to download.
    asked: Mutex<VecDeque<String>>,
}

impl Gate {
    /// Whether `pin` pairs `ip`, and for how long it is then let in.
    pub fn pair(&self, ip: IpAddr, pin: &str) -> bool {
        if !self.pin_is(pin) || self.expired() {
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

    /// Whether the account, its password and the PIN are what `asked` says.
    pub fn user_is(&self, asked: &str) -> bool {
        self.user.read().expect("the account is locked").as_str() == asked
    }

    pub fn password_is(&self, asked: &str) -> bool {
        self.password.read().expect("the password is locked").as_str() == asked
    }

    pub fn pin_is(&self, asked: &str) -> bool {
        self.pin.read().expect("the PIN is locked").as_str() == asked
    }

    /// Follow the pages' keyboard while the servers are on, without
    /// dropping a single connection to them.
    pub fn set_credentials(&self, user: String, password: String, pin: String) {
        *self.user.write().expect("the account is locked") = user;
        *self.password.write().expect("the password is locked") = password;
        *self.pin.write().expect("the PIN is locked") = pin;
        // A computer paired with the old PIN has to give the new one.
        self.paired.lock().expect("the paired computers are locked").clear();
    }

    /// What the pages' read-only switch asks for right now.
    pub fn read_only(&self) -> bool {
        self.read_only.load(Ordering::Relaxed)
    }

    /// Follow the pages' read-only switch without restarting the servers,
    /// which would take every connection down.
    pub fn set_read_only(&self, on: bool) {
        self.read_only.store(on, Ordering::Relaxed);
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

    /// Leave an address for the recovery's own downloader to take.
    pub fn ask(&self, url: String) {
        let mut asked = self.asked.lock().expect("the asked addresses are locked");
        if asked.len() < 16 {
            asked.push_back(url);
        }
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

/// What to open the servers with. The words are the ones the pages let
/// the user set: a plain default until they type their own.
pub struct Options {
    pub root: PathBuf,
    pub logs: PathBuf,
    pub address: Ipv4Addr,
    pub read_only: bool,
    pub lifetime: Duration,
    pub user: String,
    pub password: String,
    pub pin: String,
}

/// The servers on their threads, and the one flag that takes them all off.
pub struct Bundle {
    pub words: Words,
    pub gate: Arc<Gate>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Bundle {
    /// Open the three listeners on the WLAN's own address, and let each
    /// take its own connections. Nothing listens on every interface: the
    /// stock adbd owns the USB gadget, and a system that gave it a TCP
    /// port would otherwise end up fighting us for 5555.
    pub fn start(options: Options) -> Result<Bundle> {
        ensure!(options.root.is_dir(), "{} is not a folder to share", options.root.display());
        let (user, password, pin) = (options.user, options.password, options.pin);
        // adbd may have been left with a TCP port by the system. Taking
        // that port would either fail here or make adbd fail when init
        // starts it again, dropping the USB connection with it. Check the
        // kernel's sockets first, then let the bind itself decide: on a
        // computer without /proc/net/tcp an occupied port still fails here.
        let mut found = None;
        for port in (ADB_PORT..=ADB_PORT + ADB_PORT_SPAN).filter(|p| !listening(*p)) {
            match TcpListener::bind(SocketAddr::from((options.address, port))) {
                Ok(listener) => {
                    found = Some((port, listener));
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => continue,
                Err(e) => return Err(e).with_context(|| format!("open the Adb server on {}:{port}", options.address)),
            }
        }
        let (adb_port, adb_listener) = found.context("no free port for the wireless adb server")?;
        let gate = Arc::new(Gate {
            user: RwLock::new(user.clone()),
            password: RwLock::new(password.clone()),
            pin: RwLock::new(pin.clone()),
            root: options.root,
            logs: options.logs,
            address: options.address,
            adb_port,
            read_only: AtomicBool::new(options.read_only),
            deadline: Instant::now() + options.lifetime,
            paired: Mutex::new(HashMap::new()),
            asked: Mutex::new(VecDeque::new()),
        });
        let words = Words {
            user,
            password,
            pin,
            address: options.address,
            ftp_port: FTP_PORT,
            http_port: HTTP_PORT,
            adb_port,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let listeners = [
            (TcpListener::bind(SocketAddr::from((options.address, FTP_PORT)))
                .with_context(|| format!("open the Ftp server on {}:{}", options.address, FTP_PORT))?, Kind::Ftp),
            (TcpListener::bind(SocketAddr::from((options.address, HTTP_PORT)))
                .with_context(|| format!("open the Http server on {}:{}", options.address, HTTP_PORT))?, Kind::Http),
            (adb_listener, Kind::Adb),
        ];
        let mut threads = Vec::new();
        for (listener, kind) in listeners {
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

    /// The addresses a browser asked the recovery to download since the
    /// last look; the pages' loop starts each one in turn.
    pub fn take_asked(&self) -> Vec<String> {
        std::mem::take(&mut *self.gate.asked.lock().expect("the asked addresses are locked"))
            .into_iter()
            .collect()
    }

    /// Take every listener off, wake the connections they took, and wait
    /// for their threads. A client blocked on a read would otherwise stay
    /// in the recovery holding its socket long after the switch went off.
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for thread in std::mem::take(&mut self.threads) {
            let _ = thread.join();
        }
    }

    /// Follow the pages' read-only switch while the servers are on.
    pub fn set_read_only(&self, on: bool) {
        self.gate.set_read_only(on);
    }

    /// What the pages are showing of the account right now.
    pub fn credentials(&self) -> (String, String, String) {
        (self.words.user.clone(), self.words.password.clone(), self.words.pin.clone())
    }

    /// Follow the words typed on the pages' keyboard without dropping
    /// the connections: a browser re-logs in with the new ones at once.
    pub fn set_credentials(&mut self, user: String, password: String, pin: String) {
        self.words.user = user.clone();
        self.words.password = password.clone();
        self.words.pin = pin.clone();
        self.gate.set_credentials(user, password, pin);
    }

    pub fn read_only(&self) -> bool {
        self.gate.read_only()
    }

    /// The port the wireless adb actually took, which may differ from the
    /// usual one when the stock adbd already has it.
    pub fn adb_port(&self) -> u16 {
        self.words.adb_port
    }
}

/// Whether a program is already listening on this TCP port. `/proc/net/tcp`
/// is what the kernel shows of every socket in the recovery; state 0A is
/// LISTEN. A system that turned on adb over TCP leaves adbd on 0.0.0.0:5555,
/// which no second listener may share on this kernel.
fn listening(port: u16) -> bool {
    ["/proc/net/tcp", "/proc/net/tcp6"].iter().any(|name| {
        fs::read_to_string(name).is_ok_and(|text| listening_at(&text, port))
    })
}

/// Whether a kernel's `/proc/net/tcp` table shows a listener on `port`.
fn listening_at(text: &str, port: u16) -> bool {
    text.lines().skip(1).any(|line| {
        let mut fields = line.split_whitespace();
        let local = fields.nth(1).unwrap_or("");
        let state = fields.nth(1).unwrap_or("");
        state == "0A"
            && local
                .rsplit_once(':')
                .and_then(|(_, hex)| u16::from_str_radix(hex, 16).ok())
                == Some(port)
    })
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
/// Live sockets and their threads are kept here, so stopping the bundle
/// can wake a client that is waiting on a read and wait for it to leave.
fn serve(listener: TcpListener, gate: Arc<Gate>, stop: Arc<AtomicBool>, kind: Kind) {
    let live: Arc<Mutex<Vec<Option<TcpStream>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut clients: Vec<JoinHandle<()>> = Vec::new();
    while !stop.load(Ordering::Relaxed) && !gate.expired() {
        match listener.accept() {
            Ok((stream, from)) => {
                // A listener that polls with nonblocking accept may hand
                // the connection the same flag on some kernels; a control
                // connection wants to wait for its lines.
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
                let slot = {
                    let mut held = live.lock().expect("the live connections are locked");
                    held.push(stream.try_clone().ok());
                    held.len() - 1
                };
                let (gate, stop, live) = (gate.clone(), stop.clone(), live.clone());
                if let Ok(client) = thread::Builder::new().name(format!("skyward-{kind:?}-client")).spawn(move || {
                    let taken = match kind {
                        Kind::Ftp => ftp(stream, from, &gate),
                        Kind::Http => http(stream, from, &gate),
                        Kind::Adb => adb::serve(stream, from, &gate, &stop),
                    };
                    if let Err(e) = taken {
                        crate::serve::note(&format!("{kind:?} client {from}: {e:#}"));
                    }
                    live.lock().expect("the live connections are locked").get_mut(slot).and_then(Option::take);
                }) {
                    clients.push(client);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(100)),
            Err(e) => {
                note(&format!("{kind:?} server: {e:#}"));
                thread::sleep(Duration::from_millis(200));
            }
        }
    }
    // The listener is gone and every socket still open is woken, so no
    // client thread stays behind holding a port, a file or a shell.
    drop(listener);
    for socket in live.lock().expect("the live connections are locked").iter().flatten() {
        let _ = socket.shutdown(Shutdown::Both);
    }
    for client in clients {
        let _ = client.join();
    }
}

/// Say what a server could not do without taking the recovery down. The
/// recovery's own log keeps what it writes to stderr.
pub(crate) fn note(line: &str) {
    eprintln!("the network servers: {line}");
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
                logged = gate.user_is(rest);
                reply(&mut stream, 331, "Password please")?;
            }
            "PASS" => {
                if !logged || !gate.password_is(rest) {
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
            "PASV" => match TcpListener::bind(SocketAddr::from((address, 0))) {
                Ok(listener) => {
                    let port = listener.local_addr()?.port();
                    let [a, b, c, d] = address.octets();
                    reply(&mut stream, 227, &format!("Entering Passive Mode ({a},{b},{c},{d},{},{})", port >> 8, port & 0xff))?;
                    passive = Some(listener);
                }
                Err(_) => reply(&mut stream, 425, "No data connection")?,
            },
            "EPSV" => match TcpListener::bind(SocketAddr::from((address, 0))) {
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
                } else if gate.read_only() {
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
    if gate.read_only() {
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

/// One HTTP conversation. The page, the folder listing and every file ask
/// for the account the FTP server uses; a change or a download asked for
/// from a browser needs the PIN as well, and the read-only switch stops
/// every change.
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
    let logged = headers.get("authorization").and_then(|a| basic(a)).is_some_and(|(u, p)| gate.user_is(&u) && gate.password_is(&p));
    let paired = gate.paired(from.ip()) || headers.get("x-skyward-pin").is_some_and(|p| gate.pin_is(p));
    let path = target.split(['?', '#']).next().unwrap_or("/");
    let query = target.split_once('?').map(|(_, q)| q.split('#').next().unwrap_or("")).unwrap_or("");
    // The page speaks the language the browser asks for, or the one its
    // own menu chose; the URL's `lang` wins over the header.
    let asked = query
        .split('&')
        .find_map(|part| part.split_once('=').filter(|(k, _)| *k == "lang").map(|(_, v)| crate::web::decode(v)))
        .filter(|v| v.len() <= 16)
        .unwrap_or_else(|| headers.get("accept-language").cloned().unwrap_or_default());
    let lang = crate::web_lang::Lang::pick(&asked);
    let length: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut extra = Vec::new();
    let (status, kind, body) = match (method, path) {
        ("GET", "/") if !logged => {
            extra.push("WWW-Authenticate: Basic realm=\"Skyward\"".into());
            (401, "text/html; charset=utf-8", crate::web::login_page(lang))
        }
        ("GET", "/") => (200, "text/html; charset=utf-8", crate::web::page(lang)),
        ("GET", "/state") => (200, "application/json", state(gate)),
        ("GET", "/logs") if logged => match archive(&gate.logs) {
            Ok(bytes) => {
                extra.push("Content-Disposition: attachment; filename=\"skyward-logs.tar\"".into());
                (200, "application/x-tar", bytes)
            }
            Err(_) => (404, "text/plain", b"No logs were exported".to_vec()),
        },
        ("GET", "/browse") if logged => match browse(gate, query) {
            Ok(json) => (200, "application/json", json),
            Err(_) => (404, "text/plain", b"Not a folder".to_vec()),
        },
        ("GET", path) if path.starts_with("/files/") && logged => {
            let asked = crate::web::decode(&path["/files".len()..]);
            match gate.within(&gate.root, &asked).filter(|p| p.is_file()) {
                Some(file) => {
                    let name = file.file_name().unwrap_or_default().to_string_lossy();
                    extra.push(disposition(&name));
                    (200, "application/octet-stream", fs::read(file)?)
                }
                None => (404, "text/plain", b"Not found".to_vec()),
            }
        }
        ("PUT", path) if path.starts_with("/files/") && logged && paired && !gate.read_only() => {
            let asked = crate::web::decode(&path["/files".len()..]);
            match gate.within(&gate.root, &asked) {
                None => (403, "text/plain", b"Not allowed".to_vec()),
                Some(file) => match receive_file(&mut stream, &buf[head_end..], length, &file) {
                    Ok(()) => (200, "text/plain", b"Written".to_vec()),
                    Err(e) => (500, "text/plain", format!("{e:#}").into_bytes()),
                },
            }
        }
        ("POST", "/action") if logged && paired && !gate.read_only() => {
            let body = receive_body(&mut stream, &buf[head_end..], length, 64 * 1024)?;
            action(gate, &body)
        }
        ("POST", "/download") if logged && paired && !gate.read_only() => {
            let body = receive_body(&mut stream, &buf[head_end..], length, 64 * 1024)?;
            match crate::web::form(&body, "url").filter(|u| crate::web::url_ok(u)) {
                Some(url) => {
                    gate.ask(url);
                    (200, "text/plain", b"The recovery is downloading it".to_vec())
                }
                None => (400, "text/plain", b"Give one http or https address".to_vec()),
            }
        }
        ("GET", "/pair") => (200, "text/plain", b"Send the PIN on the adb port, not here".to_vec()),
        ("GET", _) if !logged => {
            extra.push("WWW-Authenticate: Basic realm=\"Skyward\"".into());
            (401, "text/plain", b"Log in as the pages say".to_vec())
        }
        ("PUT", _) | ("POST", _) if !logged => (401, "text/plain", b"Log in as the pages say".to_vec()),
        ("PUT", _) | ("POST", _) if gate.read_only() => (403, "text/plain", b"Read only".to_vec()),
        ("PUT", _) | ("POST", _) if !paired => (403, "text/plain", b"Give the PIN for changes".to_vec()),
        _ => (404, "text/plain", b"Not found".to_vec()),
    };
    write!(stream, "HTTP/1.1 {status} {}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n", reason(status), body.len())?;
    for header in &extra {
        write!(stream, "{header}\r\n")?;
    }
    write!(stream, "Connection: close\r\n\r\n")?;
    stream.write_all(&body)?;
    Ok(())
}

/// Read a small request body, whatever of it came with the header.
fn receive_body(stream: &mut TcpStream, first: &[u8], length: usize, limit: usize) -> Result<Vec<u8>> {
    ensure!(length <= limit, "request body too large");
    let mut bytes = Vec::with_capacity(length);
    bytes.extend_from_slice(&first[..first.len().min(length)]);
    let mut chunk = [0u8; 4096];
    while bytes.len() < length {
        let n = stream.read(&mut chunk)?;
        ensure!(n > 0, "request ended early");
        bytes.extend_from_slice(&chunk[..n]);
    }
    bytes.truncate(length);
    Ok(bytes)
}

/// Stream an upload straight to its file, so a whole ROM needs no room in
/// the recovery's memory.
fn receive_file(stream: &mut TcpStream, first: &[u8], length: usize, path: &Path) -> Result<()> {
    ensure!(length <= 4096 << 20, "upload too large");
    fs::create_dir_all(path.parent().context("the file has a folder")?)?;
    let mut file = File::create(path)?;
    let take = first.len().min(length);
    file.write_all(&first[..take])?;
    let mut left = length - take;
    let mut chunk = [0u8; 16384];
    while left > 0 {
        let take = left.min(chunk.len());
        let n = stream.read(&mut chunk[..take])?;
        ensure!(n > 0, "upload ended early");
        file.write_all(&chunk[..n])?;
        left -= n;
    }
    Ok(())
}

/// One folder as JSON for the page's own script.
fn browse(gate: &Gate, query: &str) -> Result<Vec<u8>> {
    let asked = query
        .split('&')
        .find_map(|part| part.strip_prefix("path=").map(crate::web::decode))
        .unwrap_or_else(|| "/".into());
    let folder = gate.within(&gate.root, &asked).context("the folder is outside the shared one")?;
    ensure!(folder.is_dir(), "not a folder");
    let mut entries = Vec::new();
    for entry in fs::read_dir(&folder)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        entries.push((name, meta.is_dir(), meta.len(), mtime));
    }
    entries.sort_by_key(|a| (!a.1, a.0.to_lowercase()));
    let mut out = format!(
        "{{\"path\":{},\"read_only\":{},\"left\":{},\"entries\":[",
        crate::web::json_string(&gate.shown(&folder)),
        gate.read_only(),
        gate.left().as_secs()
    );
    for (i, (name, dir, size, mtime)) in entries.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"name\":{},\"dir\":{},\"size\":{size},\"mtime\":{mtime}}}",
            crate::web::json_string(name),
            dir
        ));
    }
    out.push_str("]}");
    Ok(out.into_bytes())
}

/// A folder made, an entry removed, or an entry renamed; never anything
/// outside the shared folder.
fn action(gate: &Gate, body: &[u8]) -> (u16, &'static str, Vec<u8>) {
    let op = crate::web::form(body, "op").unwrap_or_default();
    let asked = crate::web::form(body, "path").unwrap_or_default();
    let name = crate::web::form(body, "name").unwrap_or_default();
    let plain = !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\']);
    let Some(path) = gate.within(&gate.root, &asked) else {
        return (403, "text/plain", b"Not allowed".to_vec());
    };
    let done = match op.as_str() {
        "mkdir" if plain => gate.within(&path, &name).context("no folder").and_then(|at| fs::create_dir(at).map_err(Into::into)),
        "delete" if path != gate.root => {
            if path.is_dir() { fs::remove_dir_all(&path).map_err(Into::into) } else { fs::remove_file(&path).map_err(Into::into) }
        }
        "rename" if plain && path != gate.root => {
            let parent = path.parent().unwrap_or(&gate.root);
            gate.within(parent, &name).context("no name").and_then(|at| fs::rename(&path, at).map_err(Into::into))
        }
        _ => Err(anyhow::anyhow!("no such change")),
    };
    match done {
        Ok(()) => (200, "text/plain", b"Done".to_vec()),
        Err(e) => (403, "text/plain", format!("{e:#}").into_bytes()),
    }
}

/// Ask the browser to save a file under the name the phone knows it by.
fn disposition(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !matches!(c, '"' | '\r' | '\n' | '\\')).collect();
    let mut utf8 = String::new();
    for b in clean.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-') {
            utf8.push(b as char);
        } else {
            utf8.push_str(&format!("%{b:02X}"));
        }
    }
    format!("Content-Disposition: attachment; filename=\"{clean}\"; filename*=UTF-8''{utf8}")
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        500 => "Internal Server Error",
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

fn state(gate: &Gate) -> Vec<u8> {
    format!(
        "{{\"address\":\"{}\",\"ftp\":{},\"http\":{},\"adb\":{},\"left\":{},\"read_only\":{}}}",
        gate.address,
        FTP_PORT,
        HTTP_PORT,
        gate.adb_port,
        gate.left().as_secs(),
        gate.read_only()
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
    fn the_kernel_table_tells_of_a_program_on_the_adb_port() {
        let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid timeout inode
   0: 00000000:15B3 00000000:0000 0A 00000000:00000000 00:00000000 00000000  0 0 12345 1 0000000000000000
   1: 0100007F:15B3 00000000:0000 01 00000000:00000000 00:00000000 00000000  0 0 12346 1 0000000000000000
";
        assert!(listening_at(table, ADB_PORT), "adbd listening on every interface");
        assert!(!listening_at(table, ADB_PORT + 1), "the next port is free");
        assert!(!listening_at("  sl  local_address rem_address   st\n", 5555));
    }

    #[test]
    fn a_read_only_switch_takes_effect_without_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let gate = Gate {
            user: RwLock::new("u".into()),
            password: RwLock::new("p".into()),
            pin: RwLock::new("000000".into()),
            root: dir.path().to_path_buf(),
            logs: dir.path().to_path_buf(),
            address: Ipv4Addr::LOCALHOST,
            adb_port: ADB_PORT,
            read_only: AtomicBool::new(false),
            deadline: Instant::now() + LIFETIME,
            paired: Mutex::new(HashMap::new()),
            asked: Mutex::new(VecDeque::new()),
        };
        assert!(!gate.read_only());
        gate.set_read_only(true);
        assert!(gate.read_only());
    }

    #[test]
    fn a_name_cannot_leave_the_shared_folder() {
        let dir = tempfile::tempdir().unwrap();
        let gate = Gate {
            user: RwLock::new("u".into()),
            password: RwLock::new("p".into()),
            pin: RwLock::new("000000".into()),
            root: dir.path().to_path_buf(),
            logs: dir.path().to_path_buf(),
            address: Ipv4Addr::LOCALHOST,
            adb_port: ADB_PORT,
            read_only: AtomicBool::new(false),
            deadline: Instant::now() + LIFETIME,
            paired: Mutex::new(HashMap::new()),
            asked: Mutex::new(VecDeque::new()),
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
            user: RwLock::new("u".into()),
            password: RwLock::new("p".into()),
            pin: RwLock::new("123456".into()),
            root: dir.path().to_path_buf(),
            logs: dir.path().to_path_buf(),
            address: Ipv4Addr::LOCALHOST,
            adb_port: ADB_PORT,
            read_only: AtomicBool::new(false),
            deadline: Instant::now() + LIFETIME,
            paired: Mutex::new(HashMap::new()),
            asked: Mutex::new(VecDeque::new()),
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
    fn the_default_words_are_plain_and_the_pin_is_digits() {
        assert_eq!(DEFAULT_USER, "skyward");
        assert_eq!(DEFAULT_PASSWORD, "123");
        assert_eq!(DEFAULT_PIN.len(), 6);
        assert!(DEFAULT_PIN.bytes().all(|b| b.is_ascii_digit()));
    }

    #[test]
    fn basic_reads_the_account_it_was_given() {
        use base64::Engine;
        let encoded = base64::engine::general_purpose::STANDARD.encode("skyward:secret");
        assert_eq!(basic(&format!("Basic {encoded}")), Some(("skyward".to_string(), "secret".to_string())));
        assert_eq!(basic("Bearer nope"), None);
    }
}
