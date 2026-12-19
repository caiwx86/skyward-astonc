//! The functions the USB port offers, which init sets up as
//! `sys.usb.config` asks. While the recovery waits the port rests: it
//! offers adb while adb is on, and files over MTP while file transfer is
//! on, each whatever the other does, and nothing with both off.

use crate::{prop, set_prop, wait_prop};
use anyhow::{ensure, Context, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

static ADB: AtomicBool = AtomicBool::new(true);
static MTP: AtomicBool = AtomicBool::new(false);

/// Held by every call that asks init to change what the port offers, and
/// by a caller that keeps the port off while it does work a gadget must
/// not be active for: cnss's fs_ready may only be written with the port
/// down, and nothing may bring the gadget up in the middle of that.
static CHANGING: Mutex<()> = Mutex::new(());

fn changing() -> MutexGuard<'static, ()> {
    CHANGING.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether the port holds nothing: init has taken every function off it.
fn down() -> bool {
    ["sys.usb.config", "sys.usb.state"].iter().all(|name| prop(name).as_deref() == Some("none"))
}

/// What the port offers while nothing else has it.
pub fn resting() -> &'static str {
    rest(ADB.load(Ordering::Relaxed), MTP.load(Ordering::Relaxed))
}

/// What a port at rest offers with `adb` and file transfer each on or off.
fn rest(adb: bool, mtp: bool) -> &'static str {
    match (adb, mtp) {
        (true, true) => "mtp,adb",
        (true, false) => "adb",
        (false, true) => "mtp",
        (false, false) => "none",
    }
}

/// Whether a port offering `config` offers MTP.
pub fn offers_mtp(config: &str) -> bool {
    config.split(',').any(|function| function == "mtp")
}

/// Whether the port offers adb while it rests.
pub fn set_adb(on: bool) {
    ADB.store(on, Ordering::Relaxed);
}

/// Whether the port offers MTP while it rests: from when its function has
/// its descriptors until it goes.
pub fn set_mtp(on: bool) {
    MTP.store(on, Ordering::Relaxed);
}

/// Ask init for `config` and wait until it is in place. Going to "none"
/// also waits for adbd to be gone, so its function is free.
pub fn set(config: &str, timeout: Duration) -> Result<()> {
    let _one_at_a_time = changing();
    set_holding(config, timeout)
}

/// `set`, with the lock already held: for a caller that keeps the port's
/// lock across more than one step of a change, see `with_changing`.
pub fn set_holding(config: &str, timeout: Duration) -> Result<()> {
    set_prop("sys.usb.config", config)?;
    wait_prop("sys.usb.state", config, timeout)?;
    if config == "none" {
        let start = Instant::now();
        while !matches!(prop("init.svc.adbd").as_deref(), None | Some("stopped")) {
            ensure!(start.elapsed() < timeout, "adbd still runs {} ms after the port went to none", timeout.as_millis());
            thread::sleep(Duration::from_millis(10));
        }
    }
    Ok(())
}

/// Ask init for `config` without waiting for the port to take it on. It
/// waits for whatever holds the port off to finish first, so what it asks
/// for cannot come up in the middle of that.
pub fn request(config: &str) -> Result<()> {
    let _one_at_a_time = changing();
    set_prop("sys.usb.config", config)
}

/// Hand the port to `config` through "none", which stops the programs
/// serving it and takes every function off; init then sets the port up
/// once the programs behind the new configuration are ready. A port that
/// holds nothing already is not asked for "none" again: init would run its
/// rule for "none" once more, after `config` is asked for, and the rule's
/// last line writes whatever is asked for then as the port's state, before
/// the port is set up.
pub fn switch(config: &str, timeout: Duration) -> Result<()> {
    let _one_at_a_time = changing();
    switch_holding(config, timeout)
}

/// `switch`, with the lock already held.
fn switch_holding(config: &str, timeout: Duration) -> Result<()> {
    if !down() {
        set_holding("none", timeout)?;
    }
    if config == "none" {
        return Ok(());
    }
    set_holding(config, timeout)
}

/// Run `work` with the port's change lock held. A caller that sets a
/// function's ready property and then asks for the function as one change
/// uses this, with `set_holding` for the second step: neither another
/// change of the port nor a `with_port_off` can come between them.
pub fn with_changing<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    let _one_at_a_time = changing();
    work()
}

/// Run `work` with the port held off, so no USB gadget is active while it
/// runs: cnss's fs_ready may only be written then. Where the port is up,
/// it is taken through "none" first, and handed back to what the recovery
/// wants it to offer once `work` returns, whether it succeeded or not.
/// Every change to the port takes the same lock, so nothing can bring a
/// gadget back up while `work` runs.
pub fn with_port_off<T>(timeout: Duration, work: impl FnOnce() -> Result<T>) -> Result<T> {
    let _one_at_a_time = changing();
    let taken = !down();
    if taken {
        set_holding("none", timeout)?;
    }
    let done = work();
    let back = if taken {
        let restore = resting();
        if restore == "none" {
            Ok(())
        } else {
            set_holding(restore, timeout).with_context(|| format!("hand the port back to {restore}"))
        }
    } else {
        Ok(())
    };
    // The port is handed back even where `work` failed: returning its
    // error before the result of the restore would skip the restore, and
    // leave the port offering nothing for as long as the recovery runs.
    let out = done;
    back?;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_at_rest_offers_what_each_switch_says_whatever_the_other_does() {
        assert_eq!(rest(true, false), "adb");
        assert_eq!(rest(true, true), "mtp,adb");
        assert_eq!(rest(false, true), "mtp", "file transfer goes on with adb off");
        assert_eq!(rest(false, false), "none", "and with both off the port offers nothing");
    }

    #[test]
    fn a_configuration_tells_whether_it_offers_mtp() {
        assert!(offers_mtp("mtp,adb") && offers_mtp("mtp"));
        assert!(!offers_mtp("adb") && !offers_mtp("none") && !offers_mtp("sideload") && !offers_mtp("fastboot"));
    }
}
