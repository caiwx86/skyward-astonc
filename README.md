![Skyward Recovery](assets/hero.jpg)

# Skyward for OnePlus Ace 3

English | [简体中文](README.zh-CN.md)

[![Latest release](https://img.shields.io/github/v/release/caiwx86/skyward-astonc?label=release)](https://github.com/caiwx86/skyward-astonc/releases)
[![License](https://img.shields.io/github/license/caiwx86/skyward-astonc)](LICENSE)

[Skyward](https://github.com/kirklin/skyward) is an Android recovery written in
Rust from scratch. This fork is an unofficial port of it to the **OnePlus
Ace 3**, and it builds and publishes images for that phone alone.

> **Scope:** every image released here is packed for the OnePlus Ace 3
> (codename `astonc`, model PJE110). Do not flash it on another phone; fastboot
> does not check the codename. Upstream Skyward supports a different set of
> devices; use [the upstream repository](https://github.com/kirklin/skyward) for
> those.

<p align="center">
  <img src="assets/home.png" width="30%" alt="Home">
  <img src="assets/settings-dark.png" width="30%" alt="Settings in dark mode">
  <img src="assets/time-zone.png" width="30%" alt="Time zone">
</p>

## The phone

| | |
| --- | --- |
| Model | OnePlus Ace 3 (PJE110) |
| Codename | `astonc` |
| SoC | Snapdragon 8 Gen 2 |
| Display | 6.78-inch, 1264 × 2780, 560 dpi |
| Slots | A/B |
| Stock build | `PJE110_17.0.1.200(CN01)` |

The image is built on the recovery partition from that stock build. OnePlus
does not publish a full package at an address the packer can read, so the
partition is kept in [`stock/astonc`](stock/astonc) and every build starts
from there.

## Features

Skyward upstream already provides a full recovery. This fork keeps those
features and adds the Ace 3 port and the features below.

### This fork in brief

- **OnePlus Ace 3 hardware port** (`astonc`, PJE110): display, touch, haptics,
  NFC/secure element, WLAN, battery/charging, thermal tuning and partition-aware
  backup/wipe; OPPO's `phoenix_recovery` supervisor is disabled.
- **Decryption and KernelSU**: recovery-side `/data` decryption including
  downgraded keyblobs; automatic and manual KernelSU LKM patching matched to
  each slot's KMI, showing installed and pending versions for both slots.
- **Module and multi-system extras**: Magisk/KernelSU/APatch root module
  management, and the `rannki` shared partition exposed as a virtual SD card.
- **Recovery UX**: a pull-down control centre, remembered Wi-Fi networks with
  connect-at-startup, and a kept screen lock across restarts.
- **Wireless tools**: FTP, a multilingual HTTP file manager with log export,
  wireless ADB, and package download from a URL, bound to the Wi-Fi address.
- **ColorOS online updates**: the built-in updater reads the OnePlus/ColorOS catalog mirror, resolves signed download links, refreshes them when they expire, verifies MD5 and offers the full OTA package to install. The update page lists every catalog release with build time, security patch, size and a changelog excerpt so the target can be chosen.
- **Build and releases**: images build from the Ace 3 stock recovery and are
  published and updated through this fork's own release channel.

### From upstream Skyward

These come from [Skyward](https://github.com/kirklin/skyward) 0.6.1 and are not
specific to this port:

- **Dual boot** a second system beside the installed one, and switch from the home page.
- **Decrypt /data** with the screen lock.
- **Install packages** from internal storage, a USB drive or ADB. It takes A/B full OTA packages, flashable zips, partition images, sparse images and second systems. Install scripts get `7za`, `zstd`, `unzip -p`, `avbctl` and `resetprop`.
- **Connect to Wi-Fi networks**.
- **Update online**: system updates and Skyward's own releases.
- **Back up and restore** the system, apps, photos, the baseband and IMEI.
- **Browse files and open a root terminal** on the phone.
- **Connect over MTP, ADB and fastbootd**.
- **Wipe data** with every choice spelling out what it removes, and a factory reset that
  can keep internal storage or only the backups, the screen lock unchanged.
- **Replace the stock recovery**: handle the system's recovery requests and, with **Flash Skyward again** on, write Skyward back after a system update or a zip that overwrites the recovery partitions.
- **Reinstall a system** when super holds none.
- **Search**, advanced tools (mount partitions, fix SELinux contexts, check filesystems, export logs, read the system update state), and an About page with battery health and charge cycles.
- **Reboot and switch slots**: reboot to system, recovery, fastboot, bootloader or EDL, and switch the slot that starts next.
- **15 languages**, light and dark themes.

### Added by this fork

These are the changes this fork adds on top of upstream 0.6.1 (`fdabdfe`):

- **OnePlus Ace 3 support** (`astonc`, PJE110), with the device config and hardware bring-up described below.
- **Virtual SD card support for the multi-system toolbox**: mounts the shared `rannki` partition the toolbox keeps in the phone's own storage (at `/rannkiSD` in recovery); packages/modules can be picked from the card, backups can be saved to it, and it is exposed as a second storage over MTP. No entries appear when the partition is absent.
- **Root module management**: after /data is decrypted, turn Magisk, KernelSU and APatch modules on and off, mark them for removal, install one from a zip, or turn them all off when one keeps the system from starting. Module scripts find the programs they call.
- **KernelSU LKM patching with A/B version display**: both the automatic patch after a system update and the manual **Patch KernelSU now** page write the LKM matching the target slot's kernel KMI, and install the manager at first boot. The manual page now shows, for each of A and B, the KernelSU version already in that slot's `init_boot`, the version this recovery would write, the KMI of each, and whether the slot is unpatched, up to date, upgradable, a different build, or has no matching module. Changing the KMI by hand updates the pending version at once; patching a slot refreshes that row. Reads run on the patcher's worker, so the page never waits on the partition.
- **Pull-down control centre**: pull down from the status bar on any page for switches for Wi-Fi (naming the network it is joined to), file transfer (MTP) and the dark theme, and sliders for brightness and vibration strength; how far and how fast the pull was decides whether it stays open.
- **Remembered Wi-Fi networks**: optionally keep a network's password in `/metadata/skyward/wifi`; the Wi-Fi page's **Connect at startup** switch (on by default) joins the strongest remembered network at the next start, only where a password is kept. Forgetting a network takes its saved password with it, and the Security section removes every remembered network.
- **Kept screen lock**: the decrypt page opens on start, returns to the page it came from, and can keep the screen lock in `/metadata/skyward/unlock` for the next starts; the Security section removes it.
- **This fork's releases**: the build and release workflow packs the image on the stock recovery in `stock/astonc`, publishes it here, and Skyward's updater looks for this fork's newest release.
- **Network tools over Wi-Fi**: from **Advanced → Network tools**, turn on a ten-minute bundle while a Wi-Fi network has an address: FTP on port 2121 and an HTTP page on 8080 for `/sdcard` (both with the account shown on the page (default `skyward` / `123`), `GET /logs` and **Export logs for download** (a tar of the recovery log, dmesg, logcat and the phone's details), a wireless adb on 5555, and **Download a package from URL** which writes a zip to `Download/` and reports its SHA256 for the install page to pick. The HTTP page is a small file manager behind Basic login: folder breadcrumbs, downloads, uploads, new folders, rename and delete, all inside `/sdcard`, with the PIN from the phone's page needed for changes (default `123456`) and the **Read only** switch hiding every one of them, including the remote URL form. All three words can be typed on the **Network tools** page itself, before or while the switch is on; they take effect at once, as does the **Read only** switch. The HTTP file page speaks the same 15 languages as the recovery, follows the browser's `Accept-Language` and has its own language menu; its buttons are colour-coded and it follows light and dark preferences. Its **Download a package from a URL** form takes a long https address pasted on another phone or computer (`http://<ip>:8080/`; `?url=<address>` pre-fills it), hands it to the recovery's own downloader and shows its progress and SHA256 on the screen; a computer can also leave an address in `Download/link.txt` (MTP, adb or the file page) and **Read a URL from link.txt** picks it up. A computer pairs for wireless adb by sending `SKYWARD <pin>` to the adb port shown on the page (5555 by default, for example `echo SKYWARD 123456 | nc <ip> 5555`) before `adb connect <ip>:<port>`; `adb shell`, `push` and `pull` then work as usual. The adb transport is the recovery's own: the stock adbd stays on USB and is never restarted by the network tools, the listeners bind only to the WLAN's address, and an idle `adb connect` is not dropped after a quiet half-minute. Should something else already hold 5555 (a system that gave adbd a TCP port, for instance), the wireless shell steps to the next free port and the page shows it, so neither side loses its connection. The PIN pairs only the computer that gave it; changing the PIN pairs every computer out again. Everything takes itself off after ten minutes, when the Wi-Fi address goes away, or when the switch is turned off.

### The Ace 3 port

| Part | What this port does |
| --- | --- |
| Display | Sets the panel's normal maximum brightness from OPPO's `oplus,dsi-bl-normal-max-level` property, with the 1264 × 2780 panel and its rounded corners described in the device config. |
| Touch | Loads `synaptics_tcm2` and its whole dependency closure from the recovery ramdisk for the Synaptics S3910 behind OPPO's HBP touch driver (`synaptics,tcm-spi-hbp`); no touch module is loaded from another partition, and the vendor's touch daemon is not needed. |
| Haptics | Loads `qcom-hv-haptics` from `vendor_dlkm` and reads the motor's period (5882 µs) from the device tree until calibration runs. |
| Wi-Fi | Carries its own `wpa_supplicant`, libraries, the cnss2 stack's `.ko` modules with their `modules.dep`, and every firmware file the WLAN and the display ask for in the recovery ramdisk; rewrites the ramdisk's ueventd firmware folders and puts that firmware in `/etc/firmware`, the loader's first folder, so no WLAN data comes from `vendor`, `odm` or `persist`. Starts the ADSP and the modem (whose DMS service gives the WLAN MAC) and joins the remembered network at startup. |
| NFC / secure element | Loads `nxp-nci` and gives `/dev/nq-nci` to `nfc:nfc` with mode 0660, so the secure element service can register. |
| Battery | Starts the ADSP after mounting `modem`; its PMIC GLINK services let OPPO's charger driver register the gauge, so the pages show the battery's level and temperature, in recovery and fastbootd. |
| Keys and calibration | Mounts `persist`, where the secure world keeps key-service files, the WLAN MAC address and fingerprint calibration. |
| Thermals | Runs `/vendor/bin/init.kernel.post_boot.sh` to hand the CPU clusters to WALT, allow idle CPUs to power down and set the memory bus. |
| Stock recovery | Disables OPPO's `phoenix_recovery`, which would restart the phone after half an hour and lose the boot request in `misc`. |
| System info | Reads OPPO's build ID from the root of its partition, where init reads it, so the About page shows the installed system's version. |
| Backup and wipe | Backs up OPPO's baseband/EFS partitions (`modemst1`, `modemst2`, `fsg`, `fsc`, `persist`) and leaves the secure-world folders in /data out; wipes OPPO's log folders. |

The WLAN bundle in `resources/wlan/astonc` holds `wpa_supplicant`, `lib64/`,
`modules/` (the driver's `.ko` files and their `modules.dep`) and `firmware/`
(the `kiwi/`, `wlan/` and panel files the drivers ask for). The packer puts
them under `skyward/wlan` in the ramdisk and rewrites `system/etc/ueventd.rc`;
as the recovery starts it copies `firmware/` into `/etc/firmware`.

The full device configuration is in [`devices/astonc.toml`](devices/astonc.toml).

## Install

Skyward needs an unlocked bootloader. The release is packed for
`PJE110_17.0.1.200(CN01)`. Release zips are named
`skyward-<version>-astonc-<stock>.zip`, where `<stock>` is the OnePlus build
the image is packed on, with its parentheses written as underscores so the
image name stays safe for flashers that hand paths to a shell.

Download the newest zip and `SHA256SUMS` from
[Releases](https://github.com/caiwx86/skyward-astonc/releases), then check
the download:

```sh
sha256sum --check SHA256SUMS
```

Unzip it and, with the phone in fastbootd mode, flash the image to both
recovery slots:

```sh
unzip skyward-*-astonc-*.zip
fastboot flash recovery_a skyward-*-astonc-*.img
fastboot flash recovery_b skyward-*-astonc-*.img
fastboot reboot recovery
```

The globs above assume one release zip is in the directory. If you keep
several, use the exact names from the release page, and quote the path in the
shell.

When /data is encrypted, Skyward opens the decrypt page on first start. The
password can be remembered; it is kept in `/metadata/skyward/unlock`, readable
by root alone.

> **ADB is a root shell without authorization.** While the phone is in
> Skyward, anyone with the phone and a cable can reach its storage. Do not
> leave it unattended in recovery. **adb debugging** in Settings turns it
> off, and it stays off across restarts; `adb sideload`, file transfer and
> fastboot work either way.

## Updating

Skyward checks **this fork's** releases, not upstream's. Connect to
Wi-Fi, open **Settings → Skyward update**, and install the newest release. An
unzipped image can also be installed from **Install**. GitHub lets an
unauthenticated address ask its API only so often an hour; when that is used
up, the check reads the release's tag and its `SHA256SUMS` from GitHub's own
pages instead, so it still finds the zip and its SHA-256.

With **Flash Skyward again** on, a system update or a flashable zip that writes
over the recovery partitions puts Skyward back.

## Dual boot

Skyward can install a second system beside the ColorOS or custom ROM already
in the phone's own partitions, and switch between them from **Dual boot** on
the home page. The second system's root is a file in /data that the filesystem
may neither move nor delete; the boot set not written into the boot partitions
is kept in another such file. A switch rewrites the boot and init_boot
partitions of the one slot the phone starts from, putting the boot set of the
system to start there and keeping the other's in the file first, so the slot
itself does not change; each step is recorded in /metadata first, so a switch
interrupted by a power loss is finished on the next start. vendor_boot, dtbo,
recovery, vbmeta, firmware and super stay as they are.

A second system is a zip:

| File | Contents |
| --- | --- |
| `system.toml` | `id`, `name`, `version` and `filesystem`; optional `init` (default `/sbin/init`) and `minimum` bytes |
| `boot.img` | The kernel the bootloader starts |
| `rootfs.img` | The root filesystem image |
| `init_boot.img` | Only for a system with its own first-stage ramdisk |

Without its own init_boot image, the second system starts from one Skyward
generates: it loads the installed system's first-stage kernel modules, finds
the root in /data, mounts it and runs `init`. If that fails, it falls back to
Skyward and leaves the reason in `misc`.

## Build

The build uses the Rust toolchain in `rust-toolchain.toml`, its
`aarch64-linux-android` target, Android NDK r29 and
[cargo-ndk](https://github.com/bbqsrc/cargo-ndk). Build the recovery service
for the phone and the packer for the computer:

```sh
cargo ndk -t arm64-v8a --platform 30 build --release -p skyward
cargo build --release -p skyward-pack
```

The second system's first program runs before any shared library is available,
so it is built as a static program:

```sh
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo ndk -t arm64-v8a --platform 30 build --release \
  -p skyward-system-init --target-dir target/system-init
```

Unpack the stock recovery kept in `stock/astonc`, check it, and pack the
image:

```sh
cd stock/astonc
zstd -d -f recovery.img.zst -o recovery.img
sha256sum --check recovery.img.sha256
cd ../..

mkdir -p out
target/release/skyward-pack recovery \
  --stock stock/astonc/recovery.img \
  --binary target/aarch64-linux-android/release/skyward \
  --system-init target/system-init/aarch64-linux-android/release/system-init \
  --config devices/astonc.toml \
  --font resources/fonts/MiSansVF.ttf \
  --mono resources/fonts/KirkMono-Regular.ttf \
  --mono-license resources/fonts/KirkMono-OFL.txt \
  --wlan resources/wlan/astonc \
  --out out/skyward-astonc.img
```

Tests and lints:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo ndk -t arm64-v8a --platform 30 clippy --workspace --all-targets -- -D warnings
```

`skyward-preview` renders the pages on the computer, without a phone:

```sh
cargo run --release -p skyward-preview -- target/preview --lang en
```

### Releases

`.github/workflows/astonc.yml` runs the checks and builds the Ace 3 image
on every push, then uploads the zip as an artifact. A push to `main` publishes
it as a release by default: the tag is the workspace version (currently
`v0.6.1`), moved to the commit built. A `v*` tag whose name matches the
workspace version, and a manual run with **Publish the image built as a
release** ticked (the default), publish the current version too. Each release
carries the zip and `SHA256SUMS`, and Skyward's updater looks for the newest
release here.

### Translations

Each language is one TOML file in `crates/skyward-ui/locales`, named by its
locale. `en.toml` is the reference; the build stops on a missing text or a
different set of placeholders. Draw the pages in a language with
`skyward-preview --lang <locale>` to check that its texts fit.

## Notes

- File names use `_CN01` instead of `(CN01)`: Kernel Flasher passes the image
  path to a shell unquoted, and the parentheses made it fail with `Index 0 out
  of bounds for length 0` after the flash had started.
- This is an unofficial port, not affiliated with OnePlus or the upstream
  Skyward project.
- The image is packed for `PJE110_17.0.1.200(CN01)`. A different stock build
  may need a new port, or at least a new stock recovery partition.
- Flashing a recovery can brick the phone. Back up
  anything important first.

## Credits

Skyward is written by Kirk Lin and contributors:
<https://github.com/kirklin/skyward>. The OnePlus Ace 5 Pro port, device
configuration and release workflow were made by
[venti1112](https://github.com/venti1112); the OnePlus Ace 3 adaption lives
in this fork and was made by [caiwx86](https://github.com/caiwx86).

## License

[AGPL-3.0-or-later](LICENSE)
