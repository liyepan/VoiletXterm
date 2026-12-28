//! Command line parsing, compatible with v2.x.
use crate::model::{AppConfig, Protocol, SessionProfile, ThemeMode, APP_NAME, VERSION};

#[derive(Debug, Clone, PartialEq)]
pub enum CliAction {
    PrintAndExit { text: String, exit_code: i32 },
    AskPass,
    LaunchUi { theme_override: Option<ThemeMode>, initial_sessions: Vec<SessionProfile> },
}

pub fn help_text() -> String {
    format!(
        "{APP_NAME} {VERSION} — Native Shell 原生终端工作台

用法:
  voiletxterm [选项] [目标...]

选项:
  -v, --version              显示版本号并退出
  -h, --help                 显示帮助信息并退出
  --theme <mode>             覆盖主题模式: system | auto | light | dark

目标格式:
  user@host[:port]           直接发起 SSH 连接
  ssh://[user@]host[:port]   直接发起 SSH 连接
  telnet://host[:port]       直接发起 Telnet 连接
  serial:<port>[@baud]       直接打开串口连接 (例: serial:/dev/ttyUSB0@115200)"
    )
}

pub fn parse(args: &[String]) -> CliAction {
    let mut theme_override = None;
    let mut sessions = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--askpass" => return CliAction::AskPass,
            "-v" | "--version" => return CliAction::PrintAndExit { text: format!("{APP_NAME} {VERSION}"), exit_code: 0 },
            "-h" | "--help" => return CliAction::PrintAndExit { text: help_text(), exit_code: 0 },
            "--theme" => {
                let Some(value) = args.get(i + 1) else {
                    return CliAction::PrintAndExit { text: "错误: --theme 需要参数 (system|auto|light|dark)".into(), exit_code: 2 };
                };
                match ThemeMode::parse(value) {
                    Some(m) => theme_override = Some(m),
                    None => return CliAction::PrintAndExit { text: format!("错误: 未知主题模式 '{value}' (可选: system|auto|light|dark)"), exit_code: 2 },
                }
                i += 1;
            }
            _ => {
                if let Some(value) = arg.strip_prefix("--theme=") {
                    match ThemeMode::parse(value) {
                        Some(m) => theme_override = Some(m),
                        None => return CliAction::PrintAndExit { text: format!("错误: 未知主题模式 '{value}'"), exit_code: 2 },
                    }
                } else if !arg.starts_with('-') {
                    match parse_target_uri(arg) {
                        Some(s) => sessions.push(s),
                        None => return CliAction::PrintAndExit { text: format!("错误: 无法解析目标 '{arg}'"), exit_code: 2 },
                    }
                }
            }
        }
        i += 1;
    }
    let _ = AppConfig::default();
    CliAction::LaunchUi { theme_override, initial_sessions: sessions }
}

pub fn parse_target_uri(raw: &str) -> Option<SessionProfile> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if lower.starts_with("serial:") {
        let rest = trimmed[7..].strip_prefix("//").unwrap_or(&trimmed[7..]);
        if rest.trim().is_empty() {
            return None;
        }
        let mut parts = rest.splitn(2, '@');
        let port_name = parts.next().unwrap_or("").trim().to_string();
        if port_name.is_empty() {
            return None;
        }
        let baud = parts.next().map(|b| b.trim().parse::<i32>().unwrap_or(115200)).unwrap_or(115200);
        return Some(SessionProfile {
            name: format!("{port_name}@{baud}"),
            protocol: Protocol::SERIAL,
            serial_port: port_name,
            baud_rate: baud,
            ..Default::default()
        });
    }
    if lower.starts_with("telnet://") {
        let rest = trimmed[9..].trim().trim_end_matches('/');
        if rest.is_empty() {
            return None;
        }
        let (host, port) = split_host_port(rest, 23)?;
        return Some(SessionProfile {
            name: format!("telnet://{host}{}", if port != 23 { format!(":{port}") } else { String::new() }),
            protocol: Protocol::TELNET,
            host,
            port,
            ..Default::default()
        });
    }
    let ssh_rest = if lower.starts_with("ssh://") { trimmed[6..].trim().trim_end_matches('/') } else { trimmed };
    if ssh_rest.is_empty() {
        return None;
    }
    let (user, host_port) = match ssh_rest.rfind('@') {
        Some(at) => (ssh_rest[..at].trim().to_string(), ssh_rest[at + 1..].trim().to_string()),
        None => (String::new(), ssh_rest.to_string()),
    };
    let (host, port) = split_host_port(&host_port, 22)?;
    Some(SessionProfile {
        name: if !user.is_empty() { format!("{user}@{host}") } else { host.clone() },
        protocol: Protocol::SSH,
        host,
        port,
        username: user,
        ..Default::default()
    })
}

fn split_host_port(input: &str, default_port: i32) -> Option<(String, i32)> {
    if input.is_empty() {
        return None;
    }
    if let Some(rest) = input.strip_prefix('[') {
        let close = rest.find(']')?;
        let host = rest[..close].to_string();
        let after = &rest[close + 1..];
        let port = if let Some(p) = after.strip_prefix(':') {
            p.parse::<i32>().ok()?
        } else if after.is_empty() {
            default_port
        } else {
            return None;
        };
        return Some((host, port));
    }
    let colon = input.rfind(':');
    if let Some(c) = colon {
        if c > 0 && input.find(':') == Some(c) {
            let host = input[..c].trim().to_string();
            let port = input[c + 1..].trim().parse::<i32>().ok()?;
            if host.is_empty() || !(1..=65535).contains(&port) {
                return None;
            }
            return Some((host, port));
        }
    }
    Some((input.to_string(), default_port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_targets() {
        let s = parse_target_uri("user@host:22").unwrap();
        assert_eq!((s.protocol, s.username.as_str(), s.host.as_str(), s.port), (Protocol::SSH, "user", "host", 22));
        let s = parse_target_uri("telnet://host:port".replace("port", "2323").as_str()).unwrap();
        assert_eq!((s.protocol, s.host.as_str(), s.port), (Protocol::TELNET, "host", 2323));
        let s = parse_target_uri("serial:/dev/ttyUSB0@115200").unwrap();
        assert_eq!((s.protocol, s.serial_port.as_str(), s.baud_rate), (Protocol::SERIAL, "/dev/ttyUSB0", 115200));
        let s = parse_target_uri("ssh://[::1]:2222").unwrap();
        assert_eq!((s.host.as_str(), s.port), ("::1", 2222));
        assert!(parse_target_uri("host:99999").is_none());
    }

    #[test]
    fn parses_options() {
        let a = parse(&["--version".into()]);
        assert!(matches!(a, CliAction::PrintAndExit { exit_code: 0, .. }));
        let a = parse(&["--askpass".into()]);
        assert_eq!(a, CliAction::AskPass);
        let a = parse(&["--theme".into(), "dark".into(), "root@h".into()]);
        match a {
            CliAction::LaunchUi { theme_override, initial_sessions } => {
                assert_eq!(theme_override, Some(ThemeMode::DARK));
                assert_eq!(initial_sessions.len(), 1);
            }
            _ => panic!(),
        }
        assert!(matches!(parse(&["--theme".into(), "blue".into()]), CliAction::PrintAndExit { exit_code: 2, .. }));
    }
}
