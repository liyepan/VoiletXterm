# VoiletXterm

基于 **Kotlin + JetBrains Compose Multiplatform Desktop** 与官方 **Google Material Design 3（Material You）** 构建的跨平台终端工作台，支持 **SSH / Telnet / 串口** 连接。

## 核心特性

- **正统 Material Design 3（Material You）**：使用官方 `org.jetbrains.compose.material3`，支持 4 套 Material You 种子色（紫罗兰 / 深海蓝 / 翡翠青 / 玫瑰金）与 4 种主题模式（跟随系统 / 按时间自动 / 浅色 / 深色），完整的水波纹、焦点、键盘导航与中文输入法支持。
- **纯 Compose Canvas 终端画布**：采用 JetBrains 官方 **JediTerm（`jediterm-core`，IntelliJ IDEA / CLion 同款引擎）** 终端内核，完整兼容 `xterm-256color` 与 `ncurses` 全屏应用（`nano`/`vim`/`htop`/`less`/`tmux`/`mc`）、256 色与真彩色、备用屏、5000+ 行回滚、CJK 宽字符与中文 IME、xterm 鼠标报告（按住 `Shift` 临时划词）、中键粘贴与自动复制。无 SwingPanel 层叠遮挡问题。
- **三种连接方式**：
  - **SSH**：通过 JetBrains `pty4j` 在真实 PTY / ConPTY 上调用系统 `ssh`，完整兼容 `~/.ssh/config`、私钥、`ProxyJump`、2FA，并支持通过系统钥匙串（Linux `secret-tool` / Windows DPAPI + 0600 AES-256-GCM 本地兜底）配合 `SSH_ASKPASS` 保存密码。
  - **Telnet**：内置 RFC 854 IAC 协商（`ECHO` / `SGA` / `TTYPE` / `NAWS` 窗口尺寸同步）。
  - **串口**：基于 `jSerialComm` 支持在线扫描串口、完整波特率/数据位/校验/停止位/流控与本地回显配置。
- **效率功能**：多标签（同步 OSC 标题、断线按 `r` 或点击重连）、**左右分屏**（`Ctrl+Shift+D`）、**标签内搜索**（`Ctrl+Shift+F`）、内置 `JetBrains Mono NL` 字体与 `Ctrl+滚轮` / `Ctrl++/-/0` 实时缩放、可拖动折叠的左侧会话管理栏。
- **高兼容性打包**：Linux `.deb` / `.rpm`（x86_64 & ARM64）自带 `jlink` 裁剪版 Eclipse Temurin JRE 与 POSIX Shell 启动器，**无 `GLIBC_2.39` 依赖**，可直接在 Debian 12、Ubuntu 22.04/24.04、Fedora 等发行版上运行；Windows x86_64 提供 NSIS 安装包与便携版 ZIP。

## 命令行用法

```bash
voiletxterm                                 # 启动工作台
voiletxterm user@host:2222                  # 直接连接 SSH
voiletxterm telnet://router.local:23        # 直接连接 Telnet
voiletxterm serial:/dev/ttyUSB0@115200      # 直接打开串口
voiletxterm --theme dark                    # 覆盖主题模式 (system|auto|light|dark)
voiletxterm --version                       # 查看版本
```

## 本地构建与测试

需要 JDK 17+：

```bash
./gradlew test                              # 运行全部单元测试
./gradlew run                               # 启动桌面应用
./packaging/stage-linux.sh build/stage      # 组装 Linux 自包含运行目录并校验 glibc
./packaging/build-deb.sh build/stage 2.1.0 amd64 dist
./packaging/build-rpm.sh build/stage 2.1.0 x86_64 dist
```
