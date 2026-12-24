# VoiletXterm

> 轻量、现代的跨平台 SSH / Telnet / 串口终端工作台。基于 **Rust + GPUI 0.3** 全 GPU 加速渲染，单文件原生二进制，无 Qt / WebView 依赖。

## 特性

**终端引擎（`alacritty_terminal` + GPUI 自绘 GPU 画布）**
- 完整 VT100/xterm 转义序列：CSI / OSC / DCS、256 色与真彩色、滚动区、备用屏（`vim` / `htop` / `less`）、5000 行回滚
- CJK 宽字符、粗体 / 斜体 / 下划线 / 删除线 / 反色、原生中文输入法（IME 候选框跟随光标）
- 鼠标选区（拖动 / 双击选词 / 三击选行）、中键粘贴、可选选中自动复制
- 完整键位编码：方向键（含 DECCKM）、F1–F12、Home/End、`Ctrl+字母`、`Alt` 前缀、xterm 修饰符
- **标签内搜索**（`Ctrl+Shift+F`，高亮所有匹配项并支持上下跳转）与**左右分屏**（`Ctrl+Shift+D`）

**三种连接后端**

| 类型 | 实现 | 说明 |
| --- | --- | --- |
| **SSH** | 系统 `ssh` + `portable-pty`（POSIX `forkpty` / Windows ConPTY） | 原生兼容 `~/.ssh/config`、密钥、agent、`ProxyJump`、known_hosts、二次验证；支持系统钥匙串保存密码并通过 `SSH_ASKPASS` 自动登录 |
| **Telnet** | 内置 RFC 854 IAC 状态机 | 自动协商 `WILL/DO/SGA/ECHO/TTYPE`，支持 `NAWS` 窗口尺寸同步 |
| **串口** | `serialport` 原生实现 | 实时扫描可用串口，支持波特率 / 数据位 / 校验 / 停止位 / 流控 / 本地回显 |

**界面与体验**
- 左侧可拖动、可折叠并记住宽度的会话侧边栏，支持筛选、双击连接、新建 / 编辑 / 删除
- 多标签会话，标题跟随远端 `OSC 0/2`；连接断开后标 `(已断开)`，在终端内按 `r` 直接沿用原配置与已保存密码重连
- **Google Material Design 3 (Material You) 界面**：完整 MD3 色阶层级、胶囊按钮、分段控件、原生拨动开关与 4 套可实时切换的 Material You 主题色（紫罗兰 / 深海蓝 / 翡翠青 / 玫瑰金），搭配四种明暗模式（跟随系统 / 按时间自动 / 浅色 / 深色）；终端画布始终保持深色高对比护眼配色
- **内置 JetBrains Mono NL 字体**（SIL OFL 1.1），直接编译进单二进制，三平台外观一致；支持 `Ctrl+滚轮` / `Ctrl++` / `Ctrl+-` / `Ctrl+0` 实时缩放字号
- 所有应用快捷键均带 `Shift`，绝不抢占终端 `Ctrl+C` / `Ctrl+D` / `Ctrl+W` / `Ctrl+R`

## 命令行直达

```bash
voiletxterm                              # 打开工作台
voiletxterm root@10.0.0.5:2222           # 直接 SSH
voiletxterm telnet://192.168.1.1:23      # 直接 Telnet
voiletxterm serial:/dev/ttyUSB0@115200   # 直接串口
voiletxterm --theme dark                 # 指定主题 (system|auto|light|dark)
```

## 快捷键

| 快捷键 | 作用 |
| --- | --- |
| `Ctrl+Shift+N` | 新建会话 |
| `Ctrl+Shift+W` | 关闭当前标签 |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | 复制 / 粘贴 |
| `Ctrl+Shift+F` | 标签内搜索 |
| `Ctrl+Shift+D` | 切换左右分屏 |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | 放大 / 缩小 / 重置终端字号 |
| `r`（断线时） | 重连当前会话 |

## 从源码构建

需要最新稳定版 Rust 工具链（Edition 2024）。

### Linux (Debian / Ubuntu)

```bash
sudo apt-get install -y build-essential pkg-config \
  libvulkan-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libx11-dev libfontconfig-dev libfreetype-dev libudev-dev libssl-dev \
  libdbus-1-dev libasound2-dev

cargo test
cargo build --release
./target/release/voiletxterm
```

串口权限：`sudo usermod -aG dialout $USER`。

### Windows (x86_64 MSVC)

```powershell
cargo build --release --target x86_64-pc-windows-msvc
```

## 打包与发布

主仓库托管在 Gitea，通过 Push Mirror 同步到 GitHub 后自动触发 GitHub Actions 编译并发布：
- **Linux x86_64**：`.deb` (`amd64`) + `.rpm` (`x86_64`)
- **Linux ARM64**：`.deb` (`arm64`) + `.rpm` (`aarch64`)
- **Windows x86_64**：NSIS 安装包 + 便携 `.zip`
