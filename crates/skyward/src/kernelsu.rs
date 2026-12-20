//! Patch the phone's `init_boot` with KernelSU's LKM on a thread of its own,
//! so reading the partition, unpacking its ramdisk, writing it back and
//! laying the manager out never holds the UI's loop.

use anyhow::{Context, Result, bail};
use skyward_kernelsu::{Assets, Installed, Module};
use skyward_sys::worker::Worker;
use skyward_ui::app::{KernelSuSlot, KernelSuStatus};
use std::os::fd::RawFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};

/// The work asked of the patcher.
#[derive(Debug, Clone)]
pub enum Task {
    /// Patch the `init_boot` of this slot and put the manager under `adb`.
    /// `kmi` is the kernel version whose module to use, or none to read it
    /// off the slot's boot kernel.
    Patch { slot: skyward_vab::Slot, adb: PathBuf, kmi: Option<String> },
    /// Read what each slot has installed and what this recovery would
    /// write there, without changing either partition. `picked` is the
    /// KMI chosen by hand on the page, where there is one.
    Inspect { picked: Option<String> },
}

/// What the patcher tells the screen.
#[derive(Debug)]
pub enum Event {
    /// The patch is under way.
    Started,
    /// The patch went in; the image and the manager it wrote.
    Done(skyward_kernelsu::Applied),
    /// The patch did not go in, and why.
    Failed(String),
    /// The two slots' installed and pending KernelSU versions.
    Inspected([KernelSuSlot; 2]),
}

/// Where the resources the recovery carries sit in its ramdisk.
pub struct Resources {
    pub init: PathBuf,
    /// One `<KMI>.ko` per kernel generation, with its KMI.
    pub modules: Vec<(String, PathBuf)>,
    pub daemon: PathBuf,
    pub manager: PathBuf,
}

/// The patcher on a thread of its own.
pub struct Patcher {
    tasks: Sender<Task>,
    worker: Worker<Event>,
    busy: Arc<AtomicBool>,
}

impl Patcher {
    /// Start the thread. `by_name` is `/dev/block/by-name`, `resources` the
    /// paths of `ksuinit`, the LKM, the daemon and the manager in the
    /// recovery's ramdisk.
    pub fn start(by_name: PathBuf, resources: Resources) -> Result<Patcher> {
        let (tasks, todo) = mpsc::channel::<Task>();
        let busy = Arc::new(AtomicBool::new(false));
        let running = Arc::clone(&busy);
        // Fill the page's version rows before it is ever opened. The read
        // runs on the same thread as a patch, so it never holds the UI.
        let _ = tasks.send(Task::Inspect { picked: None });
        let worker = Worker::start("kernelsu", move |tell| {
            while let Ok(task) = todo.recv() {
                let event = match task {
                    Task::Patch { slot, adb, kmi } => {
                        let _ = tell.tell(Event::Started);
                        match patch(&by_name, &resources, slot, &adb, kmi) {
                            Ok(applied) => Event::Done(applied),
                            Err(e) => Event::Failed(format!("{e:#}")),
                        }
                    }
                    // Reading the versions is quiet: it must not say a
                    // patch is under way when the page is only opening.
                    Task::Inspect { picked } => Event::Inspected(inspect(&by_name, &resources, picked.as_deref())),
                };
                let told = tell.tell(event);
                running.store(false, Ordering::Release);
                if !told {
                    break;
                }
            }
        })?;
        Ok(Patcher { tasks, worker, busy })
    }

    pub fn send(&mut self, task: Task) {
        self.busy.store(true, Ordering::Release);
        if self.tasks.send(task).is_err() {
            self.busy.store(false, Ordering::Release);
        }
    }

    /// Ask for the version rows to be read again, after a patch has
    /// changed one of them. This does not make the page think a patch is
    /// running.
    pub fn inspect(&self, picked: Option<String>) {
        let _ = self.tasks.send(Task::Inspect { picked });
    }

    /// Whether a patch is under way, which keeps the screen from sleeping
    /// until its result has been heard.
    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }

    pub fn fd(&self) -> RawFd {
        self.worker.fd()
    }

    pub fn events(&self) -> Vec<Event> {
        self.worker.events()
    }
}

/// Read the carried resources and patch the slot's `init_boot`. The KMI
/// names which of the modules goes in; where none is asked for it is read
/// off that slot's boot kernel, or the kernel this recovery runs on.
fn patch(by_name: &Path, resources: &Resources, slot: skyward_vab::Slot, adb: &Path, asked: Option<String>) -> Result<skyward_kernelsu::Applied> {
    let read = |path: &Path| -> Result<Vec<u8>> { std::fs::read(path).with_context(|| format!("read {}", path.display())) };
    let (init, daemon, manager) = (read(&resources.init)?, read(&resources.daemon)?, read(&resources.manager)?);
    let held = resources
        .modules
        .iter()
        .map(|(kmi, path)| Ok((kmi.clone(), read(path)?)))
        .collect::<Result<Vec<(String, Vec<u8>)>>>()?;
    let modules: Vec<Module<'_>> = held.iter().map(|(kmi, bytes)| Module { kmi, bytes }).collect();
    let partition = by_name.join(format!("{}{}", skyward_kernelsu::INIT_BOOT, slot.suffix()));
    let assets = Assets { init: &init, modules: &modules, daemon: &daemon, manager: &manager };
    // The update that just wrote the other slot leaves the partition it
    // wrote marked read-only, as Android marks a block device it mounts
    // read-only.  Writing such a block device is refused with EPERM even
    // though it is not mounted; take the mark off for the patch and put
    // it back afterwards, as the installer does with the images it writes.
    let marked = skyward_block::read_only(&partition).with_context(|| format!("ask whether {} is read-only", partition.display()))?;
    if marked {
        skyward_block::set_read_only(&partition, false).with_context(|| format!("clear the read-only mark of {}", partition.display()))?;
        let _ = skyward_sys::kmsg(&format!("kernelsu: {} was marked read-only; the mark is off for the patch", partition.display()));
    }
    let outcome = (|| -> Result<skyward_kernelsu::Applied> {
        if let Some(kmi) = asked {
            return skyward_kernelsu::apply(&partition, adb, &assets, &kmi);
        }
        // Auto-detection may give more than one candidate (the target slot's
        // boot banner and the running kernel). Try each candidate that has a
        // bundled module instead of giving up on the first mismatch.
        let candidates = detect_kmis(by_name, slot);
        if candidates.is_empty() {
            bail!("the kernel's KMI could not be read; choose a kernel version on the KernelSU page");
        }
        for kmi in &candidates {
            if skyward_kernelsu::module_for(kmi, &modules).is_err() {
                continue;
            }
            return skyward_kernelsu::apply(&partition, adb, &assets, kmi);
        }
        let carried = modules.iter().map(|m| m.kmi).collect::<Vec<_>>().join(", ");
        bail!("no KernelSU module for the kernel KMI {}; this recovery carries: {carried}", candidates.join(", "));
    })();
    if marked && let Err(e) = skyward_block::set_read_only(&partition, true) {
        let _ = skyward_sys::kmsg(&format!("kernelsu: {} is left writable: {e:#}", partition.display()));
    }
    outcome
}

/// Read both slots' `init_boot` and `boot` partitions and compare what is
/// there with the module this recovery would write. A read failure is
/// shown as unreadable rather than as an unpatched slot, so the page never
/// claims a slot is safe when it could not look.
fn inspect(by_name: &Path, resources: &Resources, picked: Option<&str>) -> [KernelSuSlot; 2] {
    let mut rows = [KernelSuSlot::waiting(skyward_vab::Slot::A), KernelSuSlot::waiting(skyward_vab::Slot::B)];
    for (row, slot) in rows.iter_mut().zip([skyward_vab::Slot::A, skyward_vab::Slot::B]) {
        let installed = skyward_kernelsu::installed(by_name, slot.letter());
        match installed {
            Ok(Installed { version, kmi }) => {
                row.installed = version;
                row.installed_kmi = kmi;
            }
            Err(e) => {
                let _ = skyward_sys::kmsg(&format!("kernelsu: cannot read slot {} for the version row: {e:#}", slot.letter()));
                row.status = KernelSuStatus::Unreadable;
            }
        }

        let candidates: Vec<String> = match picked {
            Some(kmi) => vec![kmi.to_string()],
            None => detect_kmis(by_name, slot),
        };
        let pending = candidates.iter().find_map(|kmi| {
            resources
                .modules
                .iter()
                .find(|(name, _)| name == kmi)
                .map(|(name, path)| (name.clone(), path.clone()))
        });
        if let Some((kmi, path)) = pending {
            row.pending_kmi = Some(kmi);
            row.pending = std::fs::read(&path).ok().and_then(|bytes| skyward_kernelsu::version(&bytes));
        }

        if row.status != KernelSuStatus::Unreadable {
            row.status = version_status(&row);
        }
    }
    rows
}

/// How a slot's installed KernelSU compares with what this recovery would
/// write. Same version is up to date when the two KMI either match or one
/// cannot be read; an unread boot kernel banner must not turn the same
/// version into "版本不同". Different only when both KMIs are known and
/// really differ.
fn version_status(row: &KernelSuSlot) -> KernelSuStatus {
    match (&row.installed, &row.pending) {
        (_, None) => KernelSuStatus::NoModule,
        (None, Some(_)) => KernelSuStatus::NotPatched,
        (Some(have), Some(will)) if have == will => match (&row.installed_kmi, &row.pending_kmi) {
            (Some(have), Some(will)) if have != will => KernelSuStatus::Different,
            _ => KernelSuStatus::UpToDate,
        },
        (Some(_), Some(_)) => KernelSuStatus::Update,
    }
}

/// The KMIs the slot's boot kernel and the recovery's own kernel name, in
/// that order, without duplicates. A boot image's `Linux version` banner
/// works for uncompressed and gzip-compressed GKI kernels; the running
/// kernel is the fallback where the boot image cannot be read or names no
/// KMI.
fn detect_kmis(by_name: &Path, slot: skyward_vab::Slot) -> Vec<String> {
    let mut found = Vec::new();
    let boot = by_name.join(format!("boot{}", slot.suffix()));
    if let Ok(image) = std::fs::read(&boot)
        && let Some(kmi) = skyward_kernelsu::kmi_from_boot(&image)
    {
        found.push(kmi);
    }
    if let Ok(version) = std::fs::read("/proc/version")
        && let Some(kmi) = skyward_kernelsu::kmi_from_version(&version)
        && !found.contains(&kmi)
    {
        found.push(kmi);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(installed: Option<&str>, installed_kmi: Option<&str>, pending: Option<&str>, pending_kmi: Option<&str>) -> KernelSuSlot {
        KernelSuSlot {
            slot: skyward_vab::Slot::A,
            installed: installed.map(str::to_string),
            installed_kmi: installed_kmi.map(str::to_string),
            pending: pending.map(str::to_string),
            pending_kmi: pending_kmi.map(str::to_string),
            status: KernelSuStatus::Reading,
        }
    }

    #[test]
    fn the_same_version_is_not_different_when_its_kmi_cannot_be_read() {
        let same = row(Some("v4.1.0@BakaSU"), None, Some("v4.1.0@BakaSU"), Some("android13-5.15"));
        assert_eq!(version_status(&same), KernelSuStatus::UpToDate);
        let other = row(Some("v4.1.0@BakaSU"), Some("android12-5.10"), Some("v4.1.0@BakaSU"), Some("android13-5.15"));
        assert_eq!(version_status(&other), KernelSuStatus::Different, "known, different KMIs are still different");
        let unknown = row(Some("v4.1.0@BakaSU"), None, Some("v4.1.0@BakaSU"), None);
        assert_eq!(version_status(&unknown), KernelSuStatus::UpToDate);
        let newer = row(Some("v4.1.0@BakaSU"), None, Some("v4.2.0@BakaSU"), Some("android13-5.15"));
        assert_eq!(version_status(&newer), KernelSuStatus::Update);
    }
}
