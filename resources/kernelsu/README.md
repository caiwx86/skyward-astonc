# Bundled KernelSU LKM resources

The install page patches a system's `init_boot` with KernelSU's loadable
kernel module (LKM) when "KernelSU after a system update" is on, or when a
slot is picked on the "Patch KernelSU now" page. The kernel itself is left
alone: `ksuinit` becomes the ramdisk's first program, loads the module into
the running GKI kernel and hands control to the system's real `init`. This
works on any system whose kernel shares the module's KMI, rather than one
exact kernel build as a bundled AnyKernel3 zip did.

The recovery's ramdisk is packed with:

- `ksuinit` — the first program put in the patched ramdisk.
- `ksud` — KernelSU's daemon, written to `/data/adb/ksud`. The patched
  kernel brings it up at boot; without it no script under `/data/adb`
  would run, so the manager could never install itself.
- `manager.apk` — the manager, written to `/data/adb/manager.apk` and
  installed by a `service.d` script once Android's package manager is up.
- `kmi/<KMI>.ko` — one LKM per kernel generation, named after its KMI
  (`android13-5.15.ko`, `android14-6.1.ko`, …). The page picks the one
  matching the target slot's boot kernel automatically, or lets the user
  set a KMI by hand. Add another `.ko` here to support another kernel.

Source: <https://github.com/Baka-SU/BakaSU> (a KernelSU downstream), CI
run `50470340622` on `main`:

- `ksuinit`: artifact `ksuinit-aarch64` (BakaSU v4.2.0-rc3 tree).
- `kmi/*.ko`: every `aarch64-<kmi>-lkm` artifact of that run, renamed
  from `<kmi>_kernelsu.ko`. The Ace 3's ColorOS 17 kernel is
  `5.15.197-android13-8-...`, so `android13-5.15.ko` is the one it uses.
- `ksud`: artifact `unpacked-ksud-aarch64-linux-android`.
- `manager.apk`: latest BakaSU v1.0.0 release,
  <https://github.com/Baka-SU/BakaSU/releases/download/v1.0.0/BakaSU_v1.0.0_35341-arm64-v8a-release.apk>,
  renamed.

## Adding another KMI

Find the phone's KMI from its kernel banner (`5.15.197-android13-8` →
`android13-5.15`), download the matching `aarch64-<kmi>-lkm` artifact
from BakaSU's `build-lkm` workflow and put it in `kmi/<kmi>.ko`. Build
`ksuinit` and `ksud` from the same tree so their UAPI versions match;
the manager is the BakaSU v1.0.0 release above. No code change is needed: the packer takes every `.ko`
in `kmi/` and the page lists them.
