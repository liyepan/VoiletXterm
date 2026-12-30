# VoiletXterm

基于 **Rust + Native Shell 0.11.1** 构建的原生跨平台终端工作台，采用 Native Shell 原生桌面 UI 风格，支持 **SSH / Telnet / 串口** 连接。v3.0.0 起不再依赖 JVM、Kotlin 或 Compose。

![VoiletXterm 3.2.3](docs/screenshot.png)

## 核心特性

- **原生界面**：Rust 编写，UI 基于 Native Shell 0.11.1（Linux 上基于 GTK 4 渲染，Windows 上基于 Win32 / Direct2D / DirectWrite），不使用 WebView，也不依赖 WebKitGTK。采用 `nsh-base` 控件与主题令牌，搭配 Lucide 线性图标（ISC 许可），支持 4 种外观模式（跟随系统 / 按时间自动 / 浅色 / 深色），中文界面。
- **终端内核**：使用 `alacritty_terminal`，兼容 `xterm-256color` 与 `ncurses` 全屏应用（如 `nano`）、256 色与真彩色、备用屏、回滚、CJK 宽字符、鼠标报告、中键粘贴与选中自动复制。
- **三种连接方式**：
  - **SSH**：内置纯 Rust SSH 客户端（`russh`），不依赖系统 `ssh` 或 `SSH_ASKPASS`。支持密码、键盘交互与私钥认证（OpenSSH、PEM、PuTTY `.ppk`，含带密码短语的加密私钥），进程内直接读取私钥文件（不受文件权限过宽影响，也不生成临时副本），兼容 `~/.ssh/config`、`ProxyJump` 与 `~/.ssh/known_hosts`（首次连接询问确认，密钥变更时给出明显警告并允许选择替换或拒绝）；会话对话框通过原生文件选择框选取私钥。
  - **Telnet**：内置 IAC 协商与 NAWS 窗口尺寸同步。
  - **串口**：扫描串口，配置波特率、数据位、校验、停止位、流控与本地回显。
- **效率功能**：多标签、左右分屏（`Ctrl+Shift+D`）、标签内搜索（`Ctrl+Shift+F`）、复制 / 粘贴按钮（`Ctrl+Shift+C/V`）、内置 `JetBrains Mono NL` 字体与 `Ctrl+滚轮` / `Ctrl+=/-/0` 缩放、可折叠的左侧会话管理栏。

## 系统要求

- **Linux**：需要 **GTK 4.14 或更新版本**，即 Ubuntu 24.04+、Debian 13+、Fedora 40+。提供 x86_64 与 aarch64 的 `.deb` / `.rpm`。
- **Windows**：Windows 10/11 x86_64，提供 NSIS 安装包与便携版 ZIP（原生 Win32 凭据加密与时间接口，启动无命令行闪窗，可执行文件内嵌应用图标）。

## 命令行用法

```bash
voiletxterm                                 # 启动工作台
voiletxterm user@host:2222                  # 直接连接 SSH
voiletxterm telnet://router.local:23        # 直接连接 Telnet
voiletxterm serial:/dev/ttyUSB0@115200      # 直接打开串口
voiletxterm --theme dark                    # 覆盖主题模式 (system|auto|light|dark)
voiletxterm --version                       # 查看版本
voiletxterm --help                          # 查看帮助
```

## 本地构建与测试

需要 Rust stable（edition 2024）。Linux 上还需要 `libgtk-4-dev`、`clang` 和 `pkg-config`。

```bash
cargo test                                  # 运行全部测试（含真实 GNU nano 端到端测试）
cargo build --release                       # 构建 target/release/voiletxterm
./packaging/stage-linux.sh build/stage      # 组装 Linux 安装目录
./packaging/build-deb.sh build/stage 3.2.3 amd64 dist
./packaging/build-rpm.sh build/stage 3.2.3 x86_64 dist
```

## 第三方许可

- **JetBrains Mono NL**：SIL Open Font License 1.1（`resources/fonts/OFL.txt`）
- **Lucide Icons**：ISC License（`resources/icons/LUCIDE_LICENSE.txt`）
