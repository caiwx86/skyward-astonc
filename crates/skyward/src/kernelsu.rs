//! Patch the phone's `init_boot` with KernelSU's LKM on a thread of its own,
//! so reading the partition, unpacking its ramdisk, writing it back and
//! laying the manager out never holds the UI's loop.

use anyhow::{Context, Result, bail};
use skyward_kernelsu::{Assets, Module};
use skyward_sys::worker::Worker;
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
        let worker = Worker::start("kernelsu", move |tell| {
            while let Ok(task) = todo.recv() {
                let _ = tell.tell(Event::Started);
                let result = match task {
                    Task::Patch { slot, adb, kmi } => patch(&by_name, &resources, slot, &adb, kmi),
                };
                let event = match result {
                    Ok(applied) => Event::Done(applied),
                    Err(e) => Event::Failed(format!("{e:#}")),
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
    let kmi = match asked {
        Some(kmi) => kmi,
        None => detect_kmi(by_name, slot)?,
    };
    let partition = by_name.join(format!("{}{}", skyward_kernelsu::INIT_BOOT, slot.suffix()));
    let assets = Assets { init: &init, modules: &modules, daemon: &daemon, manager: &manager };
    skyward_kernelsu::apply(&partition, adb, &assets, &kmi)
}

/// The KMI of the kernel that slot boots, read off its boot image's
/// `Linux version` banner, gzip-compressed ones included. Where that
/// says nothing, the recovery's own kernel version is the next best
/// answer — it is the stock build's kernel the phone was made on.
fn detect_kmi(by_name: &Path, slot: skyward_vab::Slot) -> Result<String> {
    let boot = by_name.join(format!("boot{}", slot.suffix()));
    if let Ok(image) = std::fs::read(&boot)
        && let Some(kmi) = skyward_kernelsu::kmi_from_boot(&image)
    {
        return Ok(kmi);
    }
    if let Ok(version) = std::fs::read("/proc/version")
        && let Some(kmi) = skyward_kernelsu::kmi_from_version(&version)
    {
        return Ok(kmi);
    }
    bail!("the kernel's KMI could not be read; choose a kernel version on the KernelSU page")
}
