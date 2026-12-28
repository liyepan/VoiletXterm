# 技术栈：VoiletXterm 3.0.0

- 状态：已采纳（2026-12），取代 2.x 的 Kotlin + Compose Multiplatform 实现

## 结论

| 层 | 决定 |
| --- | --- |
| 语言 | Rust（edition 2024），单一原生二进制 |
| UI 框架 | Native Shell（NSH）0.11.1：`nsh-core`、`nsh-base`，Linux 用 `nsh-platform-linux`，Windows 用 `nsh-platform-windows` |
| 终端内核 | `alacritty_terminal` 0.26 |
| 伪终端 | `portable-pty` 0.9（POSIX PTY / Windows ConPTY） |
| SSH | 系统 `ssh`，在 PTY 中运行；保存的密码通过 `SSH_ASKPASS` 提供 |
| Telnet | 自研 IAC / NAWS 协商 |
| 串口 | `serialport` 4.x |
| 配置与凭据 | JSON 配置；凭据使用 AES-256-GCM 本地加密保存 |
| 字体 | 内置 JetBrains Mono NL（SIL OFL） |

## 平台与依赖

- **Linux**：Native Shell 的 Linux 后端使用 GTK 4，要求 **GTK 4.14+**，即 Ubuntu 24.04+、Debian 13+、Fedora 40+。软件包声明 `libgtk-4-1 (>= 4.14)`（deb）和 `gtk4 >= 4.14`（rpm）。不依赖 WebKitGTK。
- **Windows**：x86_64，MSVC 工具链；Native Shell 的 Windows 后端会用 MSVC 编译一个很小的 C++ 异常屏障，不需要额外安装 LLVM。

## 打包

- Linux x86_64 / aarch64：`.deb` 与 `.rpm`，二进制安装到 `/usr/bin/voiletxterm`，附带桌面入口、图标和字体许可证。
- Windows x86_64：NSIS 安装包与便携版 ZIP。
- 版本号统一从 `Cargo.toml` 读取。

## 相比 2.x 的变化

- 去掉 JVM、Gradle、Compose 和自带的 JRE，安装包从约 110 MB 降到约 10 MB 以内。
- 终端内核由 JediTerm 换成 `alacritty_terminal`。
- 界面保持与 2.2.0 相同的功能布局：工具栏、会话侧栏、会话与设置对话框、欢迎页、标签、分屏、搜索、缩放、复制 / 粘贴。
