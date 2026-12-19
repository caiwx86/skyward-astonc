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

    let bundle = Bundle::start(Options {
        root: root.clone(),
        logs,
        address: Ipv4Addr::LOCALHOST,
        read_only: false,
        lifetime: Duration::from_secs(120),
    })
    .unwrap();
    let w = bundle.words.clone();
    assert_eq!(w.address, Ipv4Addr::LOCALHOST);
    assert!(w.user.starts_with("skyward"));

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

    // A wrong PIN pairs nothing, and an unpaired computer gets no transport.
    let other = format!("{:06}", (w.pin.parse::<u32>().unwrap() + 1) % 1_000_000);
    let mut pair = TcpStream::connect(("127.0.0.1", ADB_PORT)).unwrap();
    pair.write_all(format!("SKYWARD {other}\n").as_bytes()).unwrap();
    let mut answer = [0u8; 8];
    let n = pair.read(&mut answer).unwrap();
    assert_eq!(&answer[..n], b"NO\n");
    drop(pair);

    // The PIN pairs this computer; the next connection gets CNXN.
    let mut pair = TcpStream::connect(("127.0.0.1", ADB_PORT)).unwrap();
    pair.write_all(format!("SKYWARD {}\n", w.pin).as_bytes()).unwrap();
    let mut answer = [0u8; 8];
    let n = pair.read(&mut answer).unwrap();
    assert_eq!(&answer[..n], b"OK\n");

    let mut adb = TcpStream::connect(("127.0.0.1", ADB_PORT)).unwrap();
    adb.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut head = [0u8; 24];
    adb.read_exact(&mut head).unwrap();
    assert_eq!(&head[..4], &0x4e584e43u32.to_le_bytes(), "the device sends CNXN first");
    let length = u32::from_le_bytes(head[12..16].try_into().unwrap()) as usize;
    let mut banner = vec![0u8; length];
    adb.read_exact(&mut banner).unwrap();
    assert!(String::from_utf8_lossy(&banner).starts_with("device::"));
    drop(adb);

    bundle.stop();
    assert!(TcpStream::connect(("127.0.0.1", FTP_PORT)).is_err(), "the listeners are gone");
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

