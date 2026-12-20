//! Patch a phone's `init_boot` with KernelSU's loadable kernel module and
//! put the manager on the phone, all from files the recovery carries.
//!
//! The work is split so the part that changes bytes — the boot image patch
//! in [`skyward_bootimg::kernelsu`] — is tested on its own, and this crate
//! only reads the partition, writes it back, and lays the manager's files
//! out under `/data/adb`. Every path is an argument, so the whole thing is
//! tested against a temporary directory rather than a phone.

use anyhow::{Context, Result, bail, ensure};
use flate2::read::GzDecoder;
use skyward_bootimg::{BootImage, kernelsu};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

/// The name of the `init_boot` partition, before a slot's suffix.
pub const INIT_BOOT: &str = "init_boot";
/// The daemon the KernelSU module brings up at boot, which runs the scripts
/// that install the manager.
pub const DAEMON: &str = "ksud";
/// Where the manager APK is put for the phone to install at first boot.
pub const MANAGER_APK: &str = "manager.apk";
/// The script KernelSU's daemon runs once Android's services have started,
/// which installs the manager the recovery put on the phone. `service.d`
/// runs after the package manager is up, so `cmd package` works here.
const BOOT_SCRIPT: &str = "service.d/skyward-install-manager.sh";

/// One kernel's loadable module, named by the KMI it was built for. The
/// recovery carries a whole set of them so a phone that has taken an
/// update to another kernel generation can still be patched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module<'a> {
    /// The KMI, such as `android13-5.15`.
    pub kmi: &'a str,
    /// `kernelsu.ko` built for that KMI.
    pub bytes: &'a [u8],
}

/// What is read from the recovery's ramdisk to patch one phone.
pub struct Assets<'a> {
    /// `ksuinit`, the first program put in the ramdisk.
    pub init: &'a [u8],
    /// The modules for every KMI the recovery carries.
    pub modules: &'a [Module<'a>],
    /// `ksud`, the daemon the module brings up at boot.
    pub daemon: &'a [u8],
    /// The manager's APK.
    pub manager: &'a [u8],
}

/// What the patch wrote, for the caller to show and log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// The partition whose image was patched.
    pub partition: PathBuf,
    /// The manager's APK path under `/data/adb`.
    pub manager: PathBuf,
    /// The KMI whose module was put in the image.
    pub kmi: String,
    /// Whether the image already carried the module before this patch.
    pub was_patched: bool,
}

/// What a slot's `init_boot` already carries, for the page that compares
/// the installed KernelSU with the one this recovery would write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// The KernelSU version named by the module in the ramdisk, such as
    /// `v4.1.0-07ca95c7@BakaSU`; `None` where the slot is not patched or
    /// the module names no version.
    pub version: Option<String>,
    /// The KMI of the system that slot starts, where its `boot` can be
    /// read.
    pub kmi: Option<String>,
}

/// Patch the `init_boot` partition named by `partition` with the module
/// for `kmi` and put the manager under `adb`. `partition` is the full path
/// to the block device, such as `/dev/block/by-name/init_boot_b`; `adb` is
/// `/data/adb` of the phone's data partition, which must already be open
/// and decrypted.
///
/// The image is read whole, patched in memory and written back in one go,
/// zero-filled to the partition's length as a boot image is. The KernelSU
/// daemon is written to `adb/ksud` so the module can bring it up at boot,
/// the manager to `adb/manager.apk`, and a script under `adb/service.d` so
/// the daemon installs the manager once Android's services have started.
pub fn apply(partition: &Path, adb: &Path, assets: &Assets<'_>, kmi: &str) -> Result<Applied> {
    let module = module_for(kmi, assets.modules)?;
    let original = fs::read(partition).with_context(|| format!("read {}", partition.display()))?;
    let was_patched = kernelsu::is_patched(&original);
    let patch = kernelsu::Patch {
        init: assets.init,
        module: module.bytes,
        config: &[],
        block_modules: "",
    };
    let patched = kernelsu::patch(&original, &patch).context("patch the init_boot image")?;
    ensure!(patched.len() <= original.len(), "the patched image is larger than the partition");

    // Write in place, zeroing the rest of the partition as a boot partition
    // holds its image, and sync before the bootloader can read it.
    let mut file = OpenOptions::new()
        .write(true)
        .truncate(false)
        .open(partition)
        .with_context(|| format!("open {} for writing", partition.display()))?;
    file.write_all(&patched).with_context(|| format!("write {}", partition.display()))?;
    let unused = original.len() - patched.len();
    if unused > 0 {
        let zeros = vec![0u8; 1 << 20];
        let mut left = unused;
        while left > 0 {
            let n = left.min(zeros.len());
            file.write_all(&zeros[..n]).with_context(|| format!("pad {}", partition.display()))?;
            left -= n;
        }
    }
    file.sync_all().with_context(|| format!("sync {}", partition.display()))?;
    drop(file);

    let manager = install_manager(adb, assets.daemon, assets.manager)?;

    Ok(Applied { partition: partition.to_path_buf(), manager, kmi: kmi.to_string(), was_patched })
}

/// The KMI the kernel in a `boot` partition's image was built for, where
/// its banner is in the image. An uncompressed GKI kernel keeps the
/// `Linux version ...` line verbatim; a gzip-compressed one is opened far
/// enough to read it. A kernel compressed another way names no KMI here,
/// and the caller falls back to the running kernel's version.
pub fn kmi_from_boot(image: &[u8]) -> Option<String> {
    let boot = BootImage::parse(image).ok()?;
    banner_kmi(&boot.kernel)
}

/// The KernelSU version a module names in its `version_full` string, such
/// as `v4.1.0-07ca95c7@BakaSU` or `v4.2.0-rc3-07ca95c7@BakaSU`. The
/// module is a short text among much binary; look around the `@BakaSU`
/// suffix KernelSU writes rather than trying to parse the ELF.
pub fn version(bytes: &[u8]) -> Option<String> {
    const FAMILY: &[u8] = b"@BakaSU";
    let at = bytes.windows(FAMILY.len()).position(|w| w == FAMILY)?;
    let from = at.saturating_sub(48);
    let text = String::from_utf8_lossy(&bytes[from..at + FAMILY.len()]);
    let begin = text
        .char_indices()
        .filter(|(i, c)| *c == 'v' && text[*i + 1..].chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(|(i, _)| i)
        .next_back()?;
    let found = &text[begin..];
    let ok = found.len() <= 48
        && found.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '@'));
    ok.then(|| found.to_string())
}

/// What KernelSU a slot's `init_boot` has, and which system that slot
/// starts. A slot that is not patched answers with no version; a block
/// device that cannot be read is an error for the caller to say so.
pub fn installed(by_name: &Path, slot: char) -> Result<Installed> {
    let suffix = match slot {
        'A' => "_a",
        'B' => "_b",
        other => bail!("no such slot: {other}"),
    };
    let init = by_name.join(format!("{INIT_BOOT}{suffix}"));
    let image = fs::read(&init).with_context(|| format!("read {}", init.display()))?;
    let module_version = kernelsu::module_bytes(&image).and_then(|m| version(&m));
    let boot = by_name.join(format!("boot{suffix}"));
    let kmi = fs::read(&boot).ok().and_then(|image| kmi_from_boot(&image));
    Ok(Installed { version: module_version, kmi })
}

/// The KMI a `Linux version ...` line names, such as `/proc/version`
/// gives. The recovery's own kernel is the stock build's, so this is the
/// version of the system the recovery was made on.
pub fn kmi_from_version(version: &[u8]) -> Option<String> {
    banner_kmi(version)
}

fn banner_kmi(bytes: &[u8]) -> Option<String> {
    if let Some(kmi) = banner_in(bytes) {
        return Some(kmi);
    }
    // A GKI kernel is often gzip-compressed. Read only the first part of
    // it, where the version string sits: a whole kernel never has to be
    // held in the recovery's memory to name its KMI.
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut out = vec![0u8; 1 << 20];
        let n = GzDecoder::new(bytes).read(&mut out).ok()?;
        return banner_in(&out[..n]);
    }
    None
}

fn banner_in(bytes: &[u8]) -> Option<String> {
    let needle = b"Linux version ";
    let at = bytes.windows(needle.len()).position(|w| w == needle)?;
    kernelsu::kmi_from_banner(&bytes[at..])
}

/// The module built for `kmi`, or a refusal that names every KMI the
/// recovery carries so the screen can ask for one by hand.
pub fn module_for<'a>(kmi: &str, modules: &'a [Module<'a>]) -> Result<&'a Module<'a>> {
    modules.iter().find(|m| m.kmi == kmi).with_context(|| {
        let carried = modules.iter().map(|m| m.kmi).collect::<Vec<_>>().join(", ");
        format!("no KernelSU module for KMI {kmi}; this recovery carries: {carried}")
    })
}

/// Put the KernelSU daemon and the manager APK under `adb`, and leave a
/// script for the daemon to install the manager once Android has booted. The
/// daemon is what the patched kernel brings up at boot; without it no script
/// under `adb` would run. The script removes itself after a successful
/// install, so the APK is installed once and not every boot.
fn install_manager(adb: &Path, daemon: &[u8], apk: &[u8]) -> Result<PathBuf> {
    fs::create_dir_all(adb).with_context(|| format!("create {}", adb.display()))?;
    let daemon_path = adb.join(DAEMON);
    fs::write(&daemon_path, daemon).with_context(|| format!("write {}", daemon_path.display()))?;
    fs::set_permissions(&daemon_path, fs::Permissions::from_mode(0o755))
        .with_context(|| format!("make {} runnable", daemon_path.display()))?;

    let manager = adb.join(MANAGER_APK);
    fs::write(&manager, apk).with_context(|| format!("write {}", manager.display()))?;

    let script = adb.join(BOOT_SCRIPT);
    if let Some(parent) = script.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let body = format!(
        "#!/system/bin/sh\n\
         # Put here by Skyward Recovery after patching init_boot with KernelSU.\n\
         apk={adb}/{MANAGER_APK}\n\
         [ -f \"$apk\" ] || exit 0\n\
         # The package manager may not be up yet when service.d runs.\n\
         for i in 1 2 3 4 5 6 7 8 9 10; do\n\
         \t/system/bin/cmd package list packages org.bakasu.bakasu >/dev/null 2>&1 && break\n\
         \tsleep 3\n\
         done\n\
         if /system/bin/cmd package list packages org.bakasu.bakasu 2>/dev/null | grep -q org.bakasu.bakasu; then\n\
         \trm -f \"$apk\"\n\
         \trm -f \"$0\"\n\
         \texit 0\n\
         fi\n\
         /system/bin/cmd package install -r \"$apk\" >/dev/null 2>&1\n\
         rc=$?\n\
         if [ \"$rc\" -eq 0 ]; then\n\
         \trm -f \"$apk\"\n\
         \trm -f \"$0\"\n\
         fi\n\
         exit 0\n",
        adb = adb.display()
    );
    fs::write(&script, body).with_context(|| format!("write {}", script.display()))?;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755))
        .with_context(|| format!("make {} runnable", script.display()))?;
    Ok(manager)
}

#[cfg(test)]
mod tests {
    use super::*;
    use skyward_bootimg::{BootImage, Ramdisk, lz4_legacy};
    use abootimg_oxide::{HeaderV3, OsVersionPatch};

    fn image() -> Vec<u8> {
        boot_image(&[])
    }

    fn boot_image(kernel: &[u8]) -> Vec<u8> {
        let mut rd = Ramdisk { entries: Vec::new() };
        rd.add("init", 0o750, b"system init".to_vec()).unwrap();
        let header = HeaderV3 {
            kernel_size: 0,
            ramdisk_size: 0,
            osversionpatch: OsVersionPatch(0),
            cmdline: Box::new([0; 1536]),
            v4_signature_size: Some(0),
        };
        let rd = lz4_legacy(&rd.archive().unwrap());
        let mut header = header;
        header.ramdisk_size = rd.len() as u32;
        BootImage { header, kernel: kernel.to_vec(), ramdisk: rd }.to_bytes().unwrap()
    }

    fn image_with_ramdisk(rd: &Ramdisk) -> Vec<u8> {
        let packed = lz4_legacy(&rd.archive().unwrap());
        let header = HeaderV3 {
            kernel_size: 0,
            ramdisk_size: packed.len() as u32,
            osversionpatch: OsVersionPatch(0),
            cmdline: Box::new([0; 1536]),
            v4_signature_size: Some(0),
        };
        BootImage { header, kernel: Vec::new(), ramdisk: packed }.to_bytes().unwrap()
    }

    fn modules() -> Vec<Module<'static>> {
        vec![Module { kmi: "android13-5.15", bytes: b"module-5.15" }, Module { kmi: "android14-6.1", bytes: b"module-6.1" }]
    }

    #[test]
    fn apply_patches_the_partition_and_layouts_the_manager() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("init_boot_b");
        let adb = dir.path().join("adb");
        let original = image();
        let partition_len = original.len() + 4096;
        let mut stored = original.clone();
        stored.resize(partition_len, 0);
        fs::write(&part, &stored).unwrap();

        let modules = modules();
        let assets = Assets { init: b"ksuinit", modules: &modules, daemon: b"DAEMON", manager: b"APK" };
        let applied = apply(&part, &adb, &assets, "android14-6.1").unwrap();
        assert!(!applied.was_patched);
        assert_eq!(applied.partition, part);
        assert_eq!(applied.manager, adb.join(MANAGER_APK));
        assert_eq!(applied.kmi, "android14-6.1");

        let written = fs::read(&part).unwrap();
        assert!(kernelsu::is_patched(&written), "the partition now carries KernelSU");
        let boot = BootImage::parse(&written).unwrap();
        let rd = Ramdisk::decode(&boot.ramdisk).unwrap();
        assert_eq!(rd.find("kernelsu.ko").unwrap().data, b"module-6.1", "the module for the asked KMI went in");
        assert_eq!(written.len(), partition_len, "the partition keeps its length");
        assert!(written[original.len()..].iter().all(|b| *b == 0), "the tail stays zeroed");

        assert_eq!(fs::read(adb.join(DAEMON)).unwrap(), b"DAEMON");
        assert_ne!(fs::metadata(adb.join(DAEMON)).unwrap().permissions().mode() & 0o111, 0, "the daemon is runnable");
        assert_eq!(fs::read(adb.join(MANAGER_APK)).unwrap(), b"APK");
        let script = adb.join(BOOT_SCRIPT);
        let body = fs::read_to_string(&script).unwrap();
        assert!(body.contains("package install"));
        assert!(body.contains(MANAGER_APK));
        assert_ne!(fs::metadata(&script).unwrap().permissions().mode() & 0o111, 0, "the script is runnable");
    }

    #[test]
    fn applying_again_keeps_one_patch() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("init_boot_b");
        let adb = dir.path().join("adb");
        let mut stored = image();
        stored.resize(stored.len() + 4096, 0);
        fs::write(&part, &stored).unwrap();
        let modules = modules();
        let assets = Assets { init: b"ksuinit", modules: &modules, daemon: b"DAEMON", manager: b"APK" };
        apply(&part, &adb, &assets, "android13-5.15").unwrap();
        let second = apply(&part, &adb, &assets, "android13-5.15").unwrap();
        assert!(second.was_patched, "the second patch sees the first");
        let boot = BootImage::parse(&fs::read(&part).unwrap()).unwrap();
        let rd = Ramdisk::decode(&boot.ramdisk).unwrap();
        assert_eq!(rd.entries.iter().filter(|e| e.name == "init.real").count(), 1);
    }

    #[test]
    fn a_kernel_version_picks_the_module_for_its_kmi() {
        let banner = b"Linux version 5.15.197-android13-8-o-01222-g5db9a745ae6b (a@b)";
        assert_eq!(kmi_from_version(banner).as_deref(), Some("android13-5.15"));
        assert_eq!(kmi_from_boot(&boot_image(banner)).as_deref(), Some("android13-5.15"));
        assert_eq!(kmi_from_boot(&image()), None, "an init_boot holds no kernel");
        let modules = modules();
        assert_eq!(module_for("android13-5.15", &modules).unwrap().bytes, b"module-5.15");
        let why = module_for("android15-6.6", &modules).unwrap_err().to_string();
        assert!(why.contains("android15-6.6") && why.contains("android14-6.1"), "the refusal names what is carried");
    }

    #[test]
    fn a_compressed_kernel_still_names_its_kmi() {
        use flate2::{Compression, write::GzEncoder};
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(b"Linux version 6.6.30-android15-4-gabcdef (a@b)\n").unwrap();
        let kernel = encoder.finish().unwrap();
        assert_eq!(kmi_from_boot(&boot_image(&kernel)).as_deref(), Some("android15-6.6"));
    }

    #[test]
    fn an_unknown_kmi_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("init_boot_b");
        let adb = dir.path().join("adb");
        let mut stored = image();
        stored.resize(stored.len() + 4096, 0);
        fs::write(&part, &stored).unwrap();
        let modules = modules();
        let assets = Assets { init: b"ksuinit", modules: &modules, daemon: b"DAEMON", manager: b"APK" };
        assert!(apply(&part, &adb, &assets, "android15-6.6").is_err());
        assert_eq!(fs::read(&part).unwrap(), stored, "the partition is untouched");
    }

    #[test]
    fn a_module_names_its_kernelsu_version() {
        let bytes = b"\x00\x01noise version_full=v4.1.0-07ca95c7@BakaSU\0tail";
        assert_eq!(version(bytes).as_deref(), Some("v4.1.0-07ca95c7@BakaSU"));
        let rc = b"version_full v4.2.0-rc3-07ca95c7@BakaSU\0";
        assert_eq!(version(rc).as_deref(), Some("v4.2.0-rc3-07ca95c7@BakaSU"));
        assert_eq!(version(b"some other module"), None);
    }

    #[test]
    fn an_installed_slot_is_read_from_its_own_partitions() {
        let dir = tempfile::tempdir().unwrap();
        let by_name = dir.path();
        let module = b"version_full=v4.1.0-07ca95c7@BakaSU\0";
        let mut rd = Ramdisk { entries: Vec::new() };
        rd.add("init", 0o755, b"ksuinit".to_vec()).unwrap();
        rd.add("kernelsu.ko", 0o644, module.to_vec()).unwrap();
        let mut init_boot = image_with_ramdisk(&rd);
        init_boot.resize(init_boot.len() + 4096, 0);
        fs::write(by_name.join("init_boot_a"), &init_boot).unwrap();
        fs::write(by_name.join("init_boot_b"), image()).unwrap();
        fs::write(by_name.join("boot_a"), boot_image(b"Linux version 5.15.197-android13-8-o-1 (a@b)")).unwrap();
        fs::write(by_name.join("boot_b"), boot_image(b"Linux version 6.6.30-android15-4-gabcdef (a@b)")).unwrap();
        assert_eq!(
            installed(by_name, 'A').unwrap(),
            Installed { version: Some("v4.1.0-07ca95c7@BakaSU".into()), kmi: Some("android13-5.15".into()) }
        );
        assert_eq!(installed(by_name, 'B').unwrap(), Installed { version: None, kmi: Some("android15-6.6".into()) });
    }
}
