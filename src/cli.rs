use crate::storage::config::ThemeMode;
use crate::storage::sessions::{SessionSpec, SessionType};

#[derive(Debug, Default)]
pub struct CliArgs {
    pub theme_override: Option<ThemeMode>,
    pub initial_targets: Vec<SessionSpec>,
    pub show_help: bool,
    pub show_version: bool,
}

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> CliArgs {
    let mut out = CliArgs::default();
    let mut iter = args.into_iter().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => out.show_help = true,
            "-V" | "--version" => out.show_version = true,
            "--theme" => {
                if let Some(val) = iter.next() {
                    out.theme_override = ThemeMode::from_cli(&val);
                }
            }
            s if s.starts_with("--theme=") => {
                out.theme_override = ThemeMode::from_cli(&s["--theme=".len()..]);
            }
            s if s.starts_with('-') => {
                // Ignore unknown flags gracefully (e.g. desktop launcher args)
            }
            target => {
                if let Some(spec) = parse_target(target) {
                    out.initial_targets.push(spec);
                }
            }
        }
    }
    out
}

/// Accepts "user@host:port", "host:port", "telnet://host:port", or "serial:/dev/ttyUSB0@115200".
pub fn parse_target(target: &str) -> Option<SessionSpec> {
    let target = target.trim();
    if target.is_empty() {
        return None;
    }

    let mut spec = SessionSpec::default();
    if let Some(rest) = target.strip_prefix("telnet://") {
        spec.session_type = SessionType::Telnet;
        spec.port = 23;
        if let Some((host, port_str)) = rest.rsplit_once(':') {
            if let Ok(port) = port_str.parse::<u16>() {
                spec.host = host.to_string();
                spec.port = port;
            } else {
                spec.host = rest.to_string();
            }
        } else {
            spec.host = rest.to_string();
        }
    } else if let Some(rest) = target.strip_prefix("serial:") {
        spec.session_type = SessionType::Serial;
        spec.baud_rate = 115_200;
        if let Some((port, baud_str)) = rest.rsplit_once('@') {
            spec.serial_port = port.to_string();
            if let Ok(baud) = baud_str.parse::<u32>() {
                spec.baud_rate = baud;
            }
        } else {
            spec.serial_port = rest.to_string();
        }
    } else {
        spec.session_type = SessionType::Ssh;
        spec.port = 22;
        let mut rest = target.strip_prefix("ssh://").unwrap_or(target);
        if let Some((user, after_at)) = rest.split_once('@') {
            spec.user = user.to_string();
            rest = after_at;
        }
        if rest.matches(':').count() == 1 {
            if let Some((host, port_str)) = rest.rsplit_once(':') {
                if let Ok(port) = port_str.parse::<u16>() {
                    spec.host = host.to_string();
                    spec.port = port;
                } else {
                    spec.host = rest.to_string();
                }
            }
        } else {
            spec.host = rest.trim_matches(|c| c == '[' || c == ']').to_string();
        }
    }

    if spec.host.is_empty() && spec.serial_port.is_empty() {
        return None;
    }
    if spec.host.contains(' ')
        || spec.host.contains('\'')
        || spec.host.contains('"')
        || spec.serial_port.contains(' ')
    {
        return None;
    }
    spec.name = spec.display_name();
    Some(spec)
}

pub fn print_help() {
    println!(
        "VoiletXterm {} - Lightweight SSH / Telnet / Serial terminal (Rust + GPUI)

USAGE:
    voiletxterm [OPTIONS] [TARGET...]

TARGETS:
    user@host[:port]                 Open SSH session
    telnet://host[:port]             Open Telnet session
    serial:/dev/ttyUSB0[@115200]     Open Serial session

OPTIONS:
    --theme <system|auto|light|dark> Override UI theme mode
    -V, --version                    Print version
    -h, --help                       Print this help message",
        env!("CARGO_PKG_VERSION")
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ssh_targets() {
        let s = parse_target("root@10.0.0.5:2222").unwrap();
        assert_eq!(s.session_type, SessionType::Ssh);
        assert_eq!(s.user, "root");
        assert_eq!(s.host, "10.0.0.5");
        assert_eq!(s.port, 2222);

        let s2 = parse_target("server.example.com").unwrap();
        assert_eq!(s2.session_type, SessionType::Ssh);
        assert_eq!(s2.user, "");
        assert_eq!(s2.host, "server.example.com");
        assert_eq!(s2.port, 22);
    }

    #[test]
    fn parse_telnet_and_serial() {
        let t = parse_target("telnet://192.168.1.1:2323").unwrap();
        assert_eq!(t.session_type, SessionType::Telnet);
        assert_eq!(t.host, "192.168.1.1");
        assert_eq!(t.port, 2323);

        let ser = parse_target("serial:/dev/ttyUSB0@9600").unwrap();
        assert_eq!(ser.session_type, SessionType::Serial);
        assert_eq!(ser.serial_port, "/dev/ttyUSB0");
        assert_eq!(ser.baud_rate, 9600);
    }

    #[test]
    fn rejects_askpass_prompt() {
        assert!(parse_target("root@10.0.0.5's password: ").is_none());
    }
}
