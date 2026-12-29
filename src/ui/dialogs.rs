//! Session create/edit and Settings dialogs styled with NSH's native theme and components.
use std::path::PathBuf;
use std::rc::Rc;

use nsh_base::theme;
use nsh_core::element::IntoElement;
use nsh_core::prelude::*;

use crate::credentials::CredentialStore;
use crate::model::{
    AppConfig, Protocol, SerialFlowControl, SerialParity, SessionProfile, ThemeMode,
};
use crate::transport::list_serial_ports;
use crate::ui::components::{
    ButtonVariant, field_label, section_heading, ui_button, ui_button_with_icon, ui_dialog_backdrop,
    ui_input, ui_option, ui_row_icon_button, ui_switch,
};
use crate::ui::icons::Icon;

pub fn session_dialog(
    initial: Option<SessionProfile>,
    default_protocol: Protocol,
    credentials: CredentialStore,
    on_dismiss: Rc<dyn Fn()>,
    on_save: Rc<dyn Fn(SessionProfile, bool)>,
) -> impl IntoElement {
    let t = theme();
    let is_edit = initial.is_some();
    let init = initial.unwrap_or_else(|| SessionProfile {
        protocol: default_protocol,
        port: if default_protocol == Protocol::TELNET { 23 } else { 22 },
        ..SessionProfile::default()
    });
    let init_id = init.id.clone();
    let existing_pw = if init.has_saved_password {
        credentials.load_password(&init_id).unwrap_or_default()
    } else {
        String::new()
    };

    let protocol = signal(init.protocol);
    let name = signal(init.name.clone());
    let host = signal(init.host.clone());
    let port = signal(init.port.to_string());
    let username = signal(init.username.clone());
    let password = signal(existing_pw);
    let show_pw = signal(false);
    let identity = signal(init.identity_file.clone());
    let extra_args = signal(init.extra_ssh_args.clone());
    let serial_port = signal(init.serial_port.clone());
    let baud = signal(init.baud_rate);
    let data_bits = signal(init.data_bits);
    let parity = signal(init.parity);
    let stop_bits = signal(init.stop_bits);
    let flow = signal(init.flow_control);
    let local_echo = signal(init.local_echo);
    let detected = signal(list_serial_ports());
    let error = signal(Option::<String>::None);

    let submit = {
        let on_save = on_save.clone();
        let creds = credentials.clone();
        let id = init_id.clone();
        let last_used = init.last_used_at;
        let group = init.group.clone();
        Rc::new(move |and_connect: bool| {
            let p = protocol.get();
            match p {
                Protocol::SSH | Protocol::TELNET => {
                    if host.get().trim().is_empty() {
                        error.set(Some("请输入主机地址或 IP".into()));
                        return;
                    }
                }
                Protocol::SERIAL => {
                    if serial_port.get().trim().is_empty() {
                        error.set(Some("请输入或选择串口设备名".into()));
                        return;
                    }
                }
            }
            let pw = password.get();
            if p == Protocol::SSH {
                if pw.is_empty() {
                    creds.delete_password(&id);
                } else {
                    creds.save_password(&id, &pw);
                }
            }
            let default_port = if p == Protocol::TELNET { 23 } else { 22 };
            let prof = SessionProfile {
                id: id.clone(),
                name: name.get().trim().to_string(),
                protocol: p,
                host: host.get().trim().to_string(),
                port: port.get().trim().parse().unwrap_or(default_port),
                username: username.get().trim().to_string(),
                identity_file: identity.get().trim().to_string(),
                extra_ssh_args: extra_args.get().trim().to_string(),
                has_saved_password: p == Protocol::SSH && !pw.is_empty(),
                serial_port: serial_port.get().trim().to_string(),
                baud_rate: baud.get(),
                data_bits: data_bits.get(),
                parity: parity.get(),
                stop_bits: stop_bits.get(),
                flow_control: flow.get(),
                local_echo: local_echo.get(),
                group: group.clone(),
                last_used_at: last_used,
            };
            on_save(prof, and_connect);
        })
    };

    let body = view()
        .flex_col()
        .gap(px(12.0))
        .child({
            let mut row = view().flex_row().gap(px(6.0));
            for p in Protocol::ALL_PROTOCOLS {
                row = row.child(ui_option(
                    p.display_name(),
                    move || protocol.get() == p,
                    move || {
                        protocol.set(p);
                        if p == Protocol::SSH && port.get() == "23" {
                            port.set("22".into());
                        } else if p == Protocol::TELNET && port.get() == "22" {
                            port.set("23".into());
                        }
                        error.set(None);
                    },
                ));
            }
            row
        })
        .child(
            view()
                .flex_col()
                .gap(px(4.0))
                .child(field_label("会话名称（可选）"))
                .child(ui_input(name, "留空则自动使用主机或串口名", false)),
        )
        .child(dynamic(move || match protocol.get() {
            Protocol::SSH | Protocol::TELNET => {
                let is_ssh = protocol.get() == Protocol::SSH;
                let mut col = view().flex_col().gap(px(10.0)).child(
                    view()
                        .flex_row()
                        .gap(px(10.0))
                        .child(
                            view()
                                .flex_1()
                                .flex_col()
                                .gap(px(4.0))
                                .child(field_label("主机 / IP"))
                                .child(ui_input(host, "192.168.1.10 或 host-alias", false)),
                        )
                        .child(
                            view()
                                .w(px(88.0))
                                .flex_col()
                                .gap(px(4.0))
                                .child(field_label("端口"))
                                .child(ui_input(port, "22", false)),
                        ),
                );
                if is_ssh {
                    col = col
                        .child(
                            view()
                                .flex_col()
                                .gap(px(4.0))
                                .child(field_label("用户名（可选，留空走 ~/.ssh/config）"))
                                .child(ui_input(username, "root", false)),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap(px(4.0))
                                .child(field_label("密码（可选，安全保存到系统凭据库）"))
                                .child(
                                    view()
                                        .flex_row()
                                        .gap(px(8.0))
                                        .items_center()
                                        .child(view().flex_1().child(dynamic(move || {
                                            ui_input(password, "••••••••", !show_pw.get())
                                        })))
                                        .child(dynamic(move || {
                                            ui_button_with_icon(
                                                if show_pw.get() { Icon::EyeOff } else { Icon::Eye },
                                                if show_pw.get() { "隐藏" } else { "显示" },
                                                ButtonVariant::Outline,
                                                move || show_pw.update(|b| *b = !*b),
                                            )
                                        })),
                                ),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap(px(4.0))
                                .child(field_label("私钥文件（可选）"))
                                .child(identity_picker(identity)),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap(px(4.0))
                                .child(field_label("附加 SSH 参数（可选，如 -J jumpbox）"))
                                .child(ui_input(extra_args, "-J jumpbox", false)),
                        );
                }
                col.into_element()
            }
            Protocol::SERIAL => {
                let mut col = view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        view()
                            .flex_col()
                            .gap(px(4.0))
                            .child(field_label("串口设备"))
                            .child(
                                view()
                                    .flex_row()
                                    .gap(px(8.0))
                                    .items_center()
                                    .child(view().flex_1().child(ui_input(serial_port, "/dev/ttyUSB0 或 COM3", false)))
                                    .child(ui_button_with_icon(
                                        Icon::RefreshCw,
                                        "扫描",
                                        ButtonVariant::Outline,
                                        move || detected.set(list_serial_ports()),
                                    )),
                            ),
                    )
                    .child(dynamic(move || {
                        let ports = detected.get();
                        if ports.is_empty() {
                            return view().into_element();
                        }
                        let mut row = view().flex_row().flex_wrap().gap(px(6.0));
                        for p in ports {
                            let n = p.0.clone();
                            let n_sel = n.clone();
                            let n_set = n.clone();
                            row = row.child(ui_option(
                                n,
                                move || serial_port.get() == n_sel,
                                move || serial_port.set(n_set.clone()),
                            ));
                        }
                        row.into_element()
                    }));

                let mut baud_row = view().flex_row().flex_wrap().gap(px(6.0));
                for b in [9600i32, 19200, 38400, 57600, 115200, 230400, 460800, 921600] {
                    baud_row = baud_row.child(ui_option(
                        b.to_string(),
                        move || baud.get() == b,
                        move || baud.set(b),
                    ));
                }
                col = col.child(view().flex_col().gap(px(4.0)).child(field_label("波特率")).child(baud_row));

                let mut bits_row = view().flex_row().flex_wrap().gap(px(6.0));
                for db in [5i32, 6, 7, 8] {
                    bits_row = bits_row.child(ui_option(
                        format!("{db} 位"),
                        move || data_bits.get() == db,
                        move || data_bits.set(db),
                    ));
                }
                for (par, lbl) in [(SerialParity::NONE, "None"), (SerialParity::EVEN, "Even"), (SerialParity::ODD, "Odd")] {
                    bits_row = bits_row.child(ui_option(lbl, move || parity.get() == par, move || parity.set(par)));
                }
                for sb in [1i32, 2] {
                    bits_row = bits_row.child(ui_option(
                        format!("停止 {sb}"),
                        move || stop_bits.get() == sb,
                        move || stop_bits.set(sb),
                    ));
                }
                col = col.child(view().flex_col().gap(px(4.0)).child(field_label("数据位 / 校验 / 停止位")).child(bits_row));

                let mut flow_row = view().flex_row().gap(px(6.0));
                for (fc, lbl) in [
                    (SerialFlowControl::NONE, "None"),
                    (SerialFlowControl::RTS_CTS, "RTS/CTS"),
                    (SerialFlowControl::XON_XOFF, "XON/XOFF"),
                ] {
                    flow_row = flow_row.child(ui_option(lbl, move || flow.get() == fc, move || flow.set(fc)));
                }
                col = col
                    .child(view().flex_col().gap(px(4.0)).child(field_label("流控")).child(flow_row))
                    .child(ui_switch(local_echo, "本地回显 (Local Echo)", |_| {}));
                col.into_element()
            }
        }))
        .child(dynamic(move || {
            if let Some(msg) = error.get() {
                text(msg).text_size(px(12.0)).text_color(t.destructive).into_element()
            } else {
                view().into_element()
            }
        }));

    let d1 = on_dismiss.clone();
    let s1 = submit.clone();
    let s2 = submit.clone();
    let footer = view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui_button("取消", ButtonVariant::Ghost, move || d1()))
        .child(ui_button("仅保存", ButtonVariant::Outline, move || s1(false)))
        .child(ui_button("保存并连接", ButtonVariant::Primary, move || s2(true)));

    ui_dialog_backdrop(
        520.0,
        if is_edit { "编辑会话" } else { "新建会话" },
        on_dismiss,
        body,
        footer,
    )
}

pub fn settings_dialog(
    config: Signal<AppConfig>,
    on_update: Rc<dyn Fn(AppConfig)>,
    on_dismiss: Rc<dyn Fn()>,
) -> impl IntoElement {
    let t = theme();
    let auto_copy = signal(config.get().auto_copy_on_select);
    let upd_mode = on_update.clone();
    let upd_font_dec = on_update.clone();
    let upd_font_inc = on_update.clone();
    let upd_font_rst = on_update.clone();
    let upd_scroll = on_update.clone();
    let upd_copy = on_update.clone();

    let mut mode_row = view().flex_row().flex_wrap().gap(px(6.0));
    for (m, lbl) in [
        (ThemeMode::SYSTEM, "跟随系统"),
        (ThemeMode::AUTO, "按时间自动 (06:00-18:00)"),
        (ThemeMode::LIGHT, "浅色"),
        (ThemeMode::DARK, "深色"),
    ] {
        let u = upd_mode.clone();
        mode_row = mode_row.child(ui_option(lbl, move || config.get().theme_mode == m, move || {
            let mut next = config.get();
            next.theme_mode = m;
            u(next);
        }));
    }

    let mut scroll_row = view().flex_row().flex_wrap().gap(px(6.0));
    for lines in [1000i32, 5000, 10000, 50000] {
        let u = upd_scroll.clone();
        scroll_row = scroll_row.child(ui_option(
            format!("{lines} 行"),
            move || config.get().scrollback_lines == lines,
            move || {
                let mut next = config.get();
                next.scrollback_lines = lines;
                u(next);
            },
        ));
    }

    let body = view()
        .flex_col()
        .gap(px(14.0))
        .child(view().flex_col().gap(px(6.0)).child(section_heading("外观模式")).child(mode_row))
        .child(
            view()
                .flex_col()
                .gap(px(6.0))
                .child(section_heading("终端字体"))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(text("JetBrains Mono NL").text_size(px(13.0)).text_color(t.foreground))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(text("字号").text_size(px(12.0)).text_color(t.muted_foreground))
                                .child(ui_button("-", ButtonVariant::Outline, move || {
                                    let mut next = config.get();
                                    next.font_size_sp = (next.font_size_sp - 1.0).max(8.0);
                                    upd_font_dec(next);
                                }))
                                .child(
                                    text(move || format!("{:.0}", config.get().font_size_sp))
                                        .w(px(28.0))
                                        .text_center()
                                        .text_size(px(13.0))
                                        .text_color(t.foreground),
                                )
                                .child(ui_button("+", ButtonVariant::Outline, move || {
                                    let mut next = config.get();
                                    next.font_size_sp = (next.font_size_sp + 1.0).min(32.0);
                                    upd_font_inc(next);
                                }))
                                .child(ui_button("重置", ButtonVariant::Ghost, move || {
                                    let mut next = config.get();
                                    next.font_size_sp = 14.0;
                                    upd_font_rst(next);
                                })),
                        ),
                ),
        )
        .child(view().flex_col().gap(px(6.0)).child(section_heading("回滚缓冲行数")).child(scroll_row))
        .child(
            view()
                .flex_col()
                .gap(px(4.0))
                .child(ui_switch(auto_copy, "划词自动复制", move |v| {
                    let mut next = config.get();
                    next.auto_copy_on_select = v;
                    upd_copy(next);
                }))
                .child(
                    text("鼠标拖动、双击或三击选中终端文本时自动写入剪贴板")
                        .text_size(px(11.5))
                        .text_color(t.muted_foreground),
                ),
        );

    let d1 = on_dismiss.clone();
    let footer = ui_button("完成", ButtonVariant::Primary, move || d1());

    ui_dialog_backdrop(460.0, "外观与终端设置", on_dismiss, body, footer)
}

/// Folder the key chooser starts in: the folder of the currently chosen key,
/// else `~/.ssh` when it exists, else the home folder.
fn identity_start_dir(current: &str) -> Option<PathBuf> {
    let current = current.trim();
    if !current.is_empty() {
        let p = PathBuf::from(crate::transport::expand_home(current));
        if let Some(parent) = p.parent() {
            if parent.is_dir() {
                return Some(parent.to_path_buf());
            }
        }
    }
    let home = crate::storage::home_dir();
    let ssh = home.join(".ssh");
    if ssh.is_dir() {
        Some(ssh)
    } else if home.is_dir() {
        Some(home)
    } else {
        None
    }
}

/// Read-only display of the chosen SSH private key, with a native file
/// chooser (NSH `file_dialog()`) and a clear button. No extension filter, so
/// extensionless keys such as `id_ed25519` stay visible.
fn identity_picker(identity: Signal<String>) -> impl IntoElement {
    let t = theme();
    let choose = move || {
        spawn(async move {
            let mut dlg = file_dialog().title("选择 SSH 私钥").button_label("选择");
            if let Some(dir) = identity_start_dir(&identity.get_untracked()) {
                dlg = dlg.directory(dir);
            }
            // Cancelled (None) or failed: keep the current value.
            if let Ok(Some(path)) = dlg.open_file().await {
                identity.set(path.to_string_lossy().into_owned());
            }
        });
    };
    view()
        .flex_row()
        .gap(px(8.0))
        .items_center()
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .h(px(32.0))
                .px(px(10.0))
                .rounded(crate::ui::components::radius_control())
                .border(px(1.0))
                .border_color(t.input)
                .bg(t.muted)
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .on_press(move |_: &PressEvent| choose())
                .child(dynamic(move || {
                    let v = identity.get();
                    let empty = v.trim().is_empty();
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(crate::ui::icons::lucide(
                            Icon::FolderOpen,
                            14.0,
                            if empty { t.muted_foreground } else { t.foreground },
                        ))
                        .child(
                            text(if empty { "未选择私钥文件".to_string() } else { v })
                                .text_size(px(13.0))
                                .truncate()
                                .text_color(if empty { t.muted_foreground } else { t.foreground }),
                        )
                        .into_element()
                })),
        )
        .child(ui_button_with_icon(Icon::FolderOpen, "选择文件…", ButtonVariant::Outline, choose))
        .child(dynamic(move || {
            if identity.get().trim().is_empty() {
                view().into_element()
            } else {
                ui_row_icon_button(Icon::X, "清除私钥", false, move || identity.set(String::new())).into_element()
            }
        }))
}
