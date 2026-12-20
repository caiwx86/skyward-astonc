//! KernelSU's loadable-kernel-module (LKM) patch of an `init_boot` image.
//!
//! The kernel the phone boots is left alone. Instead the ramdisk is given a
//! small first program, `ksuinit`, and the matching `kernelsu.ko`. On boot
//! `ksuinit` loads the module into the running GKI kernel and then hands
//! control back to the system's real `init`, which it moves to `init.real`.
//! Because nothing is compiled into the kernel, the same patch works on any
//! system whose kernel shares the module's KMI — unlike a bundled AnyKernel3
//! zip, which is tied to one kernel build.
//!
//! The layout follows the KernelSU family's `ksud boot-patch`: `init` is
//! moved aside, `init` and `kernelsu.ko` are added at the root of the
//! ramdisk, and `ksu_config` carries the module's options.

use anyhow::{Context, Result, ensure};

use crate::{BootImage, Ramdisk, lz4_legacy};

/// The name KernelSU's init gives the system's own first program.
const REAL_INIT: &str = "init.real";
/// The LKM KernelSU's init loads.
const MODULE: &str = "kernelsu.ko";
/// The options the module reads at boot.
const CONFIG: &str = "ksu_config";

/// What is put into the ramdisk to patch it, as bytes read from the
/// recovery's ramdisk where the packer put them.
pub struct Patch<'a> {
    /// The `ksuinit` program that becomes the ramdisk's first program.
    pub init: &'a [u8],
    /// The `kernelsu.ko` matching the system's KMI.
    pub module: &'a [u8],
    /// Extra options for the module, one space-separated word each, such as
    /// `bundled=1`. `block_modules` is added here too. Usually empty.
    pub config: &'a [&'a str],
    /// Modules the module is told not to load; KernelSU's default list when
    /// none is given. Kept as one comma-separated list.
    pub block_modules: &'a str,
}

/// KernelSU's default list of modules not to load at boot.
pub const DEFAULT_BLOCK_MODULES: &str =
    "vr,vklp,vklp_smaps_rollup,oplus_secure_guard,oplus_secure_guard_new,mkp";

/// Whether `image` already carries KernelSU's LKM in its ramdisk.
pub fn is_patched(image: &[u8]) -> bool {
    let Ok(boot) = BootImage::parse(image) else { return false };
    let Ok(rd) = Ramdisk::decode(&boot.ramdisk) else { return false };
    rd.find(MODULE).is_some()
}

/// The KernelSU module an `init_boot` image already carries, if any. A
/// patch writes the module into the ramdisk, so its bytes tell both that
/// the slot is patched and which KernelSU build went in. Unreadable images
/// answer `None`, as they do for [`is_patched`].
pub fn module_bytes(image: &[u8]) -> Option<Vec<u8>> {
    let boot = BootImage::parse(image).ok()?;
    let rd = Ramdisk::decode(&boot.ramdisk).ok()?;
    rd.find(MODULE).map(|entry| entry.data.clone())
}

/// Patch `image`, an `init_boot` image, with KernelSU's LKM and return the
/// new image. The patch is idempotent: an image already carrying the module
/// is returned with its options refreshed and nothing else changed.
///
/// `image` is a partition's bytes, the image followed by the zero filling
/// the rest of the partition. [`BootImage::parse`] reads just the image, and
/// [`BootImage::to_bytes`] writes it back without that filling, which is
/// what the installer writes before padding the partition again.
pub fn patch(image: &[u8], p: &Patch<'_>) -> Result<Vec<u8>> {
    let mut boot = BootImage::parse(image).context("read the init_boot image")?;
    ensure!(boot.kernel.is_empty(), "the init_boot image holds a kernel");
    let mut rd = Ramdisk::decode(&boot.ramdisk).context("read the init_boot ramdisk")?;

    // Magisk's ramdisk owns init and cannot be patched this way.
    ensure!(rd.find(".magisk").is_none(), "the image is patched by Magisk");

    let already = rd.find(MODULE).is_some();
    if !already {
        // The system's init moves aside. Where there is none, ksuinit will
        // fall back to /system/bin/init itself.
        rd.rename("init", REAL_INIT)?;
        rd.add("init", 0o755, p.init.to_vec()).context("add ksuinit")?;
        rd.add(MODULE, 0o644, p.module.to_vec()).context("add the KernelSU module")?;
    } else {
        // Keep the module and init that are there; only refresh the options.
        rd.replace("init", p.init.to_vec()).context("refresh ksuinit")?;
        rd.replace(MODULE, p.module.to_vec()).context("refresh the KernelSU module")?;
    }

    let mut config: Vec<&str> = p.config.to_vec();
    // These two are owned by this patch: drop any earlier values before
    // writing the current ones, so a repeated patch cannot stack them.
    config.retain(|v| !v.starts_with("bundled=") && !v.starts_with("block_modules="));
    config.push("bundled=1");
    let modules = if p.block_modules.is_empty() { DEFAULT_BLOCK_MODULES } else { p.block_modules };
    let block = format!("block_modules={modules}");
    config.push(&block);

    let data = config.join(" ").into_bytes();
    if rd.find(CONFIG).is_some() {
        rd.replace(CONFIG, data)?;
    } else {
        rd.add(CONFIG, 0o644, data)?;
    }

    boot.ramdisk = lz4_legacy(&rd.archive().context("pack the ramdisk")?);
    boot.to_bytes().context("write the init_boot image")
}

/// The KMI a kernel banner names, such as `android13-5.15` for the Ace 3's
/// `5.15.197-android13-8-...` kernel. The module bundled with a build is
/// named after this. Where no KMI can be read, none is guessed.
pub fn kmi_from_banner(banner: &[u8]) -> Option<String> {
    let text = banner
        .iter()
        .take(512)
        .take_while(|b| **b != 0)
        .copied()
        .map(char::from)
        .collect::<String>();
    // A version such as "Linux version 5.15.197-android13-8-o-...".
    let version = text.split_whitespace().find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
    let (kernel, rest) = version.split_once('-')?;
    let kernel = kernel.split('.').take(2).collect::<Vec<_>>().join(".");
    let android = rest.find("android").map(|at| &rest[at..])?;
    let android = android.trim_start_matches("android").chars().take_while(|c| c.is_ascii_digit()).collect::<String>();
    if android.is_empty() {
        return None;
    }
    Some(format!("android{android}-{kernel}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BootImage;
    use abootimg_oxide::{HeaderV3, OsVersionPatch};

    fn image(rd: &[u8]) -> Vec<u8> {
        let header = HeaderV3 {
            kernel_size: 0,
            ramdisk_size: rd.len() as u32,
            osversionpatch: OsVersionPatch(0),
            cmdline: Box::new([0; 1536]),
            v4_signature_size: Some(0),
        };
        BootImage { header, kernel: Vec::new(), ramdisk: rd.to_vec() }.to_bytes().unwrap()
    }

    fn stock() -> Vec<u8> {
        let mut rd = Ramdisk { entries: Vec::new() };
        rd.add("init", 0o750, b"the system's init".to_vec()).unwrap();
        rd.add("system/bin/sh", 0o755, b"shell".to_vec()).unwrap();
        image(&lz4_legacy(&rd.archive().unwrap()))
    }

    fn resources() -> Patch<'static> {
        Patch { init: b"ksuinit", module: b"kernelsu.ko", config: &[], block_modules: "" }
    }

    #[test]
    fn a_patch_moves_init_aside_and_adds_the_module() {
        let patched = patch(&stock(), &resources()).unwrap();
        assert!(is_patched(&patched));
        let boot = BootImage::parse(&patched).unwrap();
        let rd = Ramdisk::decode(&boot.ramdisk).unwrap();
        assert_eq!(rd.find("init").unwrap().data, b"ksuinit");
        assert_eq!(rd.find(REAL_INIT).unwrap().data, b"the system's init");
        assert_eq!(rd.find(MODULE).unwrap().data, b"kernelsu.ko");
        assert!(rd.find("system/bin/sh").is_some(), "the rest of the ramdisk stays");
        let config = String::from_utf8(rd.find(CONFIG).unwrap().data.clone()).unwrap();
        assert!(config.contains("bundled=1"));
        assert!(config.contains("block_modules="));
        assert!(config.contains("oplus_secure_guard"));
    }

    #[test]
    fn the_module_can_be_read_back_from_a_patched_image() {
        let patched = patch(&stock(), &resources()).unwrap();
        assert_eq!(module_bytes(&patched).as_deref(), Some(b"kernelsu.ko".as_slice()));
        assert_eq!(module_bytes(&stock()), None);
    }

    #[test]
    fn a_patch_can_be_applied_twice_without_doubling_init_real() {
        let once = patch(&stock(), &resources()).unwrap();
        let twice = patch(&once, &resources()).unwrap();
        let boot = BootImage::parse(&twice).unwrap();
        let rd = Ramdisk::decode(&boot.ramdisk).unwrap();
        assert_eq!(rd.entries.iter().filter(|e| e.name == REAL_INIT).count(), 1);
        assert_eq!(rd.entries.iter().filter(|e| e.name == MODULE).count(), 1);
        assert_eq!(rd.find(REAL_INIT).unwrap().data, b"the system's init");
    }

    #[test]
    fn a_magisk_patched_image_is_refused() {
        let mut rd = Ramdisk { entries: Vec::new() };
        rd.add("init", 0o750, b"magisk init".to_vec()).unwrap();
        rd.add(".magisk", 0o750, Vec::new()).unwrap();
        assert!(patch(&image(&lz4_legacy(&rd.archive().unwrap())), &resources()).is_err());
    }

    #[test]
    fn a_kernel_banner_gives_its_kmi() {
        assert_eq!(kmi_from_banner(b"Linux version 5.15.197-android13-8-o-01222-g5db9a745ae6b (a@b)"), Some("android13-5.15".into()));
        assert_eq!(kmi_from_banner(b"Linux version 6.6.30-android15-4-gabcdef (a@b)"), Some("android15-6.6".into()));
        assert_eq!(kmi_from_banner(b"not a version"), None);
    }
}
