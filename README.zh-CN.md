![Skyward Recovery](assets/hero.jpg)

# Skyward · 一加 Ace 3

[English](README.md) | 简体中文

[![最新版本](https://img.shields.io/github/v/release/caiwx86/skyward-astonc?label=release)](https://github.com/caiwx86/skyward-astonc/releases)
[![许可证](https://img.shields.io/github/license/caiwx86/skyward-astonc)](LICENSE)

[Skyward](https://github.com/kirklin/skyward) 是使用 Rust 从零编写的 Android recovery。本分支是它在**一加 Ace 3**上的非官方移植，只为一加 Ace 3 构建和发布镜像。

> **适用范围：** 这里发布的每个镜像都为一加 Ace 3（代号 `astonc`，型号 PJE110）打包。不要刷到其他手机上；fastboot 不会检查代号。上游 Skyward 支持其他机型，请使用[上游仓库](https://github.com/kirklin/skyward)。

<p align="center">
  <img src="assets/home.png" width="30%" alt="首页">
  <img src="assets/settings-dark.png" width="30%" alt="深色模式下的设置">
  <img src="assets/time-zone.png" width="30%" alt="时区">
</p>

## 机型

| | |
| --- | --- |
| 机型 | 一加 Ace 3（PJE110） |
| 代号 | `astonc` |
| 平台 | 骁龙 8 Gen 2 |
| 屏幕 | 6.78 英寸，1264 × 2780，560 dpi |
| 槽位 | A/B |
| 原厂版本 | `PJE110_17.0.1.200(CN01)` |

镜像以该版本的原厂 recovery 分区为基础打包。一加没有在打包工具可读取的地址提供完整包，所以这个分区保存在 [`stock/astonc`](stock/astonc)，每次构建都从这里开始。

## 功能

上游 Skyward 已经提供了完整的 recovery。本分支保留这些功能，并加上一加 Ace 3 的移植和本分支自己的功能。

### 本分支概要

- **一加 Ace 3 硬件适配**（`astonc`，PJE110）：屏幕、触摸、振动、NFC／安全元件、WLAN、电池／充电、温控和按分区区分的备份／清除；禁用 OPPO 的 `phoenix_recovery` 监督程序。
- **解密与 KernelSU**：recovery 侧解密 `/data`，包括降级系统的 keyblob；按目标槽位 KMI 自动／手动打 KernelSU LKM 补丁，并显示 A/B 槽已安装和待安装版本。
- **模块与多系统扩展**：Magisk／KernelSU／APatch root 模块管理，以及把 `rannki` 共享分区作为虚拟 SD 卡使用。
- **界面增强**：任意页面下拉控制中心、记住 Wi‑Fi 网络并开机自动连接、保留锁屏密码跨重启使用。
- **网络工具**：FTP、多语言 HTTP 文件管理和日志导出、无线 ADB、从 URL 下载安装包，仅绑定 WLAN 地址。
- **ColorOS 在线升级**：内置更新器读取 OnePlus／ColorOS 目录镜像，解析签名下载链接并在过期时重新获取，校验 MD5 后提供完整 OTA 包安装。更新页列出目录中的全部版本及构建时间、安全补丁、大小和更新日志节选，可选择目标版本。
- **构建与发布**：基于 Ace 3 原厂 recovery 打包镜像，并通过本分支自己的发布渠道发布和更新。

### 上游 Skyward 的功能

这些功能来自 [Skyward](https://github.com/kirklin/skyward) 0.6.1，不是本移植特有的：

- **双系统**：在已装系统旁边安装第二系统，在首页切换。
- **解密 data 分区**：用锁屏密码解密。
- **安装各种包**：从内部存储、U 盘或 ADB 安装 A/B 完整更新包、刷机包、分区镜像、sparse 镜像和第二系统。安装脚本可以使用 `7za`、`zstd`、`unzip -p`、`avbctl` 和 `resetprop`。
- **连接 WLAN**：连接 Wi-Fi 网络。
- **在线更新**：系统更新和 Skyward 自身的更新都可以在线完成。
- **备份与恢复**：备份系统、应用、照片、基带和 IMEI。
- **文件管理和 root 终端**：直接在手机上操作。
- **连接电脑**：支持 MTP、ADB 和 fastbootd。
- **清除数据**：每一项都写明会清除什么；恢复出厂设置可以选择保留内部存储或只保留备份，锁屏保持不变。
- **替换原厂 recovery**：处理系统发来的 recovery 请求；打开「自动重新刷入 Skyward」后，系统更新或刷机包覆盖 recovery 分区时会自动刷回。
- **没有系统时重装**：super 中没有系统时也能装回一个系统。
- **搜索**、高级工具（挂载分区、修复 SELinux 上下文、检查文件系统、导出日志、查看系统更新状态），以及显示电池健康和充电循环的「关于本机」。
- **重启和切换槽位**：重启到系统、recovery、fastboot、bootloader 或 EDL，切换下次启动的槽位。
- **15 种语言**、浅色/深色主题。

### 本分支外加的功能

这些是本分支在上游 0.6.1（`fdabdfe`）之后的提交中增加的功能：

- **一加 Ace 3 支持**（`astonc`，PJE110），设备配置和硬件适配见下表。
- **多系统工具箱虚拟 SD 卡支持**：挂载工具箱在手机自身分区划出的共享分区 `rannki`（recovery 内挂载到 `/rannkiSD`）；可从卡上选安装包/模块、把备份存到卡上，MTP 下作为第二个存储暴露。无此分区时不出现入口。
- **降级后仍能解密 data**：若 data 的 metadata 加密密钥由更高版本的系统生成（版本绑定高于当前系统），Skyward 会从 keyblob 明文 characteristics 读取其 OS/补丁版本，让 KeyMint 接受升级，避免 `upgradeKey` 的 `INVALID_ARGUMENT`。
- **KernelSU LKM 修补与 A/B 版本显示**：安装页的「安装系统后自动打 KernelSU 补丁」和「手动打 KernelSU 补丁」都按目标槽位内核的 KMI 写入匹配的 LKM，并在首次开机自动安装管理器。「手动打 KernelSU 补丁」页面现在分别显示 A/B 槽 `init_boot` 中已安装的 KernelSU 版本、本 recovery 将写入的版本、各自 KMI，以及未修补／已是最新／可升级／版本不同／无匹配模块等状态。手动改内核版本会立即更新待安装版本，修补完成后也会刷新对应槽位；读取在修补线程完成，不会卡住界面。
- **root 模块管理**：解密 data 后，启用、停用、标记移除 Magisk、KernelSU 和 APatch 的模块，从 zip 安装模块，或在模块导致系统开不了机时全部停用。模块脚本能找到它调用的程序。
- **下拉控制中心**：在任意页面从状态栏下拉，快速开关 Wi-Fi（已连接时显示网络名）、文件传输（MTP）和深色模式，并调节屏幕亮度与振动强度；松手时按拖动距离和速度决定展开还是收回。
- **记住 WLAN 密码**：可以把网络密码保存在 `/metadata/skyward/wifi`；WLAN 页面的「开机自动连接」开关（默认打开）在有保存的密码时，于下次启动连接信号最强的已保存网络。详情页「删除网络」会把该网络保存的密码一并删除，设置里的「安全」分区可以删除全部已保存网络。
- **保留锁屏密码**：解密页在启动时出现，解密后回到原来的页面，并可以把锁屏密码保存在 `/metadata/skyward/unlock`，下次启动自动解密；「安全」分区可以删除它。
- **本分支自己的发布流程**：构建和发布工作流以 `stock/astonc` 中的原厂 recovery 为基础打包镜像，在本分支发布，Skyward 的更新器会查找本分支的最新版本。
- **网络工具（WLAN）**：在**高级 → 网络工具**打开开关后提供十分钟服务：FTP 2121、HTTP 8080 的 `/sdcard` 文件管理页、导出日志、无线 adb（默认 5555）和「从 URL 下载」（下载 zip 到 `Download/` 并显示 SHA256）。默认账号 `skyward` / 密码 `123` / PIN `123456`，三项都可在页面上手动输入并**立即生效**；只读开关也即时生效。HTTP 页面是与 recovery 相同的 15 种语言，按浏览器语言自动选择、右上角可手动切换，按钮按功能配色并适配浅色/深色；另一台手机或电脑可打开页面粘贴长的 https 地址，也可在 `Download/link.txt` 留下地址。无线 adb 用 `echo SKYWARD <pin> | nc <ip> <端口>` 配对后 `adb connect <ip>:<端口>`；它只绑定 WLAN 地址、不重启原厂 USB adbd，若 5555 已被占用会自动改用相邻端口并在页面显示，空闲连接也不会被超时断开。十分钟到期、WLAN 地址消失或关掉开关时三个服务一起下线。

### 一加 Ace 3 的移植

| 部件 | 移植内容 |
| --- | --- |
| 屏幕 | 使用 OPPO 的 `oplus,dsi-bl-normal-max-level` 读取面板的正常最高亮度，设备配置中描述了 1264 × 2780 面板和圆角。 |
| 触摸 | 从 recovery 的 ramdisk 加载 `synaptics_tcm2` 及其完整依赖闭包，驱动 Synaptics S3910 的 OPPO HBP 触摸驱动（`synaptics,tcm-spi-hbp`）；触摸模块不再从其他分区加载，也不需要原厂的触摸守护进程。 |
| 振动 | 从 `vendor_dlkm` 加载 `qcom-hv-haptics`；校准运行前，从设备树读取马达周期（5882 µs）。 |
| WLAN | 启动 ADSP 和 modem（DMS 服务提供 WLAN MAC），加载 cnss2 栈与 `qca_cld3_kiwi_v2`，从 persist 读取 `wlan/WCNSS_qcom_cfg.ini`，启动时自动连接记住的网络。 |
| NFC / 安全元件 | 加载 `nxp-nci`，把 `/dev/nq-nci` 以 0660 交给 `nfc:nfc`，让安全元件服务能够注册。 |
| 电池 | 挂载 `modem` 后启动 ADSP；它的 PMIC GLINK 服务让 OPPO 的充电驱动注册电量计，recovery 和 fastbootd 中都能显示电量和温度。 |
| 密钥与校准 | 挂载 `persist`，安全世界在这里保存密钥服务所需的文件、WLAN MAC 地址和指纹校准数据。 |
| 温控 | 运行 `/vendor/bin/init.kernel.post_boot.sh`，把 CPU 集群交给 WALT，允许空闲 CPU 下电，并设置内存总线。 |
| 原厂 recovery | 禁用 OPPO 的 `phoenix_recovery`，否则它会在半小时后重启手机，并丢掉 `misc` 中的启动请求。 |
| 系统信息 | 从 OPPO 分区根目录读取 build ID（init 也是从这里读的），让「关于本机」显示已安装系统的版本。 |
| 备份和清除 | 备份 OPPO 的基带/EFS 分区（`modemst1`、`modemst2`、`fsg`、`fsc`、`persist`），备份 data 时跳过安全世界的目录；清除 OPPO 的日志目录。 |

完整的设备配置在 [`devices/astonc.toml`](devices/astonc.toml)。

## 安装

需要先解锁 bootloader。发布包对应原厂版本 `PJE110_17.0.1.200(CN01)`。发布包的文件名是 `skyward-<版本>-astonc-<原厂版本>.zip`，其中 `<原厂版本>` 是镜像所基于的一加系统版本，其中的括号会写成下划线，避免把路径交给 shell 的刷机软件出错。

从 [Releases](https://github.com/caiwx86/skyward-astonc/releases) 下载最新的 zip 和 `SHA256SUMS`，然后校验下载：

```sh
sha256sum --check SHA256SUMS
```

解压，并在手机处于 fastbootd 模式时，把镜像刷入两个 recovery 槽位：

```sh
unzip skyward-*-astonc-*.zip
fastboot flash recovery_a skyward-*-astonc-*.img
fastboot flash recovery_b skyward-*-astonc-*.img
fastboot reboot recovery
```

上面的通配符假设目录里只有一个发布包。如果保留了多个版本，请使用发布页上的完整文件名，并在 shell 中给镜像路径加上引号。

data 分区加密时，第一次启动会停在解密页。可以勾选记住密码，密码保存在 `/metadata/skyward/unlock`，仅 root 可读。

> **ADB 是无授权 root shell。** 手机处于 Skyward 时，任何人拿到手机和数据线都能访问存储。请不要在 recovery 中无人看管手机。在**设置**中关闭 **adb 调试** 后，重启也保持关闭；`adb sideload`、文件传输和 fastboot 仍然可用。

## 更新

Skyward 检查的是**本分支**的 Releases，而不是上游的。连接 WLAN，打开**设置 → Skyward 更新**，安装最新版本。也可以在**安装**页面安装解压后的镜像。GitHub 对未认证地址的 API 每小时有次数限制；额度用尽时，检查会改从 GitHub 网页读取版本标签和发布包自带的 `SHA256SUMS`，仍能得到刷机包及其 SHA-256。

打开**自动重新刷入 Skyward** 后，系统更新或刷机包覆盖 recovery 分区时，Skyward 会把自己刷回去。

### data 解密失败时

KeyMint 检查 keyblob 中的四项版本绑定：`OS_VERSION`、`OS_PATCHLEVEL`、
`VENDOR_PATCHLEVEL` 和 `BOOT_PATCHLEVEL`。前三项来自系统属性，可以由
Skyward 从 keyblob 的明文 characteristics 采用；在本机实测，`BOOT_PATCHLEVEL` 来自 bootloader 读的 boot 镜像头 `os_version` 的月份字段（boot_a 是 2026-11，boot_b 是 2026-10）；不是可写的 `ro.vendor.boot_security_patch`，也不是 `vbmeta` 的 `com.android.build.boot.security_patch` 属性（改了无效）。

若日志出现 `upgradeKey ... INVALID_ARGUMENT (-38)`，说明 key 的绑定版本高于
当前槽实际给 KeyMint 的版本（不是参数结构错误）。检查当前槽的 boot 镜像头 os_version 月份：老 boot 头 2026-10 解不开绑定 2026-11-01 的 17 版 data key，必须启动匹配的 17 槽。不要在未重签 AVB 时改 boot 头，会让该槽校验失败黑屏。

Skyward 启动时会自动比对：data key 的 `BOOT_PATCHLEVEL` 高于当前槽 boot 镜像头
的月份、另一槽的 boot 头足够新且没有进行中的更新时，会把当前 Skyward recovery
复制到另一槽的 recovery 分区（那里还没有 Skyward 时），把下一启动槽切到那一槽
并重启进入 recovery，使 bootloader 给 KeyMint 正确的 `BOOT_PATCHLEVEL`；切换
记录在 `/metadata/skyward/slot-to-start`，避免在两槽间来回切换。两槽都不够新
时只在日志说明，不改动槽位；数据 key 读不到或更新未完成时同样不动槽位。

解密链路已尽量做成不因旁支失败而中断：

- keyblob 的版本绑定只读取存在的项（旧 KeyMint 可能只写了部分项，补丁可能是
  `YYYYMM` 月份格式）；`adopt_installed_version` 会把系统属性（`release`、
  `security_patch`、`vendor.build.security_patch` 等）按已装系统和 key 绑定的
  较大值上报给 HAL，个别属性设置失败只记日志。
- `begin`/`update`/`finish`/`GET_KEY_CHARACTERISTICS`/`CONVERT_STORAGE_KEY`/
  `usable` 遇到 `KEY_REQUIRES_UPGRADE`（-62）或 `INVALID_ARGUMENT`（-38）时会
  自动 `upgradeKey` 后重试一次，兼容只带回 ApplicationId、带 GCM 参数、带
  PURPOSE 的 GCM 参数三种形式，以及返回空 blob 或 null blob 表示无需变更。
- 恢复启动时固件加载、额外挂载、内核模块加载、文件交接、硬件服务目录与描述发布、
  库放置、单个密钥服务程序（qseecomd/ssgtzd、凭据服务、weaver、boot control 等）
  失败都只写入内核日志，不再阻断 key 服务与 data 解密页；未挂载分区的脚本和描述
  被跳过。系统属性文件、init `.rc` 脚本、vintf 描述文件中任意一个损坏或读不出时，
  只跳过那一个文件，其余分区的密钥服务照常启动；init 命名程序失败也继续。
- 若挂载 `vendor_dlkm_a` 报 `block count ... exceeds size of device`，说明该槽
  super 里的 vendor_dlkm 内容与文件系统大小不符。按对应原厂包的 vendor_dlkm
  镜像，按它的 LP extents 写回即可恢复；之后 data 解密可正常打开。

## 双系统

Skyward 可以在手机自身分区中已装的 ColorOS 或第三方 ROM 旁边安装第二系统，并在首页的**双系统**中切换。第二系统的根文件系统是 data 分区中的一个文件，文件系统不能移动或删除它；两个系统的启动镜像中，没写进 boot 分区的那套保存在另一个这样的文件里。切换系统只改写一个槽位，也就是当前启动的这个槽位的 boot 和 init_boot 分区：把要启动的系统那套写进去，另一套先存回文件，槽位本身不因切换而改变。每一步都先记录在 `/metadata` 中，切换过程中断电的话，下次启动会完成这次切换。vendor_boot、dtbo、recovery、vbmeta、固件和 super 都保持不变。

第二系统是一个 zip：

| 文件 | 内容 |
| --- | --- |
| `system.toml` | `id`、`name`、`version`、`filesystem`，可选的 `init`（默认 `/sbin/init`）和 `minimum`（最少需要的字节数） |
| `boot.img` | bootloader 启动的内核 |
| `rootfs.img` | 根文件系统镜像 |
| `init_boot.img` | 只有自带第一阶段 ramdisk 的系统需要 |

没有自带 init_boot 镜像的系统，从 Skyward 生成的镜像启动：它按主系统第一阶段的方式加载内核模块，在 data 分区中找到根文件系统，挂载后运行 `init`。失败时会回到 Skyward，并把原因留在 `misc`。

## 构建

构建使用 `rust-toolchain.toml` 指定的 Rust 工具链、它的 `aarch64-linux-android` 目标、Android NDK r29 和 [cargo-ndk](https://github.com/bbqsrc/cargo-ndk)。recovery 服务针对手机构建，打包工具针对电脑构建：

```sh
cargo ndk -t arm64-v8a --platform 30 build --release -p skyward
cargo build --release -p skyward-pack
```

第二系统的第一个程序在任何动态库可用之前运行，因此构建为静态程序：

```sh
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo ndk -t arm64-v8a --platform 30 build --release \
  -p skyward-system-init --target-dir target/system-init
```

解压 `stock/astonc` 中保存的原厂 recovery，校验后打包镜像：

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

测试和代码检查：

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo ndk -t arm64-v8a --platform 30 clippy --workspace --all-targets -- -D warnings
```

`skyward-preview` 在电脑上绘制页面，不需要手机：

```sh
cargo run --release -p skyward-preview -- target/preview --lang en
```

### 发布

`.github/workflows/astonc.yml` 在每次推送时完成代码检查、测试和构建，并把 zip 作为 artifact 上传。推送到 `main` 时默认会把这次构建发布为 Release：标签是工作区版本（当前为 `v0.6.1`），并移动到本次构建的提交上。`v*` 标签与工作区版本一致时，或手动运行并勾选 **Publish the image built as a release**（默认已勾选）时，也会发布当前版本。每个 Release 都带有 zip 和 `SHA256SUMS`，Skyward 的更新器会在这里查找最新版本。

### 翻译

每种语言的文字是 `crates/skyward-ui/locales` 中的一个 TOML 文件，以地区代码命名。`en.toml` 是参照文件；缺少文字或占位符不一致时，构建会停止。用 `skyward-preview --lang <地区代码>` 绘制对应语言的页面，检查文字是否放得下。

## 说明

- 文件名用 `_CN01` 代替 `(CN01)`：Kernel Flasher 把镜像路径未经引用地交给 shell，括号会导致它开始刷入后报 `Index 0 out of bounds for length 0`。
- 这是非官方移植，与一加和上游 Skyward 项目都没有隶属关系。
- 镜像基于 `PJE110_17.0.1.200(CN01)` 打包。其他原厂版本可能需要重新移植，至少需要更换对应的原厂 recovery 分区。
- 刷入 recovery 可能导致手机变砖。请先备份重要数据。

## 致谢

Skyward 由 Kirk Lin 和贡献者编写：<https://github.com/kirklin/skyward>。一加 Ace 5 Pro 的移植、设备配置和发布流程由 [venti1112](https://github.com/venti1112) 完成；一加 Ace 3 的适配在本分支中，由 [caiwx86](https://github.com/caiwx86) 完成。

## 许可证

[AGPL-3.0-or-later](LICENSE)
