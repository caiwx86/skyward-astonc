//! The phone's own programs that use the keys its secure world keeps.
//! Which they are and how each is started is read from the installed
//! system's own partitions, as its init and its service directories read
//! them, so no phone is told of them by hand, and a system that names them
//! otherwise after an update is followed as it is.

use anyhow::{Context, Result};
use skyward_config::Service;
use skyward_programs::naming::{self, Does};
use skyward_programs::phone::{self, Partition, Phone, PARTITIONS};
use skyward_programs::secure::{self, Driver, Step};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What the partitions of an installed system say that the recovery acts
/// on.
pub struct Found {
    /// Every service of the newer kind the phone describes: what its own
    /// service directory takes from the programs that register them, and
    /// what the recovery's is told of, so that each of the phone's
    /// programs registers there all it registers on the phone.
    pub described: Vec<String>,
    /// What to do to use the phone's keys, in order, or why the partitions
    /// do not say.
    pub steps: Result<Vec<Step>>,
}

/// What the partitions of the slot's installed system say. Which build of
/// the hardware a partition describes the phone's init may name itself as
/// the phone starts; where it does and the build has no name yet, the
/// recovery names it first, as the phone's scripts have init name it, and
/// reads the partitions as the phone so named.
///
/// `libraries` is where the libraries the phone's partitions were built
/// against are opened, on a phone that carries them as a bundle of their
/// own: each of its programs is given the folder among its own.
pub fn found(slot: skyward_vab::Slot, libraries: Option<&Path>) -> Result<Found> {
    let mut phone = read(slot, libraries)?;
    let unnamed = naming::steps(&phone)?;
    if !unnamed.is_empty() {
        // A program the phone's init runs to name its build that cannot run
        // here leaves its name unset, as init leaves it when the program
        // ends otherwise; the key service still has to be found and started.
        if let Err(e) = name(&unnamed) {
            let _ = skyward_sys::kmsg(&format!("the phone's init names were not all set: {e:#}"));
        }
        phone = read(slot, libraries)?;
    }
    Ok(Found { described: phone.told_of(), steps: secure::steps(&phone) })
}

/// The phone as the partitions of the slot's installed system describe it,
/// read with the properties its init has as it reads them: the
/// bootloader's, with those the recovery has set beside them as the
/// phone's init sets them, and the installed build's. `libraries` is as
/// [`found`] takes it.
fn read(slot: skyward_vab::Slot, libraries: Option<&Path>) -> Result<Phone> {
    let properties = skyward_info::installed_props(slot)?;
    let mounted = skyward_vab::mounted_partitions(slot)?;
    let mut partitions = Vec::new();
    for name in PARTITIONS {
        let named = format!("{name}{}", slot.suffix());
        match mounted.iter().find(|m| m.partition == named) {
            Some(partition) => partitions.push(Partition::mounted(name, &partition.mount_point)),
            // A partition that did not mount leaves its scripts and
            // descriptions out; the key service may still be named by the
            // ones that did, and must still start for the data partition
            // to open.
            None => {
                let _ = skyward_sys::kmsg(&format!("{named} is not mounted; its scripts and descriptions are left out"));
            }
        }
    }
    Phone::read(partitions, properties, libraries)
}

/// Do what the phone's init does to name the builds its partitions
/// describe: run each program to its end, and set each property to its
/// value as the properties stand by then, the programs having set theirs.
/// Init goes on however a program ends, and a property whose value names
/// one nobody has set stays unset, as init leaves it.
fn name(does: &[Does]) -> Result<()> {
    for one in does {
        match one {
            Does::Run(program) => match crate::services::once(program) {
                Ok(status) => skyward_sys::kmsg(&format!("ran {} {}, which ended: {status}", program.service.path, program.service.args.join(" ")))?,
                Err(e) => skyward_sys::kmsg(&format!("{} could not be run to name the build: {e:#}", program.service.path))?,
            },
            Does::Set { name, value } => match phone::expand(value, skyward_sys::prop) {
                Some(value) => match skyward_sys::set_prop(name, &value) {
                    Ok(()) => skyward_sys::kmsg(&format!("{name} is {value}, as the phone's init sets it"))?,
                    Err(e) => skyward_sys::kmsg(&format!("{name} could not be set to {value}: {e:#}"))?,
                },
                None => skyward_sys::kmsg(&format!("{name} stays unset, as the phone's init leaves it: nothing has set what {value} names"))?,
            },
        }
    }
    Ok(())
}

/// The programs among `steps`, as the recovery keeps them running.
pub fn programs(steps: &[Step]) -> Vec<Service> {
    secure::programs(steps).into_iter().map(|started| started.service.clone()).collect()
}

/// Whether the recovery serves the secure element service among `steps`.
pub fn serves_elements(steps: &[Step]) -> bool {
    steps.contains(&Step::ServeElements)
}

/// How long a driver may take to have its node made once its module is
/// loaded: it makes its device as it takes its chip up, and ueventd makes
/// the node once the kernel has told it of the device.
const NODE_MADE: Duration = Duration::from_secs(5);

/// Load the module of `driver` from the first of the `modules` folders
/// that has it, wait for the node it makes, and give the node the owner
/// and permissions the phone's own rules give it, which the secure
/// element's service opens it by.
fn drive(driver: &Driver, modules: &[PathBuf]) -> Result<()> {
    for path in skyward_modules::load(modules, &[driver.module.to_string()])? {
        skyward_sys::kmsg(&format!("loaded {}", path.display()))?;
    }
    skyward_sys::wait_file(Path::new(driver.node), NODE_MADE).with_context(|| format!("wait for the node {} makes", driver.module))?;
    skyward_sys::ueventd::apply_to(driver.node)?;
    skyward_sys::kmsg(&format!("{} is given the owner its phone describes", driver.node))
}

/// Do `steps` in order: start each program and wait until it is ready,
/// load the driver of the chip a secure element is in where one stands
/// among them, from the `modules` folders, and serve the secure element
/// service where it stands among them, which is after the secure elements'
/// own services have registered and before the weaver that reaches its
/// secure element through it starts. Each program names every folder its
/// libraries are looked for in.
///
/// One step that fails does not hold back the steps after it: the key
/// service comes before the credential service, the weaver and the boot
/// control, and has to start even where one of those cannot, so that the
/// data partition still opens. What failed is written to the kernel log
/// and given back once every step was tried.
pub fn start(steps: &[Step], modules: &[PathBuf]) -> Result<()> {
    let mut failed: Option<anyhow::Error> = None;
    for step in steps {
        let done = match step {
            Step::Start(program) => crate::services::start(std::slice::from_ref(program.as_ref()), None),
            Step::Drive(driver) => drive(driver, modules),
            Step::ServeElements => skyward_omapi::start().map(|readers| {
                let _ = skyward_sys::kmsg(&format!(
                    "{} is served, with a reader for each of {} secure elements: {}",
                    skyward_omapi::SERVICE,
                    readers.len(),
                    readers.join(", ")
                ));
            }),
        };
        if let Err(e) = done {
            let what = match step {
                Step::Start(program) => program.service.path.clone(),
                Step::Drive(driver) => format!("the driver {} of the secure element", driver.module),
                Step::ServeElements => skyward_omapi::SERVICE.to_string(),
            };
            let _ = skyward_sys::kmsg(&format!("{what} did not come up: {e:#}"));
            if failed.is_none() {
                failed = Some(e);
            }
        }
    }
    match failed {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// What `steps` are, a line each, as the `keys` command prints them.
pub fn describe(steps: &[Step]) -> Vec<String> {
    let mut lines = Vec::new();
    for step in steps {
        let program = match step {
            Step::Start(program) => program,
            Step::Drive(driver) => {
                lines.push(format!("load {}, which makes {}", driver.module, driver.node));
                continue;
            }
            Step::ServeElements => {
                lines.push(format!("serve {}", skyward_omapi::SERVICE));
                continue;
            }
        };
        let s = &program.service;
        let mut line = format!("start {}", s.path);
        for word in &s.args {
            line.push_str(&format!(" {word}"));
        }
        line.push_str(&format!("\n  as {} in {}", s.user.as_deref().unwrap_or("root"), if s.groups.is_empty() { "root".to_string() } else { s.groups.join(" ") }));
        if !s.capabilities.is_empty() {
            line.push_str(&format!(", keeping {}", s.capabilities.join(" ")));
        }
        for socket in &program.sockets {
            let owner = format!("{}:{}", socket.user.as_deref().unwrap_or("root"), socket.group.as_deref().unwrap_or("root"));
            line.push_str(&format!("\n  with the socket {} ({:?}, {:o}, {owner})", socket.name, socket.kind, socket.mode));
        }
        for (name, value) in &program.environment {
            line.push_str(&format!("\n  with {name}={value}"));
        }
        for ready in s.ready_property.iter().chain(&s.ready_service).chain(&s.ready_hardware_service) {
            line.push_str(&format!("\n  ready with {ready}"));
        }
        for name in &s.registers {
            line.push_str(&format!("\n  registering {name} as well"));
        }
        if program.anew {
            line.push_str("\n  started anew where an earlier recovery service left it running");
        }
        lines.push(line);
    }
    lines
}
