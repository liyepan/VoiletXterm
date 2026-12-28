
trait ActiveBorder: Sized {
    fn when_active_border(self, on: bool, color: impl Fn() -> Rgba + 'static) -> Self;
}

impl ActiveBorder for nsh_core::element::View {
    fn when_active_border(self, on: bool, color: impl Fn() -> Rgba + 'static) -> Self {
        if on {
            self.border(px(1.5)).border_color(color)
        } else {
            self
        }
    }
}

fn modal_backdrop(child: impl IntoElement) -> impl IntoElement {
    view()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .items_center()
        .justify_center()
        .bg(with_alpha(0x000000, 110))
        .on_press(move |_: &PressEvent| {})
        .child(child)
}

fn session_dialog(
    state: DialogState,
    cols: Signal<Colors>,
    sessions: Signal<Vec<SessionProfile>>,
    credentials: CredentialStore,
    save_sessions: Rc<dyn Fn(Vec<SessionProfile>)>,
    open_session: Rc<dyn Fn(SessionProfile)>,
    dialog: Signal<Option<DialogState>>,
) -> impl IntoElement {
    let is_edit = state.editing.is_some();
    let base = state.editing.clone().unwrap_or_else(|| SessionProfile {
        protocol: state.default_protocol,
        port: if state.default_protocol == Protocol::TELNET { 23 } else { 22 },
        serial_port: if cfg!(windows) { "COM3".into() } else { "/dev/ttyUSB0".into() },
        ..Default::default()
    });
    let protocol = signal(base.protocol);
    let name = signal(base.name.clone());
    let host = signal(base.host.clone());
    let port = signal(base.port.to_string());
    let username = signal(base.username.clone());
    let password = signal(String::new());
    let show_password = signal(false);
    let clear_password = signal(false);
    let identity = signal(base.identity_file.clone());
    let extra = signal(base.extra_ssh_args.clone());
    let serial_port = signal(base.serial_port.clone());
    let baud = signal(base.baud_rate);
    let data_bits = signal(base.data_bits);
    let parity = signal(base.parity);
    let stop_bits = signal(base.stop_bits);
    let flow = signal(base.flow_control);
    let local_echo = signal(base.local_echo);
    let ports: Signal<Vec<String>> = signal(Vec::new());
    let error: Signal<Option<String>> = signal(None);
    let had_saved = base.has_saved_password;
    let base_id = base.id.clone();
    let base_group = base.group.clone();
    let base_last = base.last_used_at;

    let build = move |connect: bool| {
        let proto = protocol.get_untracked();
        let mut p = SessionProfile {
            id: base_id.clone(),
            name: name.get_untracked().trim().to_string(),
            protocol: proto,
            host: host.get_untracked().trim().to_string(),
            port: port.get_untracked().trim().parse::<i32>().unwrap_or(0),
            username: username.get_untracked().trim().to_string(),
            identity_file: identity.get_untracked().trim().to_string(),
            extra_ssh_args: extra.get_untracked().trim().to_string(),
            has_saved_password: had_saved,
            serial_port: serial_port.get_untracked().trim().to_string(),
            baud_rate: baud.get_untracked(),
            data_bits: data_bits.get_untracked(),
            parity: parity.get_untracked(),
            stop_bits: stop_bits.get_untracked(),
            flow_control: flow.get_untracked(),
            local_echo: local_echo.get_untracked(),
            group: base_group.clone(),
            last_used_at: base_last,
        };
        match proto {
            Protocol::SSH | Protocol::TELNET => {
                if p.host.is_empty() {
                    error.set(Some("请输入主机地址或 IP".into()));
                    return;
                }
                if !(1..=65535).contains(&p.port) {
                    error.set(Some("端口必须在 1–65535 之间".into()));
                    return;
                }
            }
            Protocol::SERIAL => {
                if p.serial_port.is_empty() {
                    error.set(Some("请选择或输入串口设备路径（如 /dev/ttyUSB0 或 COM3）".into()));
                    return;
                }
            }
        }
        let pw = password.get_untracked();
        if proto == Protocol::SSH {
            if clear_password.get_untracked() && pw.is_empty() {
                credentials.delete_password(&p.id);
                p.has_saved_password = false;
            } else if !pw.is_empty() {
                credentials.save_password(&p.id, &pw);
                p.has_saved_password = true;
            }
        }
        let mut list = sessions.get_untracked();
        if let Some(i) = list.iter().position(|s| s.id == p.id) {
            list[i] = p.clone();
        } else {
            list.insert(0, p.clone());
        }
        save_sessions(list);
        dialog.set(None);
        if connect {
            open_session(p);
        }
    };
    let build = Rc::new(build);
    let b_save = build.clone();
    let b_connect = build.clone();

    let body = move || {
        let proto = protocol.get();
        let mut col = view().flex_col().gap(px(10.0)).w_full();
        col = col.child(
            view().flex_row().gap(px(8.0)).children(Protocol::ALL_PROTOCOLS.iter().map(|&pr| {
                chip(pr.display_name().to_string(), move || protocol.get() == pr, cols, move || {
                    protocol.set(pr);
                    let cur = port.get_untracked();
                    if pr == Protocol::TELNET && cur == "22" {
                        port.set("23".into());
                    } else if pr == Protocol::SSH && cur == "23" {
                        port.set("22".into());
                    }
                })
            }).collect::<Vec<_>>()),
        );
        col = col
            .child(label_text("会话名称（可选）", cols))
            .child(field(name, "留空则自动使用主机/串口名", cols, false));
        if proto != Protocol::SERIAL {
            col = col.child(
                view()
                    .flex_row()
                    .gap(px(10.0))
                    .child(
                        view()
                            .flex_col()
                            .gap(px(6.0))
                            .flex_1()
                            .child(label_text("主机 / IP", cols))
                            .child(field(host, "192.168.1.10 或 host-alias", cols, false)),
                    )
                    .child(
                        view()
                            .flex_col()
                            .gap(px(6.0))
                            .w(px(110.0))
                            .child(label_text("端口", cols))
                            .child(field(port, "22", cols, false)),
                    ),
            );
        }
        if proto == Protocol::SSH {
            col = col
                .child(label_text("用户名（可选，留空走 ~/.ssh/config）", cols))
                .child(field(username, "root", cols, false))
                .child(label_text(
                    if had_saved { "密码（已存于钥匙串，留空保持不变）" } else { "密码（可选，安全保存到系统钥匙串）" },
                    cols,
                ))
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .items_center()
                        .child(view().flex_1().child(
                            input()
                                .h(px(42.0))
                                .px(px(12.0))
                                .rounded(px(10.0))
                                .border(px(1.0))
                                .border_color(move || c(cols.get().outline))
                                .bg(move || c(cols.get().surface_container_high))
                                .text_color(move || c(cols.get().on_surface))
                                .text_size(px(14.0))
                                .placeholder("••••••••".to_string())
                                .masked(move || !show_password.get())
                                .value(move || password.get())
                                .on_change(move |t: &str| password.set(t.to_string())),
                        ))
                        .child(button("显示/隐藏", ButtonKind::Outlined, cols, move || show_password.update(|v| *v = !*v))),
                );
            if had_saved {
                col = col.child(toggle("清除已保存的钥匙串密码", clear_password, cols, |_| {}));
            }
            col = col
                .child(label_text("私钥路径（可选，如 ~/.ssh/id_ed25519）", cols))
                .child(field(identity, "~/.ssh/id_ed25519", cols, false))
                .child(label_text("附加 SSH 参数（可选，如 -J jumpbox）", cols))
                .child(field(extra, "-J jumpbox", cols, false));
        }
        if proto == Protocol::SERIAL {
            col = col
                .child(label_text("串口设备", cols))
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .items_center()
                        .child(view().flex_1().child(field(serial_port, "/dev/ttyUSB0 或 COM3", cols, false)))
                        .child(button("扫描", ButtonKind::Outlined, cols, move || {
                            ports.set(list_serial_ports().into_iter().map(|(n, _)| n).collect());
                        })),
                );
            let found = ports.get();
            if !found.is_empty() {
                col = col.child(view().flex_row().gap(px(6.0)).flex_wrap().children(
                    found
                        .into_iter()
                        .map(|n| {
                            let n4 = n.clone();
                            let n5 = n.clone();
                            chip(n, move || serial_port.get() == n4, cols, {
                                let n3 = n5.clone();
                                move || serial_port.set(n3.clone())
                            })
                        })
                        .collect::<Vec<_>>(),
                ));
            }
            col = col.child(label_text("波特率", cols)).child(
                view().flex_row().gap(px(6.0)).flex_wrap().children(
                    [9600, 19200, 38400, 57600, 115200, 230400, 460800, 921600]
                        .into_iter()
                        .map(|b| chip(b.to_string(), move || baud.get() == b, cols, move || baud.set(b)))
                        .collect::<Vec<_>>(),
                ),
            );
            col = col.child(label_text("数据位 / 校验 / 停止位", cols)).child(
                view()
                    .flex_row()
                    .gap(px(6.0))
                    .flex_wrap()
                    .children([5, 6, 7, 8].into_iter().map(|d| chip(format!("{d} 位"), move || data_bits.get() == d, cols, move || data_bits.set(d))).collect::<Vec<_>>())
                    .child(view().w(px(8.0)))
                    .children(SerialParity::ALL.into_iter().map(|p| chip(p.label().to_string(), move || parity.get() == p, cols, move || parity.set(p))).collect::<Vec<_>>())
                    .child(view().w(px(8.0)))
                    .children([1, 2].into_iter().map(|s| chip(format!("停止 {s}"), move || stop_bits.get() == s, cols, move || stop_bits.set(s))).collect::<Vec<_>>()),
            );
            col = col.child(label_text("流控", cols)).child(view().flex_row().gap(px(6.0)).children(
                SerialFlowControl::ALL.into_iter().map(|f| chip(f.label().to_string(), move || flow.get() == f, cols, move || flow.set(f))).collect::<Vec<_>>(),
            ));
            col = col.child(toggle("本地回显 (Local Echo)", local_echo, cols, |_| {}));
        }
        if let Some(e) = error.get() {
            col = col.child(text(e).text_size(px(13.0)).text_color(move || c(cols.get().error)));
        }
        col
    };

    modal_backdrop(
        view()
            .flex_col()
            .w(px(560.0))
            .max_w_full()
            .max_h_full()
            .rounded(px(24.0))
            .bg(move || c(cols.get().surface_container_high))
            .p(px(24.0))
            .gap(px(14.0))
            .child(
                text(if is_edit { "编辑会话" } else { "新建会话" })
                    .text_size(px(22.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || c(cols.get().on_surface)),
            )
            .child(scroll().flex_shrink(1.0).min_h(px(0.0)).child(dynamic(body)))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(button("取消", ButtonKind::Text, cols, move || dialog.set(None)))
                    .child(button("仅保存", ButtonKind::Tonal, cols, move || b_save(false)))
                    .child(button("保存并连接", ButtonKind::Filled, cols, move || b_connect(true))),
            ),
    )
}

fn settings_dialog(
    cols: Signal<Colors>,
    config: Signal<AppConfig>,
    save_config: Rc<dyn Fn(AppConfig)>,
    settings_open: Signal<bool>,
) -> impl IntoElement {
    let section = move |s: &'static str| {
        text(s).text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || c(cols.get().primary))
    };
    let body = move || {
        let cfg = config.get();
        let mut col = view().flex_col().gap(px(10.0)).w_full();
        let sv = save_config.clone();
        col = col.child(section("主题模式")).child(view().flex_row().gap(px(6.0)).flex_wrap().children(
            ThemeMode::ALL
                .into_iter()
                .map(|m| {
                    let sv = sv.clone();
                    chip(m.label().to_string(), move || config.get().theme_mode == m, cols, move || {
                        let mut cfg = config.get_untracked();
                        cfg.theme_mode = m;
                        sv(cfg);
                    })
                })
                .collect::<Vec<_>>(),
        ));
        let sv = save_config.clone();
        col = col.child(section("Material You 种子色")).child(view().flex_row().gap(px(6.0)).children(
            SeedPalette::ALL
                .into_iter()
                .map(|s| {
                    let sv = sv.clone();
                    chip(s.label().to_string(), move || config.get().seed_palette == s, cols, move || {
                        let mut cfg = config.get_untracked();
                        cfg.seed_palette = s;
                        sv(cfg);
                    })
                })
                .collect::<Vec<_>>(),
        ));
        let sv = save_config.clone();
        let sv2 = save_config.clone();
        let sv3 = save_config.clone();
        col = col.child(section("终端字体")).child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(text("JetBrains Mono NL").text_size(px(14.0)).text_color(move || c(cols.get().on_surface)).flex_1())
                .child(text("字号").text_size(px(14.0)).text_color(move || c(cols.get().on_surface_variant)))
                .child(button("−", ButtonKind::Outlined, cols, move || {
                    let mut cfg = config.get_untracked();
                    cfg.font_size_sp = (cfg.font_size_sp - 1.0).max(8.0);
                    sv(cfg);
                }))
                .child(text(format!("{:.0}", cfg.font_size_sp)).text_size(px(14.0)).w(px(28.0)).text_color(move || c(cols.get().on_surface)))
                .child(button("+", ButtonKind::Outlined, cols, move || {
                    let mut cfg = config.get_untracked();
                    cfg.font_size_sp = (cfg.font_size_sp + 1.0).min(32.0);
                    sv2(cfg);
                }))
                .child(button("重置", ButtonKind::Text, cols, move || {
                    let mut cfg = config.get_untracked();
                    cfg.font_size_sp = 14.0;
                    sv3(cfg);
                })),
        );
        let sv = save_config.clone();
        col = col.child(section("回滚缓冲行数")).child(view().flex_row().gap(px(6.0)).children(
            [1000, 5000, 10000, 50000]
                .into_iter()
                .map(|n| {
                    let sv = sv.clone();
                    chip(format!("{n} 行"), move || config.get().scrollback_lines == n, cols, move || {
                        let mut cfg = config.get_untracked();
                        cfg.scrollback_lines = n;
                        sv(cfg);
                    })
                })
                .collect::<Vec<_>>(),
        ));
        let auto = signal(cfg.auto_copy_on_select);
        let sv = save_config.clone();
        col = col
            .child(toggle("划词自动复制", auto, cols, move |v| {
                let mut cfg = config.get_untracked();
                cfg.auto_copy_on_select = v;
                sv(cfg);
            }))
            .child(
                text("鼠标拖动/双击/三击选中终端文本时自动写入剪贴板")
                    .text_size(px(12.0))
                    .text_color(move || c(cols.get().on_surface_variant)),
            );
        col
    };
    modal_backdrop(
        view()
            .flex_col()
            .w(px(520.0))
            .max_w_full()
            .rounded(px(24.0))
            .bg(move || c(cols.get().surface_container_high))
            .p(px(24.0))
            .gap(px(16.0))
            .child(text("外观与终端设置").text_size(px(22.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || c(cols.get().on_surface)))
            .child(dynamic(body))
            .child(view().flex_row().justify_end().child(button("完成", ButtonKind::Filled, cols, move || settings_open.set(false)))),
    )
}
