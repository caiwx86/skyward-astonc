use anyhow::{ensure, Context, Result};
use clap::{Parser, Subcommand};
use sha2::{Digest, Sha256};
use skyward_config::ramdisk as paths;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

mod avb;
mod described;

use skyward_bootimg::{BootImage, Ramdisk};

/// Builds Skyward recovery images from a device's own stock images.
#[derive(Parser)]
#[command(name = "skyward-pack")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Print an image's header and the files in its ramdisk.
    List { image: PathBuf },
    /// Write one ramdisk file to stdout.
    Cat { image: PathBuf, path: String },
    /// Unpack and pack an image's ramdisk unchanged, to check that a rebuilt
    /// archive keeps every entry.
    Repack { image: PathBuf, out: PathBuf },
    /// Join a kernel and another image's ramdisk into one boot image.
    Boot {
        /// Image holding the kernel (the device's boot partition).
        #[arg(long)]
        kernel: PathBuf,
        /// Image holding the ramdisk.
        #[arg(long)]
        ramdisk: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Build a Skyward recovery image on top of the device's stock recovery:
    /// its init, adbd, SELinux policy and libraries stay, the recovery
    /// service becomes Skyward. The image fills the whole partition and ends
    /// in an unsigned AVB footer of its own.
    Recovery {
        /// The device's stock recovery image: the whole partition, as the
        /// phone or a full update package holds it, ending in its AVB footer.
        #[arg(long)]
        stock: PathBuf,
        /// Skyward built for the device (aarch64-linux-android).
        #[arg(long)]
        binary: PathBuf,
        /// The first program of a system installed beside the installed
        /// one, skyward-system-init built for the device and linked
        /// statically.
        #[arg(long)]
        system_init: PathBuf,
        /// The device configuration, devices/<codename>.toml.
        #[arg(long)]
        config: PathBuf,
        /// The UI typeface.
        #[arg(long)]
        font: PathBuf,
        /// The terminal's monospaced typeface.
        #[arg(long)]
        mono: PathBuf,
        /// The monospaced typeface's licence, which goes with it.
        #[arg(long)]
        mono_license: PathBuf,
        /// A folder holding KernelSU's LKM patch resources: `ksuinit`,
        /// `ksud`, `manager.apk` and a `kmi/` folder with one `<KMI>.ko`
        /// for each kernel the recovery can patch. The install page
        /// patches a system's init_boot with them after a system update
        /// or by hand.
        #[arg(long)]
        kernel_su: Option<PathBuf>,
        /// A folder holding the ColorOS 17 compatibility images, `abl.img`
        /// and `engineering_cdt.img`, written to the new slot's matching
        /// partitions after a ColorOS 17 system update is installed.
        #[arg(long)]
        coloros17: Option<PathBuf>,
        /// A folder holding everything the WLAN needs of its own for a
        /// phone whose WLAN reads no other partition: `wpa_supplicant`,
        /// under `lib64/` the libraries it needs beside the recovery's
        /// own, under `modules/` the driver's `.ko` files with their
        /// `modules.dep`, and under `firmware/` every file its drivers
        /// ask the firmware loader for. The device configuration names
        /// the same files under `skyward/wlan` in the ramdisk, and the
        /// recovery's ueventd rules are rewritten to look there.
        #[arg(long)]
        wlan: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Print the stock build a device's recovery is made on, as lines of
    /// name=value: its version, where its full update package is, and the
    /// SHA-256 of the recovery partition in that package. Given somewhere
    /// to write it, also take that partition out of the package on its
    /// server, reading only what the partition takes, and write it there
    /// once its SHA-256 is that one.
    Stock {
        /// The device configuration, devices/<codename>.toml.
        #[arg(long)]
        config: PathBuf,
        /// Where to write the stock recovery image.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Take what a device's own partitions say of the programs they carry
    /// out of its stock build's full update package on its server: the
    /// init scripts, the service descriptions, the accounts and the build
    /// properties of each partition that carries such programs, written
    /// under `out` as the partition and then the path in it. Only the
    /// parts of the package that hold these files are downloaded, each
    /// checked against the package's own sum of it.
    Described {
        /// The device configuration, devices/<codename>.toml.
        #[arg(long)]
        config: PathBuf,
        /// A partition to take them out of; vendor, odm and system_ext
        /// when none is named.
        #[arg(long = "partition")]
        partitions: Vec<String>,
        /// The folder to write the files under, which is not there yet.
        #[arg(long)]
        out: PathBuf,
    },
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::List { image } => list(&image),
        Cmd::Cat { image, path } => {
            let rd = Ramdisk::decode(&BootImage::read(&image)?.ramdisk)?;
            let e = rd.find(&path).with_context(|| format!("{path} is not in the ramdisk"))?;
            std::io::stdout().write_all(&e.data)?;
            Ok(())
        }
        Cmd::Repack { image, out } => {
            let mut img = BootImage::read(&image)?;
            img.ramdisk = Ramdisk::decode(&img.ramdisk)?.encode()?;
            write(&out, &img, &img.to_bytes()?)
        }
        Cmd::Boot { kernel, ramdisk, out } => {
            let mut img = BootImage::read(&ramdisk)?;
            img.kernel = BootImage::read(&kernel)?.kernel;
            write(&out, &img, &img.to_bytes()?)
        }
        Cmd::Recovery { stock, binary, system_init, config, font, mono, mono_license, kernel_su, coloros17, wlan, out } => {
            let size = partition_size(&stock)?;
            let mut img = BootImage::read(&stock)?;
            let mut rd = Ramdisk::decode(&img.ramdisk)?;
            // A stock recovery ramdisk has no third-party tree; refuse to build
            // on top of another custom recovery.
            if let Some(e) = rd.entries.iter().find(|e| e.name == "FFiles" || e.name.starts_with("twres")) {
                anyhow::bail!("{} holds {}, which is not a stock recovery", stock.display(), e.name);
            }
            let read = |p: &PathBuf| std::fs::read(p).with_context(|| format!("read {}", p.display()));
            let device = skyward_config::DeviceConfig::load(&config)?;
            rd.replace(paths::RECOVERY, read(&binary)?)?;
            // Some phones' init starts a recovery program of the maker's
            // beside the recovery service, which waits for a recovery that
            // is not this one, and reboots the phone when the minutes it
            // counts run out: init leaves it out where the configuration
            // names it.
            if let Some(name) = &device.recovery.supervisor {
                let rc = String::from_utf8(rd.find(INIT_RC).with_context(|| format!("{INIT_RC} is not in the ramdisk"))?.data.clone())
                    .with_context(|| format!("{INIT_RC} is not text"))?;
                let (left_out, found) = without_service(&rc, name);
                ensure!(found, "{INIT_RC} starts no service named {name}");
                rd.replace(INIT_RC, left_out.into_bytes())?;
            }
            // Install scripts look for the commands a stock recovery lacks
            // among its programs, and its unzip there too, a link to ziptool
            // until it points here; the recovery binary is each of them.
            let (_, recovery) = paths::RECOVERY.rsplit_once('/').expect("the recovery binary is in a folder");
            for command in paths::COMMANDS {
                rd.link(command, recovery)?;
            }
            rd.add(paths::SYSTEM_INIT, 0o755, read(&system_init)?)?;
            rd.add(paths::CONFIG, 0o644, read(&config)?)?;
            rd.add(paths::FONT, 0o644, read(&font)?)?;
            rd.add(paths::MONO, 0o644, read(&mono)?)?;
            rd.add(paths::MONO_LICENSE, 0o644, read(&mono_license)?)?;
            if let Some(dir) = &kernel_su {
                // KernelSU's LKM patch: the first program, the daemon the
                // module brings up, and the manager installed at first
                // boot. Under kmi/ sits one `<KMI>.ko` for every kernel
                // generation the recovery can patch; the page picks the
                // one the phone's boot kernel was built for.
                rd.add(paths::KSU_INIT, 0o755, read(&dir.join("ksuinit"))?)?;
                rd.add(paths::KSU_DAEMON, 0o755, read(&dir.join("ksud"))?)?;
                rd.add(paths::KSU_MANAGER, 0o644, read(&dir.join("manager.apk"))?)?;
                let mut modules = std::fs::read_dir(dir.join("kmi"))
                    .with_context(|| format!("read {}", dir.join("kmi").display()))?
                    .map(|entry| entry.map(|e| e.path()))
                    .collect::<std::io::Result<Vec<_>>>()?
                    .into_iter()
                    .filter(|path| path.extension().is_some_and(|ext| ext == "ko"))
                    .collect::<Vec<_>>();
                modules.sort();
                ensure!(!modules.is_empty(), "{} holds no KernelSU module", dir.join("kmi").display());
                for path in modules {
                    let kmi = path.file_stem().context("a module has no name")?.to_string_lossy();
                    rd.add(&format!("{}/{kmi}.ko", paths::KSU_MODULES), 0o644, read(&path)?)?;
                }
            }
            if let Some(dir) = &coloros17 {
                rd.add(paths::COLOROS17_ABL, 0o644, read(&dir.join("abl.img"))?)?;
                rd.add(paths::COLOROS17_ENGINEERING_CDT, 0o644, read(&dir.join("engineering_cdt.img"))?)?;
            }
            let carried = |path: &str| path.trim_start_matches('/').starts_with("skyward/wlan/");
            let own_modules = device.modules.sources.iter().any(|s| s == "skyward_wlan");
            if own_modules
                || device.wlan.as_ref().is_some_and(|w| carried(&w.supplicant) || w.libraries.iter().any(|l| carried(l)))
            {
                ensure!(wlan.is_some(), "{} names what the WLAN carries in the ramdisk; give --wlan <dir>", config.display());
            }
            if let Some(dir) = &wlan {
                let (supplicant, libraries) = wlan_files(dir)?;
                rd.add(paths::WLAN_SUPPLICANT, 0o755, read(&supplicant)?)?;
                for library in libraries {
                    let name = library
                        .file_name()
                        .and_then(|n| n.to_str())
                        .with_context(|| format!("{} is not a plain file name", library.display()))?;
                    rd.add(&format!("{}/{name}", paths::WLAN_LIBRARIES), 0o644, read(&library)?)?;
                }
                let modules = wlan_modules(dir)?;
                ensure!(!own_modules || modules.is_some(), "{} names WLAN modules carried in the ramdisk, but {} holds no modules/ folder", config.display(), dir.display());
                if let Some((dep, modules)) = modules {
                    rd.add(&format!("{}/modules.dep", paths::WLAN_MODULES), 0o644, read(&dep)?)?;
                    for path in modules {
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .with_context(|| format!("{} is not a plain file name", path.display()))?;
                        rd.add(&format!("{}/{name}", paths::WLAN_MODULES), 0o644, read(&path)?)?;
                    }
                }
                if let Some(firmware) = wlan_firmware(dir)? {
                    for (name, path) in firmware {
                        rd.add(&format!("{}/{name}", paths::WLAN_FIRMWARE), 0o644, read(&path)?)?;
                    }
                    // The phone's own ueventd rules name the odm and
                    // persist folders its WLAN firmware is taken from.
                    // Its rules on those partitions go on to add them
                    // back, but only after the folders named here, and
                    // every file the drivers ask for is in /etc/firmware
                    // once the recovery has put its own there.
                    let rc = String::from_utf8(rd.find(UEVENTD_RC).with_context(|| format!("{UEVENTD_RC} is not in the ramdisk"))?.data.clone())
                        .with_context(|| format!("{UEVENTD_RC} is not text"))?;
                    rd.replace(UEVENTD_RC, own_firmware_directories(&rc)?.into_bytes())?;
                }
            }
            // A stock ramdisk may run logd without any scheduling profiles,
            // and logd stops as soon as it cannot find the one it asks for.
            if rd.find(paths::TASK_PROFILES).is_none() {
                rd.add(paths::TASK_PROFILES, 0o644, TASK_PROFILES.to_vec())?;
            }
            rd.add(paths::MTP_RC, 0o644, MTP_RC.to_vec())?;
            // On an unlocked device adbd keeps root when ro.secure is 0 and
            // lets any computer in without authorization when ro.adb.secure is
            // 0; init lets a later line of a property file override an earlier
            // one. update_engine refuses a package built before the recovery
            // itself unless both of the last two are set; the recovery checks
            // packages against the installed system instead.
            let stock_props = &rd
                .find(paths::PROP_DEFAULT)
                .with_context(|| format!("{} is not in the ramdisk", paths::PROP_DEFAULT))?
                .data;
            let mut props = without(stock_props, &BUILD_VERSION);
            props.extend_from_slice(b"\nro.secure=0\nro.adb.secure=0\nro.debuggable=1\nro.ota.allow_downgrade=true\n");
            rd.replace(paths::PROP_DEFAULT, props)?;
            img.ramdisk = rd.encode()?;
            let bytes = img.to_bytes()?;
            // The bootloader holds the rollback index of each partition
            // against the one stored on the phone: the stock recovery set
            // the bar the built recovery has to keep up with, as an index
            // below it is refused as a rollback even unlocked.
            let rollback_index = avb::stock_rollback_index(&std::fs::read(&stock).with_context(|| format!("read {}", stock.display()))?)
                .with_context(|| format!("{} has no vbmeta image the rollback index is read of", stock.display()))?;
            write(&out, &img, &avb::footed(&bytes, "recovery", size, &Sha256::digest(&bytes), rollback_index)?)
        }
        Cmd::Stock { config, out } => {
            let stock = skyward_config::DeviceConfig::load(&config)?.stock.with_context(|| format!("{} names no stock build", config.display()))?;
            println!("version={}\npackage={}\nrecovery={}", stock.version, stock.package, stock.recovery);
            match out {
                Some(out) => take_stock_recovery(&stock, &out),
                None => Ok(()),
            }
        }
        Cmd::Described { config, partitions, out } => {
            let stock = skyward_config::DeviceConfig::load(&config)?.stock.with_context(|| format!("{} names no stock build", config.display()))?;
            let partitions = if partitions.is_empty() { skyward_programs::phone::PARTITIONS.map(str::to_string).to_vec() } else { partitions };
            described::take(&stock.package, &partitions, &out)
        }
    }
}

/// The partition a recovery is made on, as a full update package names it.
const RECOVERY: &str = "recovery";

/// The init rules a stock recovery's ramdisk starts its programs by.
const INIT_RC: &str = "system/etc/init/hw/init.rc";

/// The ueventd rules a stock ramdisk carries, whose firmware folders are
/// rewritten when the recovery carries the WLAN's firmware itself.
const UEVENTD_RC: &str = "system/etc/ueventd.rc";

/// The firmware folders a recovery carrying its own WLAN firmware names:
/// the loader's built-in first folder, the folder it carries them under,
/// and the modem partition's images for the ADSP and the secure services.
/// The odm and persist folders a phone names are left out; the rules on
/// those partitions add them back only after these, and every file the
/// drivers ask for is answered from `/etc/firmware` first.
const FIRMWARE_DIRECTORIES: &str = "firmware_directories /etc/firmware/ /skyward/wlan/firmware/ /firmware/image/ /vendor/firmware_mnt/image/";

/// Take the recovery partition out of the stock build's full update package
/// on its server, reading only what that partition takes of it, and write it
/// to `out` once its SHA-256 is the one the configuration names.
fn take_stock_recovery(stock: &skyward_config::Stock, out: &Path) -> Result<()> {
    let parent = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).with_context(|| format!("make {}", parent.display()))?;
    // Taken out beside where it goes, so it is moved there whole.
    let work = tempfile::Builder::new().prefix(".stock").tempdir_in(parent).with_context(|| format!("make a folder in {}", parent.display()))?;
    let payload = unpayload::Payload::open_url(&stock.package).with_context(|| format!("open {}", stock.package))?;
    let options = unpayload::ExtractOptions { output_dir: work.path().to_path_buf(), partitions: vec![RECOVERY.into()], ..Default::default() };
    let report = |event: unpayload::Event<'_>| match event {
        unpayload::Event::Started { partitions } => {
            for (name, bytes) in partitions {
                println!("taking {name} out of the package: {bytes} bytes");
            }
        }
        unpayload::Event::Extracted(image) => println!("took {} out: {} bytes", image.partition, image.size),
        unpayload::Event::Progress { .. } => {}
    };
    let taken = payload.extract(&options, &report).with_context(|| format!("take {RECOVERY} out of {}", stock.package))?;
    let image = taken.iter().find(|i| i.partition == RECOVERY).with_context(|| format!("{} holds no {RECOVERY} partition", stock.package))?;
    let sum = hex::encode(image.sha256.as_deref().context("the package's own sum of the image was not checked")?);
    ensure!(sum == stock.recovery, "the {RECOVERY} partition in {} has the SHA-256 {sum}, where the configuration names {}", stock.package, stock.recovery);
    std::fs::rename(&image.path, out).with_context(|| format!("move {} to {}", image.path.display(), out.display()))?;
    println!("wrote {} ({} bytes), its SHA-256 the one the configuration names", out.display(), image.size);
    Ok(())
}

/// The size of the partition `stock` fills: all of it, as the phone and a
/// full update package hold it, which its AVB footer ends.
fn partition_size(stock: &Path) -> Result<usize> {
    let mut file = File::open(stock).with_context(|| format!("open {}", stock.display()))?;
    let size = file.metadata().with_context(|| format!("stat {}", stock.display()))?.len();
    let mut magic = [0u8; 4];
    if size >= 64 {
        file.seek(SeekFrom::Start(size - 64)).with_context(|| format!("seek in {}", stock.display()))?;
        file.read_exact(&mut magic).with_context(|| format!("read {}", stock.display()))?;
    }
    ensure!(
        &magic == b"AVBf",
        "{} does not end in an AVB footer; give the whole recovery partition, as the phone or a full update package holds it",
        stock.display()
    );
    Ok(usize::try_from(size)?)
}

/// What a recovery image says about the build it is: the version and patch
/// levels of its own ramdisk's system and vendor partition, which are older
/// than those installed beside it whenever the phone has taken an update.
/// The phone's secure services read these to tell the secure world which
/// build is running, and keys the installed system made are refused when
/// they say the wrong one, so they are left out here for the recovery to
/// fill in from the installed system once it has that mounted.
const BUILD_VERSION: [&str; 3] = ["ro.build.version.release", "ro.build.version.security_patch", "ro.vendor.build.security_patch"];

/// The scheduling profiles a recovery's programs look up by name. A
/// recovery's cgroup setup mounts no controllers, so of all a system's
/// profiles do, only the timer slack applies here.
const TASK_PROFILES: &[u8] = include_bytes!("task_profiles.json");

/// The init rules that give the USB port file transfer, beside adb or
/// alone, which a stock recovery does not offer.
const MTP_RC: &[u8] = include_bytes!("mtp.rc");

/// `rc` with the service `name` left out: the block that declares it, from
/// its own line to the last of the options under it, and every command that
/// starts, stops or restarts it, each commented out. Gives whether either
/// was there.
fn without_service(rc: &str, name: &str) -> (String, bool) {
    let declared = format!("service {name}");
    let mut out = String::with_capacity(rc.len());
    let mut found = false;
    let mut in_block = false;
    for line in rc.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let command = body.trim();
        // A line of its own begins an action or a service, and the lines
        // under it are its own; a blank line or a comment leaves both as
        // they were.
        if !(body.starts_with(' ') || body.starts_with('\t')) && !command.is_empty() && !command.starts_with('#') {
            in_block = command.strip_prefix(&declared).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '));
            found |= in_block;
        }
        let called = ["start ", "stop ", "restart "].iter().any(|c| command.strip_prefix(c).is_some_and(|rest| rest == name));
        found |= called;
        // The comments and blank lines of the block are left as they are:
        // init reads them for nothing, and "# " before them hides only how
        // the block was laid out.
        let own = in_block && !command.is_empty() && !command.starts_with('#');
        if own || called {
            out.push_str("# ");
        }
        out.push_str(line);
    }
    (out, found)
}

/// A property file without the lines that set any of `names`.
fn without(props: &[u8], names: &[&str]) -> Vec<u8> {
    let mut out = Vec::with_capacity(props.len());
    for line in props.split_inclusive(|b| *b == b'\n') {
        let key = line.split(|b| *b == b'=').next().unwrap_or_default();
        if !names.iter().any(|n| n.as_bytes() == key) {
            out.extend_from_slice(line);
        }
    }
    out
}

/// Write `bytes`, the image `img` makes, to `out`.
fn write(out: &Path, img: &BootImage, bytes: &[u8]) -> Result<()> {
    std::fs::write(out, bytes).with_context(|| format!("write {}", out.display()))?;
    println!(
        "wrote {} ({} bytes kernel, {} bytes ramdisk, {} bytes in all)",
        out.display(),
        img.kernel.len(),
        img.ramdisk.len(),
        bytes.len()
    );
    Ok(())
}

fn list(image: &Path) -> Result<()> {
    let img = BootImage::read(image)?;
    let h = &img.header;
    println!(
        "header v{}  kernel {} bytes  ramdisk {} bytes  {:?}",
        h.header_version(),
        img.kernel.len(),
        img.ramdisk.len(),
        h.osversionpatch
    );
    if img.ramdisk.is_empty() {
        return Ok(());
    }
    let rd = Ramdisk::decode(&img.ramdisk)?;
    for e in &rd.entries {
        println!("{:06o} {:>5}:{:<5} {:>10}  {}", e.mode, e.uid, e.gid, e.data.len(), e.name);
    }
    println!("{} entries", rd.entries.len());
    Ok(())
}

/// The files of a WLAN bundle the recovery carries: `wpa_supplicant` and
/// the `.so` libraries under `lib64/`, sorted by name. A folder without
/// the program or without a library is refused.
fn wlan_files(dir: &Path) -> Result<(PathBuf, Vec<PathBuf>)> {
    let supplicant = dir.join("wpa_supplicant");
    ensure!(supplicant.is_file(), "{} holds no wpa_supplicant", dir.display());
    let lib64 = dir.join("lib64");
    let mut libraries: Vec<PathBuf> = std::fs::read_dir(&lib64)
        .with_context(|| format!("read {}", lib64.display()))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "so"))
        .collect();
    libraries.sort();
    ensure!(!libraries.is_empty(), "{} holds no .so libraries", lib64.display());
    for path in &libraries {
        ensure!(path.is_file(), "{} is not a file", path.display());
    }
    Ok((supplicant, libraries))
}

/// The modules of a WLAN bundle the recovery carries: `modules.dep` and
/// the `.ko` files beside it, sorted by name. A bundle with a `modules/`
/// folder that has no `modules.dep` or no module is refused; one without
/// the folder carries no modules at all.
fn wlan_modules(dir: &Path) -> Result<Option<(PathBuf, Vec<PathBuf>)>> {
    let folder = dir.join("modules");
    if !folder.is_dir() {
        return Ok(None);
    }
    let dep = folder.join("modules.dep");
    ensure!(dep.is_file(), "{} holds no modules.dep", folder.display());
    let mut modules: Vec<PathBuf> = std::fs::read_dir(&folder)
        .with_context(|| format!("read {}", folder.display()))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "ko"))
        .collect();
    modules.sort();
    ensure!(!modules.is_empty(), "{} holds no .ko modules", folder.display());
    for path in &modules {
        ensure!(path.is_file(), "{} is not a file", path.display());
    }
    Ok(Some((dep, modules)))
}

/// The firmware of a WLAN bundle the recovery carries: every file under
/// `firmware/`, as its relative name and its path, sorted by name. A
/// bundle with a `firmware/` folder that holds no file is refused; one
/// without the folder carries no firmware at all.
fn wlan_firmware(dir: &Path) -> Result<Option<Vec<(String, PathBuf)>>> {
    let root = dir.join("firmware");
    if !root.is_dir() {
        return Ok(None);
    }
    let mut files = Vec::new();
    collect_firmware(&root, Path::new(""), &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    ensure!(!files.is_empty(), "{} holds no firmware", root.display());
    Ok(Some(files))
}

/// Every file under `root` at `rel`, with the name the loader will ask for.
fn collect_firmware(root: &Path, rel: &Path, files: &mut Vec<(String, PathBuf)>) -> Result<()> {
    let at = root.join(rel);
    for entry in std::fs::read_dir(&at).with_context(|| format!("read {}", at.display()))? {
        let entry = entry.with_context(|| format!("read {}", at.display()))?;
        // A directory entry's name is one plain component; `file_name`
        // cannot hold a path or a `..` a ramdisk entry could escape with.
        let name = entry.file_name();
        let child = rel.join(&name);
        let path = root.join(&child);
        if path.is_dir() {
            collect_firmware(root, &child, files)?;
        } else {
            let name = child.to_str().with_context(|| format!("{} is not a plain firmware name", path.display()))?;
            files.push((name.to_string(), path));
        }
    }
    Ok(())
}

/// `rc` with the firmware folders the phone names replaced by the ones
/// the recovery carries, and the imports of the odm's own extra firmware
/// rules commented out. Every other line, in particular the device node
/// permissions of the phone's own vendor and odm rules, stays as it was.
fn own_firmware_directories(rc: &str) -> Result<String> {
    let mut out = String::with_capacity(rc.len() + FIRMWARE_DIRECTORIES.len());
    let mut found = false;
    for line in rc.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let command = body.trim();
        if command.starts_with("firmware_directories") {
            // Leave the phone's line as a comment so what it named is
            // still legible in the built recovery.
            out.push_str("# ");
            out.push_str(body);
            out.push('\n');
            out.push_str(FIRMWARE_DIRECTORIES);
            out.push('\n');
            found = true;
            continue;
        }
        // The reserve rc only adds another persist folder, and the wifi
        // rc it names does not exist on the phone: neither is a rule the
        // recovery has to import.
        if ["import /odm/etc/ueventd.reserve.rc", "import /odm/etc/ueventd.wifi.rc"].contains(&command) {
            out.push_str("# ");
        }
        out.push_str(line);
    }
    ensure!(found, "{UEVENTD_RC} names no firmware_directories line");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wlan_bundle_carries_its_program_and_sorted_libraries() {
        let dir = tempfile::tempdir().unwrap();
        let lib64 = dir.path().join("lib64");
        std::fs::create_dir_all(&lib64).unwrap();
        std::fs::write(dir.path().join("wpa_supplicant"), b"program").unwrap();
        std::fs::write(lib64.join("b.so"), b"b").unwrap();
        std::fs::write(lib64.join("a.so"), b"a").unwrap();
        std::fs::write(lib64.join("README"), b"not a library").unwrap();
        let (program, libraries) = wlan_files(dir.path()).unwrap();
        assert_eq!(program, dir.path().join("wpa_supplicant"));
        let names: Vec<String> = libraries.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["a.so", "b.so"], "only the libraries, in order");
        std::fs::remove_file(dir.path().join("wpa_supplicant")).unwrap();
        assert!(wlan_files(dir.path()).is_err(), "a bundle without the program is refused");
        std::fs::write(dir.path().join("wpa_supplicant"), b"program").unwrap();
        std::fs::remove_dir_all(&lib64).unwrap();
        assert!(wlan_files(dir.path()).is_err(), "a bundle without libraries is refused");
    }

    #[test]
    fn a_wlan_bundle_carries_its_modules_and_firmware() {
        let dir = tempfile::tempdir().unwrap();
        let modules = dir.path().join("modules");
        let firmware = dir.path().join("firmware/kiwi");
        std::fs::create_dir_all(&modules).unwrap();
        std::fs::create_dir_all(&firmware).unwrap();
        std::fs::write(modules.join("modules.dep"), b"b.ko: a.ko\n").unwrap();
        std::fs::write(modules.join("b.ko"), b"b").unwrap();
        std::fs::write(modules.join("a.ko"), b"a").unwrap();
        std::fs::write(modules.join("README"), b"not a module").unwrap();
        std::fs::write(firmware.join("amss20.bin"), b"amss").unwrap();
        std::fs::write(dir.path().join("firmware/iris7p.fw"), b"panel").unwrap();
        let empty = tempfile::tempdir().unwrap();
        assert!(wlan_modules(empty.path()).unwrap().is_none(), "a bundle may carry no modules");
        let (dep, found) = wlan_modules(dir.path()).unwrap().unwrap();
        assert_eq!(dep, modules.join("modules.dep"));
        let names: Vec<String> = found.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["a.ko", "b.ko"], "only the modules, in order");
        let carried = wlan_firmware(dir.path()).unwrap().unwrap();
        let names: Vec<String> = carried.iter().map(|(name, _)| name.clone()).collect();
        assert_eq!(names, ["iris7p.fw", "kiwi/amss20.bin"], "every firmware file, by the name the loader asks for");
        assert_eq!(carried[1].1, firmware.join("amss20.bin"));
        std::fs::remove_file(modules.join("modules.dep")).unwrap();
        assert!(wlan_modules(dir.path()).is_err(), "a modules folder without modules.dep is refused");
        std::fs::write(modules.join("modules.dep"), b"b.ko: a.ko\n").unwrap();
        std::fs::remove_file(firmware.join("amss20.bin")).unwrap();
        std::fs::remove_file(dir.path().join("firmware/iris7p.fw")).unwrap();
        assert!(wlan_firmware(dir.path()).is_err(), "a firmware folder with no file is refused");
    }

    #[test]
    fn the_phones_firmware_folders_are_replaced_by_the_ramdisks() {
        let rc = "\
import /vendor/etc/ueventd.rc
import /odm/etc/ueventd.rc
import /odm/etc/ueventd.reserve.rc
import /odm/etc/ueventd.wifi.rc
# firmware_directories /etc/firmware/ /odm/firmware/
firmware_directories /etc/firmware/ /odm/firmware/ /mnt/vendor/persist/copy/ /odm/etc/wifi/

/dev/null                 0666   root       root
";
        let out = own_firmware_directories(rc).unwrap();
        assert!(out.contains(&format!("\n{FIRMWARE_DIRECTORIES}\n")), "the recovery's own folders are named: {out}");
        assert!(out.contains("# firmware_directories /etc/firmware/ /odm/firmware/ /mnt/vendor/persist/copy/ /odm/etc/wifi/"), "the phone's line is left as a comment: {out}");
        assert!(out.starts_with("import /vendor/etc/ueventd.rc\n") && out.contains("\nimport /odm/etc/ueventd.rc\n"), "the node rules of both partitions are still imported: {out}");
        assert!(out.contains("\n# import /odm/etc/ueventd.reserve.rc\n") && out.contains("\n# import /odm/etc/ueventd.wifi.rc\n"), "the odm's extra firmware rules are not: {out}");
        assert!(out.contains("\n/dev/null                 0666   root       root\n"), "every other line stays: {out}");
        assert!(out.contains("# firmware_directories /etc/firmware/ /odm/firmware/\n"), "the commented-out line of the phone stays a comment: {out}");
        assert!(own_firmware_directories("import /vendor/etc/ueventd.rc\n").is_err(), "a recovery whose ueventd names no folders is refused");
    }

    #[test]
    fn a_phones_own_recovery_is_left_out_of_init() {
        let rc = "\
on boot
    class_start default
    start phoenix_recovery

service recovery /system/bin/recovery
    socket recovery stream 422 system system
    user root

service phoenix_recovery /system/bin/phoenix_recovery
    critical
    user root

service adbd /system/bin/adbd --device_banner=recovery
    user root
";
        let (left_out, found) = without_service(rc, "phoenix_recovery");
        assert!(found, "the service is declared");
        assert!(left_out.contains("# service phoenix_recovery /system/bin/phoenix_recovery"), "{left_out}");
        assert!(left_out.contains("#     critical"), "the options under it are left out with it");
        assert!(left_out.contains("#     start phoenix_recovery"), "so is the command that starts it");
        assert!(left_out.contains("\nservice recovery /system/bin/recovery\n"), "the recovery service itself stays");
        assert!(left_out.contains("\nservice adbd /system/bin/adbd"), "the block ends where the next service begins");
        assert!(!left_out.contains("\nservice phoenix_recovery"), "nothing of it is left to start");
        assert!(!without_service(rc, "no_such_service").1, "a name init does not start is said so");
        assert!(without_service(rc, "recovery").1, "a service the configuration does name is found");
    }

    #[test]
    fn the_lines_that_set_a_name_are_the_only_ones_left_out() {
        let props = b"ro.build.id=TQ\nro.build.version.release=13\nro.build.version.release_or_codename=13\nro.product.name=ishtar\n\
ro.vendor.build.security_patch=2026-10-01\nro.vendor.build.security_patch_level=1\n";
        let out = without(props, &BUILD_VERSION);
        let text = String::from_utf8(out).expect("property files are text");
        assert!(!text.contains("ro.build.version.release=13"));
        assert!(!text.contains("ro.vendor.build.security_patch=2026-10-01"), "the vendor partition's patch level is left out too");
        assert!(text.contains("ro.build.version.release_or_codename=13"), "a longer name is left alone");
        assert!(text.contains("ro.vendor.build.security_patch_level=1"), "a longer name is left alone");
        assert!(text.contains("ro.build.id=TQ") && text.contains("ro.product.name=ishtar"));
    }

    #[test]
    fn the_profiles_name_all_the_recovery_asks_for() {
        let profiles: serde_json::Value = serde_json::from_slice(TASK_PROFILES).expect("the profiles are JSON");
        let names = |key: &str| -> Vec<String> {
            profiles[key].as_array().expect("a list").iter().map(|p| p["Name"].as_str().expect("a name").to_string()).collect()
        };
        let (plain, aggregate) = (names("Profiles"), names("AggregateProfiles"));
        // What libprocessgroup asks for when a program sets its scheduling
        // policy, and what the recovery's own init scripts give logd.
        let asked = [
            "SCHED_SP_DEFAULT",
            "SCHED_SP_BACKGROUND",
            "SCHED_SP_FOREGROUND",
            "SCHED_SP_TOP_APP",
            "SCHED_SP_SYSTEM",
            "SCHED_SP_RT_APP",
            "CPUSET_SP_DEFAULT",
            "CPUSET_SP_BACKGROUND",
            "CPUSET_SP_FOREGROUND",
            "CPUSET_SP_TOP_APP",
            "CPUSET_SP_SYSTEM",
            "CPUSET_SP_RESTRICTED",
            "BlkIOBackground",
            "BlkIOForeground",
            "ServiceCapacityLow",
        ];
        for name in asked {
            assert!(plain.iter().chain(&aggregate).any(|n| n == name), "{name} is missing");
        }
        for a in profiles["AggregateProfiles"].as_array().expect("a list") {
            for part in a["Profiles"].as_array().expect("a list") {
                let part = part.as_str().expect("a name");
                assert!(plain.iter().any(|n| n == part), "{} is made of {part}, which is not a profile", a["Name"]);
            }
        }
    }

    #[test]
    fn the_partition_is_as_large_as_a_stock_image_ending_in_its_footer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.img");
        let mut whole = vec![0u8; 8192];
        whole[8192 - 64..8192 - 60].copy_from_slice(b"AVBf");
        std::fs::write(&path, &whole).unwrap();
        assert_eq!(partition_size(&path).unwrap(), 8192);
        std::fs::write(&path, &whole[..8000]).unwrap();
        assert!(partition_size(&path).is_err(), "an image cut short of its partition's end");
        std::fs::write(&path, b"AVBf").unwrap();
        assert!(partition_size(&path).is_err(), "too short to end in a footer");
    }

    #[test]
    fn a_file_without_a_last_newline_keeps_its_last_line() {
        let out = without(b"a=1\nro.build.version.release=13", &BUILD_VERSION);
        assert_eq!(out, b"a=1\n");
        let kept = without(b"a=1\nb=2", &BUILD_VERSION);
        assert_eq!(kept, b"a=1\nb=2");
    }
}
