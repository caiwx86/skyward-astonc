# Bundled KernelSU LKM resources

The install page patches a newly installed system's `init_boot` with
KernelSU's loadable kernel module (LKM) when "KernelSU after a system update"
is on, or when the user patches the current slot by hand. The kernel itself
is left alone: `ksuinit` becomes the ramdisk's first program, loads the
module into the running GKI kernel and hands control to the system's real
`init`. This works on any system whose kernel shares the module's KMI,
rather than one exact kernel build as a bundled AnyKernel3 zip did.

The four files here are packed into the recovery's ramdisk:

- `ksuinit` — the first program put in the patched ramdisk.
- `kernelsu.ko` — the LKM, built for the Ace 3's KMI `android13-5.15`
  (its ColorOS 17 kernel is `5.15.197-android13-8-...`).
- `ksud` — KernelSU's daemon, written to `/data/adb/ksud`. The patched
  kernel brings it up at boot; without it no script under `/data/adb`
  would run, so the manager could never install itself.
- `manager.apk` — the manager, written to `/data/adb/manager.apk` and
  installed by a `service.d` script once Android's package manager is up.

Source: <https://github.com/Baka-SU/BakaSU> (a KernelSU downstream), CI
run `50470340622` on `main`:

- `ksuinit`: artifact `ksuinit-aarch64` (BakaSU v4.2.0-rc3 tree).
- `kernelsu.ko`: artifact `aarch64-android13-5.15-lkm`, renamed from
  `android13-5.15_kernelsu.ko`.
- `ksud`: artifact `unpacked-ksud-aarch64-linux-android`.
- `manager.apk`: artifact `Manager-release`,
  `BakaSU_v4.2.0-rc3_35337-arm64-v8a-release.apk`, renamed.

## Replacing the LKM for another KMI

Find the phone's KMI from its kernel banner (`5.15.197-android13-8` →
`android13-5.15`), download the matching `aarch64-<kmi>-lkm` artifact from
BakaSU's `build-lkm` workflow, and replace `kernelsu.ko` here. Build the
manager and `ksuinit` from the same tree so their UAPI versions match.
