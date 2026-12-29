# 技术栈：VoiletXterm 3.2.0

- 状态：已采纳（2026-12），取代 2.x 的 Kotlin + Compose Multiplatform 实现

## 结论

| 层 | 决定 |
| --- | --- |
| 语言 | Rust（edition 2024），单一原生二进制 |
| UI 框架 | Native Shell（NSH）0.11.1：`nsh-core`、`nsh-base`（原生控件与 `nsh_base::theme()` 主题令牌），Linux 用 `nsh-platform-linux`，Windows 用 `nsh-platform-windows` |
| 图标 | Lucide 线性图标（ISC 许可），通过 NSH 原生 `svg(ImageSrc::svg_markup(...))` 渲染并绑定 `currentColor`；Windows 通过 `winresource` 嵌入 `.ico`（资源 ID 1） |
| 终端内核 | `alacritty_terminal` 0.26 |
| 本地伪终端 | `portable-pty` 0.9（仅用于本地 shell 与测试，SSH 不经过系统 PTY/ConPTY） |
| SSH | 内置纯 Rust SSH 客户端（`russh` 0.67 + `russh-config` + `tokio`），支持密码、键盘交互、OpenSSH / PEM / PuTTY `.ppk` 私钥（含密码短语）、`ProxyJump`、`~/.ssh/config` 与 `~/.ssh/known_hosts` 验证 |
| Telnet | 自研 IAC / NAWS 协商 |
| 串口 | `serialport` 4.x |
| 配置与凭据 | JSON 配置（向后兼容旧版 `seedPalette` 字段）；Linux 进程内通过 D-Bus Secret Service（`secret-service` 4，与旧版 `secret-tool` 属性兼容，2s 超时防阻塞，无会话总线时回退本地 AES-256-GCM 密库），Windows 直接调用 Win32 `CryptProtectData` / `CryptUnprotectData`（无子进程闪窗） |
| SSH 私钥 | 会话对话框用 NSH `file_dialog()` 选择文件；内置客户端在进程内直接读取与解密私钥，不调用系统 `ssh`，不受开放文件权限限制，也无需临时副本；保存的会话记录原始路径 |
| 字体 | 内置 JetBrains Mono NL（SIL OFL） |

## 平台与依赖

- **Linux**：Native Shell 的 Linux 后端使用 GTK 4，要求 **GTK 4.14+**，即 Ubuntu 24.04+、Debian 13+、Fedora 40+。软件包声明 `libgtk-4-1 (>= 4.14)`（deb）和 `gtk4 >= 4.14`（rpm）。不依赖 WebKitGTK。
- **Windows**：x86_64，MSVC 工具链；Native Shell 的 Windows 后端使用 Win32 / Direct2D / DirectWrite。时间查询使用 `GetLocalTime`，DPAPI 凭据读写使用原生 `crypt32.dll`，不依赖系统 OpenSSH 或 PowerShell 子进程。
