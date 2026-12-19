//! What the network tools page shows of the servers turned on over the
//! WLAN, and of a package being downloaded from a URL.

use super::*;

/// How the servers and the download stand, as the runtime last told it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkState {
    /// The three servers are listening.
    pub on: bool,
    /// The address the WLAN gave, or nothing while it has none.
    pub address: Option<String>,
    pub user: String,
    pub password: String,
    pub pin: String,
    /// Minutes left before the servers take themselves off.
    pub left: u64,
    pub read_only: bool,
    /// The ports the servers took; the adb one may step away from 5555.
    pub ftp_port: u16,
    pub http_port: u16,
    pub adb_port: u16,
    /// A package being downloaded from a URL, and how it went.
    pub download: Option<NetDownload>,
}

/// Which of the three words the keyboard page is editing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NetField {
    #[default]
    User,
    Password,
    Pin,
}

/// One download from a URL, as the page shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetDownload {
    pub name: String,
    pub done: u64,
    pub total: u64,
    /// Some while it is going on, none once it ended.
    pub going: bool,
    /// Why it did not end with the package, or none once it did.
    pub failed: Option<String>,
}

impl App {
    /// The page's words for a WLAN that gave no address, for the runtime
    /// to say on its own toasts.
    pub fn network_offline(&self) -> &'static str {
        self.state.lang.pick(texts::network::OFFLINE)
    }

    /// What to say when a browser asked for a download to begin.
    pub fn network_download_asked(&self) -> &'static str {
        self.state.lang.pick(texts::network::ASKED)
    }

    /// The name of the row that exports the logs over the network.
    pub fn network_export_logs(&self) -> &'static str {
        self.state.lang.pick(texts::network::EXPORT_LOGS)
    }

    /// What the runtime last told of the servers and the download.
    pub fn set_network(&mut self, n: NetworkState) {
        if self.state.network == n {
            return;
        }
        self.state.network = n;
        self.refresh();
    }
}
