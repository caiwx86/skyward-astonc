//! Patch a phone's `init_boot` with KernelSU's loadable kernel module and
//! put the manager on the phone, all from files the recovery carries.
//!
//! The work is split so the part that changes bytes — the boot image patch
//! in [`skyward_bootimg::kernelsu`] — is tested on its own, and this crate
//! only reads the partition, writes it back, and lays the manager's files
//! out under `/data/adb`. Every path is an argument, so the whole thing is
//! tested against a temporary directory rather than a phone.

use anyhow::{Context, Result, ensure};
use skyward_bootimg::kernelsu;
use std::fs::{self, OpenOptions};
use std::io::Write;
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

/// What is read from the recovery's ramdisk to patch one phone.
pub struct Assets<'a> {
    /// `ksuinit`, the first program put in the ramdisk.
    pub init: &'a [u8],
    /// `kernelsu.ko`, matching the system's KMI.
    pub module: &'a [u8],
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
    /// Whether the image already carried the module before this patch.
    pub was_patched: bool,
}

/// Patch the `init_boot` partition named by `partition` and put the manager
/// under `adb`. `partition` is the full path to the block device, such as
/// `/dev/block/by-name/init_boot_b`; `adb` is `/data/adb` of the phone's data
/// partition, which must already be open and decrypted.
///
/// The image is read whole, patched in memory and written back in one go,
/// zero-filled to the partition's length as a boot image is. The KernelSU
/// daemon is written to `adb/ksud` so the module can bring it up at boot,
/// the manager to `adb/manager.apk`, and a script under `adb/service.d` so
/// the daemon installs the manager once Android's services have started.
pub fn apply(partition: &Path, adb: &Path, assets: &Assets<'_>) -> Result<Applied> {
    let original = fs::read(partition).with_context(|| format!("read {}", partition.display()))?;
    let was_patched = kernelsu::is_patched(&original);
    let patch = kernelsu::Patch {
        init: assets.init,
        module: assets.module,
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

    Ok(Applied { partition: partition.to_path_buf(), manager, was_patched })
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
        BootImage { header, kernel: Vec::new(), ramdisk: rd }.to_bytes().unwrap()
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

        let assets = Assets { init: b"ksuinit", module: b"module", daemon: b"DAEMON", manager: b"APK" };
        let applied = apply(&part, &adb, &assets).unwrap();
        assert!(!applied.was_patched);
        assert_eq!(applied.partition, part);
        assert_eq!(applied.manager, adb.join(MANAGER_APK));

        let written = fs::read(&part).unwrap();
        assert!(kernelsu::is_patched(&written), "the partition now carries KernelSU");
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
        let assets = Assets { init: b"ksuinit", module: b"module", daemon: b"DAEMON", manager: b"APK" };
        apply(&part, &adb, &assets).unwrap();
        let second = apply(&part, &adb, &assets).unwrap();
        assert!(second.was_patched, "the second patch sees the first");
        let boot = BootImage::parse(&fs::read(&part).unwrap()).unwrap();
        let rd = Ramdisk::decode(&boot.ramdisk).unwrap();
        assert_eq!(rd.entries.iter().filter(|e| e.name == "init.real").count(), 1);
    }
}
