use crate::session::serial::list_serial_ports;
use crate::storage::credentials::CredentialStore;
use crate::storage::sessions::{generate_id, SessionSpec, SessionType};
use crate::ui::text_input::TextInput;
use crate::ui::theme::UiPalette;
use gpui::{
    div, prelude::*, px, Context, Entity, EventEmitter, MouseButton, SharedString, Window,
};

#[derive(Debug, Clone)]
pub enum SessionDialogEvent {
    ConnectOnly(SessionSpec),
    SaveOnly(SessionSpec),
    SaveAndConnect(SessionSpec),
    Cancel,
}

pub struct SessionDialog {
    editing_id: Option<String>,
    session_type: SessionType,
    palette: UiPalette,
    error_msg: Option<String>,

    // Common
    name_input: Entity<TextInput>,

    // SSH / Telnet
    host_input: Entity<TextInput>,
    port_input: Entity<TextInput>,
    user_input: Entity<TextInput>,
    password_input: Entity<TextInput>,
    save_password: bool,
    key_file_input: Entity<TextInput>,
    jump_host_input: Entity<TextInput>,
    remote_cmd_input: Entity<TextInput>,
    extra_opts_input: Entity<TextInput>,

    // Serial
    serial_port_input: Entity<TextInput>,
    detected_ports: Vec<String>,
    baud_rate_input: Entity<TextInput>,
    data_bits: u8,
    stop_bits: u8,
    parity: String,
    flow_control: String,
    local_echo: bool,
}

impl EventEmitter<SessionDialogEvent> for SessionDialog {}

impl SessionDialog {
    pub fn new(existing: Option<SessionSpec>, palette: UiPalette, cx: &mut Context<Self>) -> Self {
        let editing_id = existing.as_ref().map(|s| s.id.clone());
        let mut spec = existing.unwrap_or_default();
        if spec.save_password && spec.password.is_empty() {
            if let Some(pw) = CredentialStore::load(&spec.credential_key()) {
                spec.password = pw;
            }
        }
        let detected_ports = list_serial_ports();
        let default_serial = if spec.serial_port.is_empty() {
            detected_ports.first().cloned().unwrap_or_default()
        } else {
            spec.serial_port.clone()
        };

        let name_input = cx.new(|cx| TextInput::new("可选，留空自动命名", &spec.name, false, palette, cx));
        let host_input = cx.new(|cx| TextInput::new("例如 192.168.1.10 或 host.example.com", &spec.host, false, palette, cx));
        let port_input = cx.new(|cx| TextInput::new("22", spec.port.to_string(), false, palette, cx));
        let user_input = cx.new(|cx| TextInput::new("root", &spec.user, false, palette, cx));
        let password_input = cx.new(|cx| TextInput::new("可选（留空使用密钥或交互输入）", &spec.password, true, palette, cx));
        let key_file_input = cx.new(|cx| TextInput::new("例如 ~/.ssh/id_ed25519", &spec.key_file, false, palette, cx));
        let jump_host_input = cx.new(|cx| TextInput::new("例如 bastion@jump.example.com", &spec.jump_host, false, palette, cx));
        let remote_cmd_input = cx.new(|cx| TextInput::new("可选，登录后执行的命令", &spec.remote_command, false, palette, cx));
        let extra_opts_input = cx.new(|cx| TextInput::new("例如 -o StrictHostKeyChecking=no", spec.extra_options.join(" "), false, palette, cx));

        let serial_port_input = cx.new(|cx| TextInput::new("/dev/ttyUSB0 或 COM3", default_serial, false, palette, cx));
        let baud_rate_input = cx.new(|cx| TextInput::new("115200", spec.baud_rate.to_string(), false, palette, cx));

        Self {
            editing_id,
            session_type: spec.session_type,
            palette,
            error_msg: None,
            name_input,
            host_input,
            port_input,
            user_input,
            password_input,
            save_password: spec.save_password,
            key_file_input,
            jump_host_input,
            remote_cmd_input,
            extra_opts_input,
            serial_port_input,
            detected_ports,
            baud_rate_input,
            data_bits: spec.data_bits,
            stop_bits: spec.stop_bits,
            parity: spec.parity,
            flow_control: spec.flow_control,
            local_echo: spec.local_echo,
        }
    }

    pub fn set_type(&mut self, ty: SessionType, cx: &mut Context<Self>) {
        self.session_type = ty;
        let current_port = self.port_input.read(cx).value().trim().to_string();
        if ty == SessionType::Telnet && (current_port.is_empty() || current_port == "22") {
            self.port_input.update(cx, |inp, cx| inp.set_value("23", cx));
        } else if ty == SessionType::Ssh && (current_port.is_empty() || current_port == "23") {
            self.port_input.update(cx, |inp, cx| inp.set_value("22", cx));
        }
        if ty == SessionType::Serial {
            self.detected_ports = list_serial_ports();
        }
        self.error_msg = None;
        cx.notify();
    }

    fn build_spec(&self, cx: &Context<Self>) -> Result<SessionSpec, String> {
        let port_default = if self.session_type == SessionType::Telnet { 23 } else { 22 };
        let port = self
            .port_input
            .read(cx)
            .value()
            .trim()
            .parse::<u16>()
            .unwrap_or(port_default);
        let baud_rate = self
            .baud_rate_input
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .unwrap_or(115_200);
        let extra_options = self
            .extra_opts_input
            .read(cx)
            .value()
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();

        let spec = SessionSpec {
            id: self.editing_id.clone().unwrap_or_else(generate_id),
            session_type: self.session_type,
            name: self.name_input.read(cx).value().trim().to_string(),
            host: self.host_input.read(cx).value().trim().to_string(),
            port,
            user: self.user_input.read(cx).value().trim().to_string(),
            key_file: self.key_file_input.read(cx).value().trim().to_string(),
            jump_host: self.jump_host_input.read(cx).value().trim().to_string(),
            remote_command: self.remote_cmd_input.read(cx).value().trim().to_string(),
            extra_options,
            password: self.password_input.read(cx).value().to_string(),
            save_password: self.save_password,
            serial_port: self.serial_port_input.read(cx).value().trim().to_string(),
            baud_rate,
            data_bits: self.data_bits,
            stop_bits: self.stop_bits,
            parity: self.parity.clone(),
            flow_control: self.flow_control.clone(),
            local_echo: self.local_echo,
        };

        if !spec.is_valid() {
            return Err(match spec.session_type {
                SessionType::Serial => "请填写有效的串口设备路径和波特率".to_string(),
                _ => "请填写主机地址和有效端口".to_string(),
            });
        }
        Ok(spec)
    }

    fn field_row(label: &'static str, input: impl IntoElement, p: UiPalette) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .w(px(92.0))
                    .text_size(px(12.5))
                    .text_color(p.text_secondary)
                    .child(label),
            )
            .child(div().flex_1().child(input))
    }
}

impl Render for SessionDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let title = if self.editing_id.is_some() {
            "编辑会话"
        } else {
            "新建会话"
        };

        let type_tabs = [SessionType::Ssh, SessionType::Telnet, SessionType::Serial];

        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(p.modal_backdrop)
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .child(
                div()
                    .w(px(520.0))
                    .max_w(px(560.0))
                    .rounded(px(12.0))
                    .bg(p.panel_bg)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .p(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(5.0))
                                    .text_color(p.text_muted)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.panel_hover))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|_, _, _, cx| {
                                            cx.emit(SessionDialogEvent::Cancel);
                                        }),
                                    )
                                    .child("✕"),
                            ),
                    )
                    // Protocol tabs
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .p(px(4.0))
                            .rounded(px(8.0))
                            .bg(p.window_bg)
                            .children(type_tabs.into_iter().map(|ty| {
                                let active = self.session_type == ty;
                                div()
                                    .flex_1()
                                    .py(px(6.0))
                                    .rounded(px(6.0))
                                    .flex()
                                    .justify_center()
                                    .text_size(px(13.0))
                                    .font_weight(if active {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::MEDIUM
                                    })
                                    .bg(if active { p.accent } else { gpui::transparent_black() })
                                    .text_color(if active { p.accent_fg } else { p.text_secondary })
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.set_type(ty, cx);
                                        }),
                                    )
                                    .child(ty.label())
                            })),
                    )
                    // Common name field
                    .child(Self::field_row("会话名称", self.name_input.clone(), p))
                    // SSH fields
                    .when(self.session_type == SessionType::Ssh, |el| {
                        el.child(
                            div()
                                .flex()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .child(Self::field_row("主机地址", self.host_input.clone(), p)),
                                )
                                .child(
                                    div()
                                        .w(px(130.0))
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .text_color(p.text_secondary)
                                                .child("端口"),
                                        )
                                        .child(div().flex_1().child(self.port_input.clone())),
                                ),
                        )
                        .child(Self::field_row("用户名", self.user_input.clone(), p))
                        .child(Self::field_row("密码", self.password_input.clone(), p))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .pl(px(102.0))
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.save_password = !this.save_password;
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .w(px(16.0))
                                        .h(px(16.0))
                                        .rounded(px(4.0))
                                        .border_1()
                                        .border_color(if self.save_password { p.accent } else { p.border })
                                        .bg(if self.save_password { p.accent } else { p.input_bg })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(11.0))
                                        .text_color(p.accent_fg)
                                        .child(if self.save_password { "✓" } else { "" }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(p.text_secondary)
                                        .child("将密码保存到系统钥匙串（SSH_ASKPASS 自动登录）"),
                                ),
                        )
                        .child(Self::field_row("私钥文件", self.key_file_input.clone(), p))
                        .child(Self::field_row("跳板机 (-J)", self.jump_host_input.clone(), p))
                        .child(Self::field_row("远端命令", self.remote_cmd_input.clone(), p))
                        .child(Self::field_row("附加参数", self.extra_opts_input.clone(), p))
                    })
                    // Telnet fields
                    .when(self.session_type == SessionType::Telnet, |el| {
                        el.child(Self::field_row("主机地址", self.host_input.clone(), p))
                            .child(Self::field_row("端口", self.port_input.clone(), p))
                    })
                    // Serial fields
                    .when(self.session_type == SessionType::Serial, |el| {
                        let ports = self.detected_ports.clone();
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().flex_1().child(Self::field_row(
                                    "串口设备",
                                    self.serial_port_input.clone(),
                                    p,
                                )))
                                .child(
                                    div()
                                        .px(px(10.0))
                                        .h(px(32.0))
                                        .rounded(px(6.0))
                                        .bg(p.panel_hover)
                                        .flex()
                                        .items_center()
                                        .text_size(px(12.0))
                                        .text_color(p.text_primary)
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.detected_ports = list_serial_ports();
                                                cx.notify();
                                            }),
                                        )
                                        .child("扫描"),
                                ),
                        )
                        .when(!ports.is_empty(), |el| {
                            el.child(
                                div()
                                    .pl(px(102.0))
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(6.0))
                                    .children(ports.into_iter().map(|port_name| {
                                        let pn = port_name.clone();
                                        div()
                                            .px(px(8.0))
                                            .py(px(3.0))
                                            .rounded(px(4.0))
                                            .bg(p.window_bg)
                                            .border_1()
                                            .border_color(p.border)
                                            .text_size(px(11.5))
                                            .text_color(p.text_secondary)
                                            .cursor_pointer()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.serial_port_input.update(cx, |inp, cx| {
                                                        inp.set_value(pn.clone(), cx);
                                                    });
                                                }),
                                            )
                                            .child(port_name)
                                    })),
                            )
                        })
                        .child(Self::field_row("波特率", self.baud_rate_input.clone(), p))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .pl(px(102.0))
                                .children([9600u32, 19200, 38400, 57600, 115200, 921600].into_iter().map(|b| {
                                    div()
                                        .px(px(7.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(p.window_bg)
                                        .border_1()
                                        .border_color(p.border)
                                        .text_size(px(11.0))
                                        .text_color(p.text_secondary)
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                this.baud_rate_input.update(cx, |inp, cx| {
                                                    inp.set_value(b.to_string(), cx);
                                                });
                                            }),
                                        )
                                        .child(b.to_string())
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .pl(px(102.0))
                                .text_size(px(12.0))
                                .text_color(p.text_secondary)
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(5.0))
                                        .bg(p.window_bg)
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.data_bits = match this.data_bits {
                                                    8 => 7,
                                                    7 => 6,
                                                    6 => 5,
                                                    _ => 8,
                                                };
                                                cx.notify();
                                            }),
                                        )
                                        .child(format!("数据位: {}", self.data_bits)),
                                )
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(5.0))
                                        .bg(p.window_bg)
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.parity = match this.parity.as_str() {
                                                    "none" => "odd".into(),
                                                    "odd" => "even".into(),
                                                    _ => "none".into(),
                                                };
                                                cx.notify();
                                            }),
                                        )
                                        .child(format!("校验: {}", self.parity)),
                                )
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(5.0))
                                        .bg(p.window_bg)
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.stop_bits = if this.stop_bits == 1 { 2 } else { 1 };
                                                cx.notify();
                                            }),
                                        )
                                        .child(format!("停止位: {}", self.stop_bits)),
                                )
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(5.0))
                                        .bg(p.window_bg)
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.flow_control = match this.flow_control.as_str() {
                                                    "none" => "software".into(),
                                                    "software" => "hardware".into(),
                                                    _ => "none".into(),
                                                };
                                                cx.notify();
                                            }),
                                        )
                                        .child(format!("流控: {}", self.flow_control)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .pl(px(102.0))
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.local_echo = !this.local_echo;
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .w(px(16.0))
                                        .h(px(16.0))
                                        .rounded(px(4.0))
                                        .border_1()
                                        .border_color(if self.local_echo { p.accent } else { p.border })
                                        .bg(if self.local_echo { p.accent } else { p.input_bg })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(11.0))
                                        .text_color(p.accent_fg)
                                        .child(if self.local_echo { "✓" } else { "" }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(p.text_secondary)
                                        .child("本地回显 (Local Echo)"),
                                ),
                        )
                    })
                    .when_some(self.error_msg.clone(), |el, msg| {
                        el.child(
                            div()
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(p.danger_bg)
                                .text_size(px(12.0))
                                .text_color(p.danger)
                                .child(SharedString::from(msg)),
                        )
                    })
                    // Footer buttons
                    .child(
                        div()
                            .pt(px(6.0))
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .px(px(14.0))
                                    .py(px(7.0))
                                    .rounded(px(6.0))
                                    .bg(p.panel_hover)
                                    .text_size(px(13.0))
                                    .text_color(p.text_primary)
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|_, _, _, cx| {
                                            cx.emit(SessionDialogEvent::Cancel);
                                        }),
                                    )
                                    .child("取消"),
                            )
                            .child(
                                div()
                                    .px(px(14.0))
                                    .py(px(7.0))
                                    .rounded(px(6.0))
                                    .bg(p.panel_hover)
                                    .text_size(px(13.0))
                                    .text_color(p.text_primary)
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| match this.build_spec(cx) {
                                            Ok(spec) => cx.emit(SessionDialogEvent::ConnectOnly(spec)),
                                            Err(e) => {
                                                this.error_msg = Some(e);
                                                cx.notify();
                                            }
                                        }),
                                    )
                                    .child("直接连接"),
                            )
                            .child(
                                div()
                                    .px(px(14.0))
                                    .py(px(7.0))
                                    .rounded(px(6.0))
                                    .bg(p.panel_hover)
                                    .text_size(px(13.0))
                                    .text_color(p.text_primary)
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| match this.build_spec(cx) {
                                            Ok(spec) => cx.emit(SessionDialogEvent::SaveOnly(spec)),
                                            Err(e) => {
                                                this.error_msg = Some(e);
                                                cx.notify();
                                            }
                                        }),
                                    )
                                    .child("仅保存"),
                            )
                            .child(
                                div()
                                    .px(px(16.0))
                                    .py(px(7.0))
                                    .rounded(px(6.0))
                                    .bg(p.accent)
                                    .hover(|s| s.bg(p.accent_hover))
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(p.accent_fg)
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| match this.build_spec(cx) {
                                            Ok(spec) => {
                                                cx.emit(SessionDialogEvent::SaveAndConnect(spec))
                                            }
                                            Err(e) => {
                                                this.error_msg = Some(e);
                                                cx.notify();
                                            }
                                        }),
                                    )
                                    .child("保存并连接"),
                            ),
                    ),
            )
    }
}
