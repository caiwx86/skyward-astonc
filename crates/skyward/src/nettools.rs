//! The servers the recovery offers over its own WLAN, and a package
//! downloaded from a URL: what the pages' loop holds of them from one turn
//! to the next. Nothing here touches the USB port or the stock adbd; the
//! servers take themselves off when their time is up or the WLAN's address
//! goes away.

use anyhow::{ensure, Context, Result};
use skyward_net::download::{self, Progress};
use skyward_net::http::{self, Servers};
use skyward_net::serve::{self, Bundle, Options, Words};
use skyward_ui::app::{NetDownload, NetworkState};
use std::fs;
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The folder the servers show, internal storage once it opens.
pub const SHARED: &str = "/sdcard";
/// Where the exported logs are put for `GET /logs` and FTP.
pub const LOGS: &str = "/skyward/run/nettools/logs";
/// Where a package downloaded from a URL goes, for the install page to
/// choose it.
pub const DOWNLOADS: &str = "/sdcard/Download";
/// A computer can leave a long address here over MTP, adb or the file
/// page, as other recovery forks let it do with `link.txt`.
pub const LINK: &str = "/sdcard/Download/link.txt";

/// How far a URL download came, and how it ended.
pub enum Event {
    Progress { done: u64, total: u64 },
    Ended { sha256: Result<String, String> },
}

/// A download on a thread of its own, with the flag that stops it.
pub struct Download {
    pub name: String,
    stop: Arc<AtomicBool>,
    pub worker: skyward_sys::worker::Worker<Event>,
}

pub struct NetTools {
    bundle: Option<Bundle>,
    read_only: bool,
    /// Addresses a browser left that are waiting for the downloader.
    pending: std::collections::VecDeque<String>,
    /// What the pages show of the download, as last told.
    shown: Option<NetDownload>,
    pub download: Option<Download>,
}

impl NetTools {
    pub fn new() -> NetTools {
        NetTools { bundle: None, read_only: false, pending: std::collections::VecDeque::new(), shown: None, download: None }
    }

    /// Turn the three servers on for the address the WLAN gave, with the
    /// account the pages let the user type.
    pub fn start(&mut self, address: Ipv4Addr, read_only: bool, user: String, password: String, pin: String) -> Result<Words> {
        ensure!(self.bundle.is_none(), "the network servers are on already");
        fs::create_dir_all(LOGS).with_context(|| format!("make {LOGS}"))?;
        ensure!(Path::new(SHARED).is_dir(), "internal storage is not open yet");
        let bundle = Bundle::start(Options {
            root: SHARED.into(),
            logs: LOGS.into(),
            address,
            read_only,
            lifetime: serve::LIFETIME,
            user,
            password,
            pin,
        })?;
        let words = bundle.words.clone();
        self.bundle = Some(bundle);
        self.read_only = read_only;
        Ok(words)
    }

    /// Take the servers off; their listeners go with them.
    pub fn stop(&mut self) {
        if let Some(bundle) = self.bundle.take() {
            bundle.stop();
        }
    }

    /// The addresses a browser left that can be started now. One at a
    /// time: while a package is coming down, the rest wait here instead
    /// of being refused and lost.
    pub fn take_asked(&mut self) -> Vec<String> {
        self.pending.extend(self.bundle.as_ref().map(Bundle::take_asked).unwrap_or_default());
        if self.download.is_some() {
            return Vec::new();
        }
        self.pending.pop_front().into_iter().collect()
    }

    /// Follow the pages' read-only switch on a bundle that is already on,
    /// without taking its connections down.
    pub fn follow_read_only(&mut self, on: bool) {
        self.read_only = on;
        if let Some(bundle) = &self.bundle {
            bundle.set_read_only(on);
        }
    }

    /// Words typed on the pages' keyboard take effect on a running bundle
    /// at once, so the switch need not be turned off and on again.
    pub fn follow_words(&mut self, user: String, password: String, pin: String) {
        if let Some(bundle) = self.bundle.as_mut()
            && bundle.credentials() != (user.clone(), password.clone(), pin.clone())
        {
            bundle.set_credentials(user, password, pin);
        }
    }

    pub fn expired(&self) -> bool {
        self.bundle.as_ref().is_some_and(Bundle::expired)
    }

    /// Whether the phone has to stay awake for the servers or a download.
    pub fn busy(&self) -> bool {
        self.bundle.is_some() || self.download.is_some()
    }

    /// The address the servers were turned on for, if they were.
    pub fn address(&self) -> Option<Ipv4Addr> {
        self.bundle.as_ref().map(|b| b.words.address)
    }

    /// What the network tools page shows, for the address the WLAN has
    /// now. The words are shown only while the servers are on.
    pub fn state(&self, address: Option<Ipv4Addr>) -> NetworkState {
        let words = self.bundle.as_ref().map(|b| &b.words);
        NetworkState {
            on: self.bundle.is_some(),
            address: address.map(|a| a.to_string()),
            user: words.map(|w| w.user.clone()).unwrap_or_default(),
            password: words.map(|w| w.password.clone()).unwrap_or_default(),
            pin: words.map(|w| w.pin.clone()).unwrap_or_default(),
            left: self.bundle.as_ref().map(|b| b.left().as_secs() / 60).unwrap_or(0),
            read_only: self.read_only,
            ftp_port: words.map(|w| w.ftp_port).unwrap_or(serve::FTP_PORT),
            http_port: words.map(|w| w.http_port).unwrap_or(serve::HTTP_PORT),
            adb_port: words.map(|w| w.adb_port).unwrap_or(serve::ADB_PORT),
            download: self.shown.clone(),
        }
    }

    /// Start downloading the package at `url` into the downloads folder,
    /// telling the page how far it comes.
    pub fn download(&mut self, url: String, servers: Servers) -> Result<()> {
        ensure!(self.download.is_none(), "a package is being downloaded already");
        let name = name_of(&url)?;
        let path = Path::new(DOWNLOADS).join(&name);
        let stop = Arc::new(AtomicBool::new(false));
        self.shown = Some(NetDownload { name: name.clone(), done: 0, total: 0, going: true, failed: None });
        let (going, gone, at) = (url.clone(), stop.clone(), path.clone());
        let worker = skyward_sys::worker::Worker::start("net-download", move |teller| {
            let agent = http::agent(servers);
            let mut progress = |p: Progress| {
                if let Progress::Downloading { done, total } = p {
                    teller.tell(Event::Progress { done, total });
                }
            };
            let sha256 = download::fetch_url(&agent, &going, &at, &gone, &mut progress).map_err(|e| format!("{e:#}"));
            teller.tell(Event::Ended { sha256 });
        })?;
        self.download = Some(Download { name, stop, worker });
        Ok(())
    }

    /// Stop the download and let its thread go.
    pub fn stop_download(&mut self) {
        if let Some(d) = self.download.take() {
            d.stop.store(true, Ordering::Relaxed);
            drop(d.worker);
            self.shown = None;
            self.pending.clear();
        }
    }

    /// Take in what the download's thread told, and say what the page
    /// should report of it.
    pub fn take_events(&mut self) -> Vec<String> {
        let mut said = Vec::new();
        let events = self.download.as_ref().map(|d| d.worker.events()).unwrap_or_default();
        for event in events {
            match event {
                Event::Progress { done, total } => {
                    if let Some(job) = self.shown.as_mut() {
                        job.done = done;
                        job.total = total;
                    }
                }
                Event::Ended { sha256 } => {
                    if let Some(job) = self.shown.as_mut() {
                        job.going = false;
                        job.failed = sha256.as_ref().err().cloned();
                    }
                    let name = self.download.as_ref().map(|d| d.name.clone()).unwrap_or_else(|| "the package".into());
                    if let Some(d) = self.download.take() {
                        drop(d.worker);
                    }
                    match sha256 {
                        Ok(hex) => said.push(format!("{name} downloaded, SHA256 {hex}")),
                        Err(why) => said.push(format!("{name} not downloaded: {why}")),
                    }
                }
            }
        }
        said
    }

}

/// The first address a computer left in `link.txt`, if it is one the
/// downloader may be given.
pub fn read_link() -> Result<String> {
    read_link_from(Path::new(LINK))
}

fn read_link_from(path: &Path) -> Result<String> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let url = text.lines().map(str::trim).find(|line| !line.is_empty() && !line.starts_with('#')).unwrap_or("").to_string();
    ensure!(skyward_net::web::url_ok(&url), "{} holds no http or https address", path.display());
    Ok(url)
}

/// A plain file name from the end of a URL, without its query or a path of
/// its own; a URL that gives none is not one of a package.
fn name_of(url: &str) -> Result<String> {
    let last = url.split(['?', '#']).next().unwrap_or(url).rsplit('/').next().unwrap_or("");
    let name = last.replace(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '.' | '_' | '-'), "_");
    ensure!(!name.is_empty() && name != "." && name != ".." && name.len() <= 120, "the URL names no package file");
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_url_gives_a_plain_file_name() {
        assert_eq!(name_of("https://example.com/ota/update.zip").unwrap(), "update.zip");
        assert_eq!(name_of("https://example.com/a.zip?token=1&x=2").unwrap(), "a.zip");
        assert_eq!(name_of("https://example.com/a b.zip").unwrap(), "a_b.zip");
        assert!(name_of("https://example.com/").is_err());
        assert!(name_of("https://example.com/../").is_err());
    }

    #[test]
    fn a_link_file_gives_its_first_address() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("link.txt");
        assert!(read_link_from(&at).is_err());
        fs::write(&at, "# a comment\n  https://example.com/ota/update.zip  \n").unwrap();
        assert_eq!(read_link_from(&at).unwrap(), "https://example.com/ota/update.zip");
        fs::write(&at, "file:///etc/passwd\n").unwrap();
        assert!(read_link_from(&at).is_err());
    }
}
