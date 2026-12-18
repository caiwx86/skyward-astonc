# Bundled KernelSU AnyKernel3

`AnyKernel3.zip` is the bundled kernel the install page can flash after an
A/B system update when "KernelSU after a system update" is on.

- Source: <https://github.com/LingLuo17/OnePlus_KernelSU_SUSFS>
- Release: `v2.4.0-r14`
- Asset: `SukiSU-Nova-35196-OnePlus-12R-5.15.197-A16-AnyKernel3.zip`
- Kernel: `5.15.197-android13-8-ga4848d9537d0-ab218004944`
- SHA-256: `a278726a63e5854dafa34c83d0a19ad07f3f3a8c693f001f3d2226d3749be871`

The Ace 3 (PJE110) is the 12R hardware platform; its ColorOS 17
17.0.1.200 stock image carries a 5.15.197 kernel. The zip has
`do.devicecheck=0` and checks the kernel version at install time.

If the phone's kernel version differs, replace this file with the matching
AnyKernel3 zip from the same project before building.
