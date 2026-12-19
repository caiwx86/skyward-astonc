//! Patch the phone's `init_boot` with KernelSU's LKM on a thread of its own,
//! so reading the partition, unpacking its ramdisk, writing it back and
//! laying the manager out never holds the UI's loop.

use anyhow::{Context, Result};
use skyward_kernelsu::Assets;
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
    Patch { slot: skyward_vab::Slot, adb: PathBuf },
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
    pub module: PathBuf,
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
                    Task::Patch { slot, adb } => patch(&by_name, &resources, slot, &adb),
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

/// Read the carried resources and patch the slot's `init_boot`.
fn patch(by_name: &Path, resources: &Resources, slot: skyward_vab::Slot, adb: &Path) -> Result<skyward_kernelsu::Applied> {
    let read = |path: &Path| -> Result<Vec<u8>> { std::fs::read(path).with_context(|| format!("read {}", path.display())) };
    let (init, module, daemon, manager) = (
        read(&resources.init)?,
        read(&resources.module)?,
        read(&resources.daemon)?,
        read(&resources.manager)?,
    );
    let partition = by_name.join(format!("{}{}", skyward_kernelsu::INIT_BOOT, slot.suffix()));
    let assets = Assets { init: &init, module: &module, daemon: &daemon, manager: &manager };
    skyward_kernelsu::apply(&partition, adb, &assets)
}
