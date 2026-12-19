//! The servers talking to a real client, on the loopback address: the
//! words they ask for, a listing and a transfer, the logs archive, and the
//! PIN that lets a computer in to the adb transport.

use skyward_net::serve::{Bundle, Options, ADB_PORT, FTP_PORT, HTTP_PORT};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::time::Duration;

fn line(reader: &mut BufReader<TcpStream>) -> String {
    let mut out = String::new();
    reader.read_line(&mut out).unwrap();
    out.trim_end().to_string()
}

fn ask(reader: &mut BufReader<TcpStream>, stream: &mut TcpStream, text: &str) -> String {
    stream.write_all(format!("{text}\r\n").as_bytes()).unwrap();
    line(reader)
}

/// One conversation with every server, in the order a computer would use
/// them. The tests in this file share the fixed ports, so they run as one.
#[test]
fn a_computer_can_use_the_servers_with_the_words_the_pages_show() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("sdcard");
    let logs = dir.path().join("logs");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&logs).unwrap();
    fs::write(root.join("hello.txt"), b"hello over the air").unwrap();
    fs::write(logs.join("recovery.log"), b"a log").unwrap();

    let mut bundle = Bundle::start(Options {
        root: root.clone(),
        logs,
        address: Ipv4Addr::LOCALHOST,
        read_only: false,
        lifetime: Duration::from_secs(120),
        user: "skyward".into(),
        password: "123".into(),
        pin: "123456".into(),
    })
    .unwrap();
    let w = bundle.words.clone();
    assert_eq!(w.address, Ipv4Addr::LOCALHOST);
    assert_eq!(w.user, "skyward");
    assert_eq!(w.password, "123");
    assert_eq!(w.pin, "123456");

    // FTP: log in, get a passive data port, list, read and write.
    let mut control = TcpStream::connect(("127.0.0.1", FTP_PORT)).unwrap();
    control.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut reader = BufReader::new(control.try_clone().unwrap());
    assert!(line(&mut reader).starts_with("220"));
    assert!(ask(&mut reader, &mut control, &format!("USER {}", w.user)).starts_with("331"));
    assert!(ask(&mut reader, &mut control, &format!("PASS {}", w.password)).starts_with("230"));
    let pasv = ask(&mut reader, &mut control, "PASV");
    assert!(pasv.starts_with("227"), "{pasv}");
    let numbers: Vec<u16> = pasv.split('(').nth(1).unwrap().trim_end_matches(')').split(',').map(|n| n.parse().unwrap()).collect();
    let port = (numbers[4] << 8) | numbers[5];
    control.write_all(b"LIST\r\n").unwrap();
    assert!(line(&mut reader).starts_with("150"));
    let mut data = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut listing = String::new();
    data.read_to_string(&mut listing).unwrap();
    assert!(listing.contains("hello.txt"), "{listing}");
    assert!(line(&mut reader).starts_with("226"));

    let pasv = ask(&mut reader, &mut control, "PASV");
    let numbers: Vec<u16> = pasv.split('(').nth(1).unwrap().trim_end_matches(')').split(',').map(|n| n.parse().unwrap()).collect();
    let port = (numbers[4] << 8) | numbers[5];
    control.write_all(b"RETR hello.txt\r\n").unwrap();
    assert!(line(&mut reader).starts_with("150"));
    let mut data = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut got = Vec::new();
    data.read_to_end(&mut got).unwrap();
    assert_eq!(got, b"hello over the air");
    assert!(line(&mut reader).starts_with("226"));
    ask(&mut reader, &mut control, "QUIT");

    // A name that climbs above the shared folder stays inside it.
    let mut control = TcpStream::connect(("127.0.0.1", FTP_PORT)).unwrap();
    let mut reader = BufReader::new(control.try_clone().unwrap());
    line(&mut reader);
    ask(&mut reader, &mut control, &format!("USER {}", w.user));
    ask(&mut reader, &mut control, &format!("PASS {}", w.password));
    assert!(ask(&mut reader, &mut control, "CWD ../../etc").starts_with("550"));
    assert!(ask(&mut reader, &mut control, "CWD /").starts_with("250"));
    assert!(ask(&mut reader, &mut control, "PWD").contains("\"/\""));
    ask(&mut reader, &mut control, "QUIT");

    // HTTP: the state is open, the logs need the account.
    let mut http = TcpStream::connect(("127.0.0.1", HTTP_PORT)).unwrap();
    http.write_all(b"GET /state HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
    let mut answer = String::new();
    http.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.contains("\"address\":\"127.0.0.1\""), "{answer}");

    let mut http = TcpStream::connect(("127.0.0.1", HTTP_PORT)).unwrap();
    http.write_all(b"GET /logs HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
    let mut refused = Vec::new();
    http.read_to_end(&mut refused).unwrap();
    assert!(refused.starts_with(b"HTTP/1.1 401"), "the logs are not open to everyone");

    let basic = base64_encode(&format!("{}:{}", w.user, w.password));
    let mut http = TcpStream::connect(("127.0.0.1", HTTP_PORT)).unwrap();
    write!(http, "GET /logs HTTP/1.1\r\nHost: localhost\r\nAuthorization: Basic {basic}\r\nConnection: close\r\n\r\n").unwrap();
    let mut archive = Vec::new();
    http.read_to_end(&mut archive).unwrap();
    let at = archive.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    assert!(archive[at..].windows(5).any(|w| w == b"a log"), "the log is in the tar");
    assert!(archive[at..].windows(12).any(|w| w == b"recovery.log"));

    // A write before this computer has given the PIN is refused.
    let no_pin = http_request(&format!("PUT /files/without-pin.txt HTTP/1.1\r\nHost: localhost\r\nAuthorization: Basic {basic}"), b"x");
    assert!(no_pin.starts_with(b"HTTP/1.1 403"), "a change needs the PIN");

    // A wrong PIN pairs nothing, and an unpaired computer gets no transport.
    let other = format!("{:06}", (w.pin.parse::<u32>().unwrap() + 1) % 1_000_000);
    let mut pair = TcpStream::connect(("127.0.0.1", w.adb_port)).unwrap();
    pair.write_all(format!("SKYWARD {other}\n").as_bytes()).unwrap();
    let mut answer = [0u8; 8];
    let n = pair.read(&mut answer).unwrap();
    assert_eq!(&answer[..n], b"NO\n");
    drop(pair);

    // The PIN pairs this computer; the next connection gets CNXN.
    let mut pair = TcpStream::connect(("127.0.0.1", w.adb_port)).unwrap();
    pair.write_all(format!("SKYWARD {}\n", w.pin).as_bytes()).unwrap();
    let mut answer = [0u8; 8];
    let n = pair.read(&mut answer).unwrap();
    assert_eq!(&answer[..n], b"OK\n");

    let mut adb = TcpStream::connect(("127.0.0.1", w.adb_port)).unwrap();
    adb.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut head = [0u8; 24];
    adb.read_exact(&mut head).unwrap();
    assert_eq!(&head[..4], &0x4e584e43u32.to_le_bytes(), "the device sends CNXN first");
    let length = u32::from_le_bytes(head[12..16].try_into().unwrap()) as usize;
    let mut banner = vec![0u8; length];
    adb.read_exact(&mut banner).unwrap();
    assert!(String::from_utf8_lossy(&banner).starts_with("device::"));
    drop(adb);

    // A whole adb conversation: a shell command must finish with a CLSE
    // addressed to the host's own stream id, not hang with the shell's
    // stdin still open. This is what `adb shell` waits for before it exits.
    let mut host = TcpStream::connect(("127.0.0.1", w.adb_port)).unwrap();
    host.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let (_, _, _, _) = adb_read(&mut host); // the device's CNXN
    const HOST_ID: u32 = 7;
    adb_send(&mut host, 0x4e584e43, 0x01000000, 4096, b"host::test\0");
    adb_send(&mut host, 0x4e45504f, HOST_ID, 0, b"shell:echo hi-from-adb\0");
    let (cmd, device_id, peer, _) = adb_read(&mut host);
    assert_eq!(cmd, 0x59414b4f, "the OPEN is answered with OKAY");
    assert_eq!(peer, HOST_ID);
    let mut out = Vec::new();
    let closed: (u32, u32);
    loop {
        let (cmd, arg0, arg1, data) = adb_read(&mut host);
        match cmd {
            0x45545257 => {
                assert_eq!(arg0, device_id);
                assert_eq!(arg1, HOST_ID);
                out.extend_from_slice(&data);
                adb_send(&mut host, 0x59414b4f, HOST_ID, device_id, b"");
            }
            0x45534c43 => {
                closed = (arg0, arg1);
                break;
            }
            _ => panic!("unexpected adb packet {cmd:#x}"),
        }
    }
    assert_eq!(String::from_utf8_lossy(&out).trim(), "hi-from-adb");
    assert_eq!(closed, (device_id, HOST_ID), "CLSE names our stream and the host's stream in that order");
    adb_send(&mut host, 0x45534c43, HOST_ID, device_id, b"");
    drop(host);

    // An adb server keeps an idle transport open for as long as `adb
    // connect` holds it. Waiting for the next command must not take the
    // connection down, or the host sees the device go offline by itself.
    let mut idle = TcpStream::connect(("127.0.0.1", w.adb_port)).unwrap();
    idle.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let (_, _, _, _) = adb_read(&mut idle); // the device's CNXN
    std::thread::sleep(Duration::from_secs(3));
    adb_send(&mut idle, 0x4e45504f, 9, 0, b"shell:echo still-here\0");
    let (cmd, _, peer, _) = adb_read(&mut idle);
    assert_eq!(cmd, 0x59414b4f, "an idle transport still answers OPEN");
    assert_eq!(peer, 9);
    let mut closed = false;
    for _ in 0..8 {
        if adb_read(&mut idle).0 == 0x45534c43 {
            closed = true;
            break;
        }
    }
    assert!(closed, "the idle shell still finishes with CLSE");
    drop(idle);

    // The file page asks for the account before it shows anything, and
    // never puts the words the phone's screen shows on the network.
    let mut page = http_request("GET / HTTP/1.1\r\nHost: localhost", b"");
    assert!(page.starts_with(b"HTTP/1.1 401"), "the page is behind the account");
    assert!(String::from_utf8_lossy(&page).contains("WWW-Authenticate: Basic"));
    let (_, text) = http_split(&page);
    assert!(!String::from_utf8_lossy(text).contains(&w.password));
    assert!(!String::from_utf8_lossy(text).contains(&w.pin));

    let auth = format!("Authorization: Basic {basic}");
    page = http_request(&format!("GET / HTTP/1.1\r\nHost: localhost\r\n{auth}"), b"");
    let (_, page) = http_split(&page);
    assert!(String::from_utf8_lossy(page).contains("Download a package from a URL"));
    assert!(String::from_utf8_lossy(page).contains("/browse"), "the page reads folders as JSON");

    // The page speaks the browser's language, and its own menu can
    // override the header. Every language travels with the image: no
    // stylesheet or script is fetched from the internet.
    let zh = http_request(&format!("GET / HTTP/1.1\r\nHost: localhost\r\n{auth}\r\nAccept-Language: zh-CN,zh;q=0.9"), b"");
    let (_, zh) = http_split(&zh);
    let zh = String::from_utf8_lossy(zh);
    assert!(zh.contains("<html lang=\"zh-Hans\">") && zh.contains("从 URL 下载刷机包"), "{}", &zh[..200.min(zh.len())]);
    assert!(zh.contains("btn-upload") && zh.contains("act delete"), "the buttons keep their colours in Chinese");
    assert!(zh.contains("<option value=\"zh-Hans\" selected>"), "the menu shows the language in use");
    let ja = http_request(&format!("GET /?lang=ja HTTP/1.1\r\nHost: localhost\r\n{auth}\r\nAccept-Language: zh-CN"), b"");
    let (_, ja) = http_split(&ja);
    assert!(String::from_utf8_lossy(ja).contains("URL からパッケージをダウンロード"), "the menu overrides the header");
    let login = http_request("GET / HTTP/1.1\r\nHost: localhost\r\nAccept-Language: fr-FR", b"");
    assert!(String::from_utf8_lossy(&login).contains("Outils réseau"), "the login page is translated too");

    // A folder's entries, a file saved under its own name, and an upload.
    let listing = http_request(&format!("GET /browse?path=%2F HTTP/1.1\r\nHost: localhost\r\n{auth}"), b"");
    let (_, listing) = http_split(&listing);
    let json = String::from_utf8_lossy(listing);
    assert!(json.contains("\"name\":\"hello.txt\"") && json.contains("\"entries\":["), "{json}");
    assert!(!json.contains(&w.user), "the listing holds no account");

    let file = http_request(&format!("GET /files/hello.txt HTTP/1.1\r\nHost: localhost\r\n{auth}"), b"");
    let (head, body) = http_split(&file);
    assert!(head.contains("Content-Disposition: attachment; filename=\"hello.txt\""), "{head}");
    assert_eq!(body, b"hello over the air");

    let refused = http_request("PUT /files/no.txt HTTP/1.1\r\nHost: localhost", b"x");
    assert!(refused.starts_with(b"HTTP/1.1 401"));

    let pin = format!("X-Skyward-Pin: {}", w.pin);
    let put = http_request(&format!("PUT /files/uploaded.txt HTTP/1.1\r\nHost: localhost\r\n{auth}\r\n{pin}"), b"from a browser");
    assert!(put.starts_with(b"HTTP/1.1 200"), "{:?}", String::from_utf8_lossy(&put));
    assert_eq!(fs::read(root.join("uploaded.txt")).unwrap(), b"from a browser");

    // Folders made, renamed and removed, and a name that climbs out.
    let change = |body: &str| http_request(&format!("POST /action HTTP/1.1\r\nHost: localhost\r\n{auth}\r\n{pin}"), body.as_bytes());
    assert!(change("op=mkdir&path=%2F&name=New").starts_with(b"HTTP/1.1 200"));
    assert!(root.join("New").is_dir());
    assert!(change("op=rename&path=%2FNew&name=Renamed").starts_with(b"HTTP/1.1 200"));
    assert!(root.join("Renamed").is_dir());
    assert!(change("op=delete&path=%2FRenamed").starts_with(b"HTTP/1.1 200"));
    assert!(!root.join("Renamed").exists());
    assert!(change("op=mkdir&path=%2F&name=..%2Fetc").starts_with(b"HTTP/1.1 403"), "a name of two parts is refused");

    // A long address pasted on another device reaches the downloader.
    let url = "https://example.com/ota/a-very-long-update.zip?token=abcdefghijklmnop";
    let asked = http_request(&format!("POST /download HTTP/1.1\r\nHost: localhost\r\n{auth}\r\n{pin}"), format!("url={}", url_encode(url)).as_bytes());
    assert!(asked.starts_with(b"HTTP/1.1 200"), "{:?}", String::from_utf8_lossy(&asked));
    assert_eq!(bundle.take_asked(), vec![url.to_string()]);
    assert_eq!(bundle.take_asked(), Vec::<String>::new());
    let bad = http_request(&format!("POST /download HTTP/1.1\r\nHost: localhost\r\n{auth}\r\n{pin}"), b"url=file%3A%2F%2F%2Fetc%2Fpasswd");
    assert!(bad.starts_with(b"HTTP/1.1 400"));
    assert!(bundle.take_asked().is_empty());

    // Words typed on the pages' keyboard take effect on the running
    // servers at once: no switch off and on, no dropped connections.
    bundle.set_credentials("new-user".into(), "new-pass".into(), "654321".into());
    let old = http_request(&format!("GET /browse?path=%2F HTTP/1.1\r\nHost: localhost\r\n{auth}"), b"");
    assert!(old.starts_with(b"HTTP/1.1 401"), "the old account is no longer let in");
    let fresh_auth = format!("Authorization: Basic {}", base64_encode("new-user:new-pass"));
    let fresh = http_request(&format!("GET /browse?path=%2F HTTP/1.1\r\nHost: localhost\r\n{fresh_auth}"), b"");
    assert!(fresh.starts_with(b"HTTP/1.1 200"), "{:?}", String::from_utf8_lossy(&fresh));
    let old_pin = format!("X-Skyward-Pin: {}", w.pin);
    let refused = http_request(&format!("PUT /files/old-pin.txt HTTP/1.1\r\nHost: localhost\r\n{fresh_auth}\r\n{old_pin}"), b"x");
    assert!(refused.starts_with(b"HTTP/1.1 403"), "the old PIN no longer opens writes");
    let new_pin = "X-Skyward-Pin: 654321";
    let accepted = http_request(&format!("PUT /files/new-pin.txt HTTP/1.1\r\nHost: localhost\r\n{fresh_auth}\r\n{new_pin}"), b"x");
    assert!(accepted.starts_with(b"HTTP/1.1 200"));
    assert_eq!(bundle.credentials(), ("new-user".into(), "new-pass".into(), "654321".into()));

    bundle.stop();
    assert!(TcpStream::connect(("127.0.0.1", FTP_PORT)).is_err(), "the listeners are gone");

    // The read-only switch takes every way of changing a file away.
    let ro = Bundle::start(Options {
        root: root.clone(),
        logs: dir.path().join("logs"),
        address: Ipv4Addr::LOCALHOST,
        read_only: true,
        lifetime: Duration::from_secs(60),
        user: "skyward".into(),
        password: "123".into(),
        pin: "123456".into(),
    })
    .unwrap();
    let auth = format!("Authorization: Basic {}", base64_encode(&format!("{}:{}", ro.words.user, ro.words.password)));
    let pin = format!("X-Skyward-Pin: {}", ro.words.pin);
    let put = http_request(&format!("PUT /files/again.txt HTTP/1.1\r\nHost: localhost\r\n{auth}\r\n{pin}"), b"x");
    assert!(put.starts_with(b"HTTP/1.1 403"));
    let change = http_request(&format!("POST /action HTTP/1.1\r\nHost: localhost\r\n{auth}\r\n{pin}"), b"op=mkdir&path=%2F&name=No");
    assert!(change.starts_with(b"HTTP/1.1 403"));
    let remote = http_request(&format!("POST /download HTTP/1.1\r\nHost: localhost\r\n{auth}\r\n{pin}"), b"url=https%3A%2F%2Fexample.com%2Fa.zip");
    assert!(remote.starts_with(b"HTTP/1.1 403"), "read only also refuses a remote download");
    let listing = http_request(&format!("GET /browse?path=%2F HTTP/1.1\r\nHost: localhost\r\n{auth}"), b"");
    assert!(String::from_utf8_lossy(&listing).contains("\"read_only\":true"));

    // Turning the read-only switch over takes effect at once, without
    // dropping the listeners and every connection to them.
    ro.set_read_only(false);
    let put = http_request(&format!("PUT /files/again.txt HTTP/1.1\r\nHost: localhost\r\n{auth}\r\n{pin}"), b"x");
    assert!(put.starts_with(b"HTTP/1.1 200"), "{:?}", String::from_utf8_lossy(&put));
    ro.set_read_only(true);
    let put = http_request(&format!("PUT /files/again.txt HTTP/1.1\r\nHost: localhost\r\n{auth}\r\n{pin}"), b"y");
    assert!(put.starts_with(b"HTTP/1.1 403"));
    ro.stop();

    // A program already listening on 5555 keeps its port: the wireless
    // shell steps to a free one instead of fighting for it.
    let occupied = std::net::TcpListener::bind(("127.0.0.1", ADB_PORT)).unwrap();
    let moved = Bundle::start(Options {
        root: root.clone(),
        logs: dir.path().join("logs"),
        address: Ipv4Addr::LOCALHOST,
        read_only: false,
        lifetime: Duration::from_secs(60),
        user: "skyward".into(),
        password: "123".into(),
        pin: "123456".into(),
    })
    .unwrap();
    assert_ne!(moved.words.adb_port, ADB_PORT, "the taken port is left to adbd");
    assert!(moved.words.adb_port <= ADB_PORT + 8);
    let mut pair = TcpStream::connect(("127.0.0.1", moved.words.adb_port)).unwrap();
    pair.write_all(b"SKYWARD 123456\n").unwrap();
    let mut answer = [0u8; 8];
    let n = pair.read(&mut answer).unwrap();
    assert_eq!(&answer[..n], b"OK\n");
    let mut stepped = TcpStream::connect(("127.0.0.1", moved.words.adb_port)).unwrap();
    stepped.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    assert_eq!(adb_read(&mut stepped).0, 0x4e584e43, "the stepped port still speaks adb");
    drop(stepped);
    moved.stop();
    drop(occupied);
}

/// One HTTP request with the account and the PIN a browser would send.
fn adb_send(stream: &mut TcpStream, command: u32, arg0: u32, arg1: u32, data: &[u8]) {
    let mut packet = Vec::with_capacity(24 + data.len());
    packet.extend_from_slice(&command.to_le_bytes());
    packet.extend_from_slice(&arg0.to_le_bytes());
    packet.extend_from_slice(&arg1.to_le_bytes());
    packet.extend_from_slice(&(data.len() as u32).to_le_bytes());
    packet.extend_from_slice(&0u32.to_le_bytes());
    packet.extend_from_slice(&(command ^ 0xffff_ffff).to_le_bytes());
    packet.extend_from_slice(data);
    stream.write_all(&packet).unwrap();
}

/// The next packet an adb host reads: command, arg0, arg1, payload.
fn adb_read(stream: &mut TcpStream) -> (u32, u32, u32, Vec<u8>) {
    let mut head = [0u8; 24];
    stream.read_exact(&mut head).unwrap();
    let word = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap());
    let length = word(12) as usize;
    let mut data = vec![0u8; length];
    if length > 0 {
        stream.read_exact(&mut data).unwrap();
    }
    (word(0), word(4), word(8), data)
}

fn http_request(head: &str, body: &[u8]) -> Vec<u8> {
    let mut stream = TcpStream::connect(("127.0.0.1", HTTP_PORT)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(stream, "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
    stream.write_all(body).unwrap();
    let mut out = Vec::new();
    stream.read_to_end(&mut out).unwrap();
    out
}

fn http_split(answer: &[u8]) -> (String, &[u8]) {
    let at = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    (String::from_utf8_lossy(&answer[..at]).into_owned(), &answer[at..])
}

fn url_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn base64_encode(text: &str) -> String {
    // The tiny encoder an HTTP Basic client needs, with no dependency of
    // its own in this test.
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = text.as_bytes();
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (a << 16) | (b << 8) | c;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

