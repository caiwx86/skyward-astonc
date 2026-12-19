//! What a boot image header says of the build it was made under.
//!
//! Android packs the year and month of the build's security patch into the
//! `os_version` field of the boot image header (boot header v1 and later).
//! The bootloader reads the active slot's boot image as it starts the phone
//! and gives that month to the secure world as the boot patch level,
//! `YYYYMM01`, which KeyMint compares a data key's `BOOT_PATCHLEVEL` binding
//! against. A data key made by a newer build than the boot image of the
//! slot the phone starts from therefore cannot be used or renewed there,
//! whatever the recovery sets in properties: the slot whose boot header
//! carries a new enough month has to start instead.

use anyhow::{Context, Result};
use std::io::Read;
use std::path::Path;

const MAGIC: &[u8; 8] = b"ANDROID!";
const HEADER_LEN: usize = 44;
const OS_VERSION_AT: usize = 16;
const HEADER_VERSION_AT: usize = 40;

/// The boot patch level (`YYYYMMDD`, day 01) the boot image header in
/// `header` gives, or `None` where these bytes are not a boot image header
/// that carries a build date. The header layout of versions 1 through 4
/// shares the magic, `os_version` and `header_version` at these offsets;
/// version 0 and arbitrary data are refused.
pub fn patch_level(header: &[u8]) -> Option<u32> {
    if header.len() < HEADER_LEN || &header[..8] != MAGIC {
        return None;
    }
    let version = u32::from_le_bytes(header[HEADER_VERSION_AT..HEADER_VERSION_AT + 4].try_into().ok()?);
    if !(1..=4).contains(&version) {
        return None;
    }
    let os_version = u32::from_le_bytes(header[OS_VERSION_AT..OS_VERSION_AT + 4].try_into().ok()?);
    let month = os_version & 0x0f;
    let year = 2000 + ((os_version >> 4) & 0x7f);
    if !(1..=12).contains(&month) {
        return None;
    }
    Some(year * 10_000 + month * 100 + 1)
}

/// Read the first bytes of the boot image at `path` and give the boot
/// patch level its header carries. A missing partition gives `None`; any
/// other failure to read it is an error.
pub fn patch_level_of(path: &Path) -> Result<Option<u32>> {
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("open {}", path.display())),
    };
    let mut header = [0u8; HEADER_LEN];
    match file.read_exact(&mut header) {
        Ok(()) => Ok(patch_level(&header)),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(None),
        Err(e) => Err(e).with_context(|| format!("read the boot header of {}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(os_version: u32, header_version: u32) -> Vec<u8> {
        let mut h = vec![0u8; HEADER_LEN];
        h[..8].copy_from_slice(b"ANDROID!");
        h[OS_VERSION_AT..OS_VERSION_AT + 4].copy_from_slice(&os_version.to_le_bytes());
        h[HEADER_VERSION_AT..HEADER_VERSION_AT + 4].copy_from_slice(&header_version.to_le_bytes());
        h
    }

    /// The os_version values read off this phone's boot_a (2026-11) and an
    /// older boot_b (2026-10), as the bootloader reads them.
    #[test]
    fn a_boot_header_gives_the_month_of_its_build() {
        assert_eq!(patch_level(&header(0x1a00_01ab, 4)), Some(20_261_101));
        assert_eq!(patch_level(&header(0x1a00_01aa, 4)), Some(20_261_001));
    }

    #[test]
    fn bytes_that_are_no_boot_header_give_no_patch_level() {
        assert_eq!(patch_level(b""), None);
        assert_eq!(patch_level(b"not a boot image header, and long enough to pass the length"), None);
        let mut zero = header(0x1a00_01ab, 4);
        zero[OS_VERSION_AT..OS_VERSION_AT + 4].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(patch_level(&zero), None, "no month packed in");
        assert_eq!(patch_level(&header(0x1a00_01ab, 0)), None, "version 0 carries no os_version");
        assert_eq!(patch_level(&header(0x1a00_01ab, 5)), None, "an unknown header version");
    }
}
