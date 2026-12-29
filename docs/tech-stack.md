# 技术栈：VoiletXterm 3.1.1

- 状态：已采纳（2026-12），取代 2.x 的 Kotlin + Compose Multiplatform 实现

## 结论

| 层 | 决定 |
| --- | --- |
| 语言 | Rust（edition 2024），单一原生二进制 |
| UI 框架 | Native Shell（NSH）0.11.1：`nsh-core`、`nsh-base`（原生控件与 `nsh_base::theme()` 主题令牌），Linux 用 `nsh-platform-linux`，Windows 用 `nsh-platform-windows` |
| 图标 | Lucide 线性图标（ISC 许可），通过 NSH 原生 `svg(ImageSrc::svg_markup(...))` 渲染并绑定 `currentColor`；Windows 通过 `winresource` 嵌入 `.ico`（资源 ID 1） |
| 终端内核 | `alacritty_terminal` 0.26 |
| 伪终端 | `portable-pty` 0.9（POSIX PTY / Windows ConPTY） |
| SSH | 系统 `ssh`，在 PTY 中运行；保存的密码通过 `SSH_ASKPASS` 提供 |
| Telnet | 自研 IAC / NAWS 协商 |
| 串口 | `serialport` 4.x |
| 配置与凭据 | JSON 配置（向后兼容旧版 `seedPalette` 字段）；Linux 优先 `secret-tool`，Windows 直接调用 Win32 `CryptProtectData` / `CryptUnprotectData`（无子进程闪窗） |
| SSH 私钥 | 会话对话框用 NSH `file_dialog()` 选择文件；连接时复制到 `<配置目录>/keys/vxkey-<pid>-…/`（Unix 0700/0600，Windows 用 `SetNamedSecurityInfoW` 设置仅当前用户的受保护 DACL），以副本调用 `ssh -i`，会话结束删除，启动时清理崩溃残留；保存的会话仍记录原始路径 |
| 字体 | 内置 JetBrains Mono NL（SIL OFL） |

## 平台与依赖

- **Linux**：Native Shell 的 Linux 后端使用 GTK 4，要求 **GTK 4.14+**，即 Ubuntu 24.04+、Debian 13+、Fedora 40+。软件包声明 `libgtk-4-1 (>= 4.14)`（deb）和 `gtk4 >= 4.14`（rpm）。不依赖 WebKitGTK。
- **Windows**：x86_64，MSVC 工具链；Native Shell 的 Windows 后端使用 Win32 / Direct2D / DirectWrite。时间查询使用 `GetLocalTime`，DPAPI 凭据读写使用原生 `crypt32.dll`，其余辅助子进程均设置 `CREATE_NO_WINDOW`。
