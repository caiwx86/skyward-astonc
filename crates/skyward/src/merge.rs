//! Merging an update into the slot the phone runs from, as libsnapshot
//! follows a merge: started where it has not begun, then looked at every
//! two seconds until it ends, the bootloader told where it stands through
//! the phone's own boot control. On a thread of its own for the screen.

use anyhow::{ensure, Context, Result};
use skyward_binder::driver::Binder;
use skyward_sys::worker::Worker;
use skyward_vab::boot::BootControl;
use skyward_vab::{Merge, Slot};
use std::os::fd::RawFd;
use std::thread;
use std::time::Duration;

/// How often a merge under way is looked at, as libsnapshot looks.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// Merge the update into `slot`, starting the merge first where `start`,
/// and follow it to its end, `each` told how every look at it went.
/// /metadata is writable while it runs, and read-only again after.
pub fn run(slot: Slot, start: bool, each: &mut dyn FnMut(&Merge)) -> Result<Merge> {
    let (binder, hardware) = (Binder::open()?, Binder::hardware()?);
    let control = BootControl::open(&binder, &hardware)?;
    let tell = |status| control.set_merge_status(status);
    skyward_vab::metadata_writable(true).context("make /metadata writable to merge the update")?;
    let merged = (|| -> Result<Merge> {
        if start {
            skyward_vab::start_merge(slot, &tell)?;
        }
        loop {
            let merge = skyward_vab::check_merge(slot, &tell)?;
            each(&merge);
            if !matches!(merge, Merge::Going(_)) {
                return Ok(merge);
            }
            thread::sleep(LOOK_EVERY);
        }
    })();
    let back = skyward_vab::metadata_writable(false).context("make /metadata read-only again");
    let merge = merged?;
    back?;
    Ok(merge)
}

/// Give up the update that waits to merge in the slot the phone runs
/// from: the update's state goes back to None (so update_engine can start
/// another), and the boot loader is told there is no merge. If the phone
/// already runs the update's target slot, the boot loader is also told to
/// start the source slot again: clearing snapshots leaves the target's
/// Virtual A/B-shrunk super extents in place, so it cannot be started.
pub fn cancel(slot: Slot) -> Result<()> {
    let (binder, hardware) = (Binder::open()?, Binder::hardware()?);
    let control = BootControl::open(&binder, &hardware)?;
    skyward_vab::metadata_writable(true).context("make /metadata writable to give the update up")?;
    let outcome = (|| -> Result<()> {
        let snaps = skyward_vab::snapshots::Snapshots::lock(true)?.context("no update is waiting to merge")?;
        let state = snaps.state()?;
        ensure!(
            matches!(state, skyward_vab::UpdateState::Initiated | skyward_vab::UpdateState::Unverified),
            "only an update being written or waiting to merge can be given up"
        );
        // An update that has been booted (Unverified, running from its target)
        // has Virtual A/B's shrunken super extents in this slot: clearing its
        // snapshots now would leave /mnt/product unreadable (bogus i_mode).
        // Its source slot was never touched, so start that slot next instead.
        // The Initiated (still writing) state keeps the current source slot.
        let source = if state == skyward_vab::UpdateState::Unverified {
            ensure!(snaps.side(slot)? == skyward_vab::snapshots::Side::Target, "the update does not wait in the slot the phone runs from");
            let source = snaps.source()?.context("the update names no source slot")?;
            ensure!(source != slot, "the update names the running slot as its source");
            Some(source)
        } else {
            None
        };
        let tell = |status| control.set_merge_status(status);
        snaps.cancel(&tell)?;
        if let Some(source) = source {
            // After cancel cleared the merge status, have the boot loader go
            // back to the source slot (the intact system from before the update).
            control.set_active(source).context("start the source slot after giving the update up")?;
        }
        Ok(())
    })();
    let back = skyward_vab::metadata_writable(false).context("make /metadata read-only again");
    outcome?;
    back?;
    Ok(())
}

pub enum Event {
    /// How a look at the merge went.
    Looked(Merge),
    /// The merge could not be started or followed, and why.
    Failed(String),
}

/// A merge followed on a thread of its own.
pub struct Merger {
    /// The screen lets it go once the merge has ended.
    worker: Worker<Event>,
}

impl Merger {
    /// Follow the merge into `slot` as [`run`] does, starting it first where
    /// `start`.
    pub fn start(slot: Slot, start: bool) -> Result<Merger> {
        let worker = Worker::start("merge", move |tell| {
            if let Err(e) = run(slot, start, &mut |merge| {
                tell.tell(Event::Looked(*merge));
            }) {
                tell.tell(Event::Failed(format!("{e:#}")));
            }
        })?;
        Ok(Merger { worker })
    }

    /// Readable while events wait.
    pub fn fd(&self) -> RawFd {
        self.worker.fd()
    }

    /// The events since the last call.
    pub fn events(&self) -> Vec<Event> {
        self.worker.events()
    }

    /// Whether the merge is no longer followed: it ended, or failed.
    pub fn ended(&self) -> bool {
        self.worker.ended()
    }
}
