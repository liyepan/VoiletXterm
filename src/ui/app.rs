//! VoiletXterm 3.1 main application UI built with Native Shell's native theme and `nsh-base` controls.
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nsh_base::{
    button as base_button, input as base_input, theme, toolbar as base_toolbar,
    toolbar_group as base_toolbar_group, toolbar_separator as base_toolbar_separator,
};
use nsh_core::element::desktop::window as app_window;
use nsh_core::element::{AdaptiveColor, IntoElement};
use nsh_core::prelude::*;

use crate::controller::{PaneController, SessionState};
use crate::credentials::CredentialStore;
use crate::model::{AppConfig, Protocol, SessionProfile, ThemeMode, VERSION};
use crate::storage::ConfigStore;
use crate::ui::components::{
    ButtonVariant, radius_control, resolve_hsla, ui_button, ui_button_with_icon, ui_icon_button,
    ui_row_icon_button,
};
use crate::ui::dialogs::{session_dialog, settings_dialog};
use crate::ui::icons::{Icon, lucide};
use crate::ui::terminal_view::{AppShortcut, TerminalViewProps, terminal_view};
use crate::ui::theme::{is_dark, local_hour, terminal_palette};

#[derive(Clone, Default)]
pub struct LaunchOptions {
    pub theme_override: Option<ThemeMode>,
    pub initial_sessions: Vec<SessionProfile>,
}

static LAUNCH: Mutex<Option<LaunchOptions>> = Mutex::new(None);

pub fn set_launch_options(opts: LaunchOptions) {
    *LAUNCH.lock().unwrap() = Some(opts);
}

fn launch_options() -> LaunchOptions {
    LAUNCH.lock().unwrap().clone().unwrap_or_default()
}

#[derive(Clone)]
struct Tab {
    id: String,
    primary: Arc<PaneController>,
    secondary: Option<Arc<PaneController>>,
    active_pane: u8,
    search_visible: bool,
    search_query: String,
}

impl PartialEq for Tab {
    fn eq(&self, other: &Self) -> bool {
        let sec_eq = match (&self.secondary, &other.secondary) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        self.id == other.id
            && Arc::ptr_eq(&self.primary, &other.primary)
            && sec_eq
            && self.active_pane == other.active_pane
            && self.search_visible == other.search_visible
            && self.search_query == other.search_query
    }
}

impl Tab {
    fn active(&self) -> Arc<PaneController> {
        if self.active_pane == 1 {
            self.secondary.clone().unwrap_or_else(|| self.primary.clone())
        } else {
            self.primary.clone()
        }
    }

    fn title(&self) -> String {
        self.active().title()
    }

    fn disconnected(&self) -> bool {
        self.primary.state() == SessionState::Disconnected
            && self.secondary.as_ref().is_none_or(|p| p.state() == SessionState::Disconnected)
    }
}

#[derive(Clone, PartialEq)]
struct DialogState {
    editing: Option<SessionProfile>,
    default_protocol: Protocol,
}

fn protocol_icon(p: Protocol) -> Icon {
    match p {
        Protocol::SSH => Icon::Terminal,
        Protocol::TELNET => Icon::Radio,
        Protocol::SERIAL => Icon::Cpu,
    }
}

fn now_millis() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

#[component]
pub fn App() -> impl IntoElement {
    // Ctrl+Q belongs to the terminal (XON, nano backward search): keep it from quitting.
    nsh_core::element::desktop::on_quit_request(|| {});

    // Linux: GTK registers Ctrl+Q as an application accelerator that runs before
    // any view sees the key. Drop it once the window exists and forward Ctrl+Q
    // while a terminal has focus.
    #[cfg(target_os = "linux")]
    set_timeout(Duration::from_millis(300), || {
        nsh_platform_linux::gtk4::glib::idle_add_once(|| {
            use nsh_platform_linux::gtk4 as gtk;
            use gtk::prelude::*;
            if let Some(app) = gtk::gio::Application::default()
                .and_then(|a| a.downcast::<gtk::Application>().ok())
            {
                let none: [&str; 0] = [];
                app.set_accels_for_action("app.quit", &none);
                for w in app.windows() {
                    let kc = gtk::EventControllerKey::new();
                    kc.set_propagation_phase(gtk::PropagationPhase::Capture);
                    kc.connect_key_pressed(|_, key, _, mods| {
                        use std::sync::atomic::Ordering::Relaxed;
                        let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
                        let other = mods.intersects(
                            gtk::gdk::ModifierType::ALT_MASK
                                | gtk::gdk::ModifierType::SHIFT_MASK
                                | gtk::gdk::ModifierType::SUPER_MASK,
                        );
                        if ctrl
                            && !other
                            && matches!(key, gtk::gdk::Key::q | gtk::gdk::Key::Q)
                            && crate::ui::terminal_view::TERMINAL_FOCUSED.load(Relaxed)
                        {
                            crate::ui::terminal_view::CTRL_Q_PENDING.fetch_add(1, Relaxed);
                            return gtk::glib::Propagation::Stop;
                        }
                        gtk::glib::Propagation::Proceed
                    });
                    w.add_controller(kc);
                }
            }
        });
    });

    let opts = launch_options();
    let config_store = ConfigStore::new();
    let credentials = CredentialStore::new(config_store.config_dir.clone());
    let mut initial = config_store.load_config();
    if let Some(m) = opts.theme_override {
        initial.theme_mode = m;
    }

    let t = theme();
    let config = signal(initial.clone());
    let sessions = signal(config_store.load_sessions());
    let tabs: Signal<Vec<Tab>> = signal(Vec::new());
    let active_tab: Signal<Option<String>> = signal(None);
    let dialog: Signal<Option<DialogState>> = signal(None);
    let settings_open = signal(false);
    let tick = signal(0u64);
    let focus_token = signal(0u64);
    let font_size = signal(initial.font_size_sp);
    let sidebar_filter = signal(String::new());
    let hour = signal(local_hour());

    // Keep NSH appearance and open terminal palettes synced with theme mode & clock.
    effect(move || {
        let cfg = config.get();
        let h = hour.get();
        let d = is_dark(cfg.theme_mode, dark(), h);
        let pal = terminal_palette(d);
        for tab in tabs.get_untracked() {
            tab.primary.set_palette(pal.clone());
            if let Some(s) = &tab.secondary {
                s.set_palette(pal.clone());
            }
        }
        set_color_scheme(match (cfg.theme_mode, d) {
            (ThemeMode::SYSTEM, _) => Appearance::System,
            (_, true) => Appearance::Dark,
            (_, false) => Appearance::Light,
        });
    });
    set_interval(Duration::from_secs(60), move || hour.set(local_hour()));
    set_interval(Duration::from_millis(250), move || tick.update(|x| *x += 1));

    let save_config = {
        let store = config_store.clone();
        move |next: AppConfig| {
            font_size.set(next.font_size_sp);
            store.save_config(&next);
            config.set(next);
        }
    };

    let open_session: Rc<dyn Fn(SessionProfile)> = {
        let creds = credentials.clone();
        let store = config_store.clone();
        Rc::new(move |profile: SessionProfile| {
            let cfg = config.get_untracked();
            let d = is_dark(cfg.theme_mode, dark(), hour.get_untracked());
            let pane = PaneController::new(profile.clone(), creds.clone(), cfg.scrollback_lines.max(100) as usize);
            pane.set_palette(terminal_palette(d));
            pane.connect();
            let id = uuid::Uuid::new_v4().to_string();
            tabs.update(|list| {
                list.push(Tab {
                    id: id.clone(),
                    primary: pane,
                    secondary: None,
                    active_pane: 0,
                    search_visible: false,
                    search_query: String::new(),
                });
            });
            active_tab.set(Some(id));
            focus_token.update(|x| *x += 1);
            let mut list = sessions.get_untracked();
            if let Some(s) = list.iter_mut().find(|s| s.id == profile.id) {
                s.last_used_at = now_millis();
                store.save_sessions(&list);
                sessions.set(list);
            }
        })
    };

    // Open initial CLI sessions after first frame so window layout is ready.
    if !opts.initial_sessions.is_empty() {
        let open_init = open_session.clone();
        let init_list = opts.initial_sessions.clone();
        set_timeout(Duration::from_millis(50), move || {
            for s in &init_list {
                open_init(s.clone());
            }
        });
    }

    let close_tab: Rc<dyn Fn(String)> = Rc::new(move |id: String| {
        let mut next_active = active_tab.get_untracked();
        tabs.update(|list| {
            if let Some(pos) = list.iter().position(|t| t.id == id) {
                let removed = list.remove(pos);
                removed.primary.close();
                if let Some(s) = removed.secondary {
                    s.close();
                }
                if next_active.as_deref() == Some(id.as_str()) {
                    next_active = list.get(pos.min(list.len().saturating_sub(1))).map(|t| t.id.clone());
                }
            }
        });
        active_tab.set(next_active);
    });

    let active_pane = move || -> Option<Arc<PaneController>> {
        let id = active_tab.get()?;
        tabs.get().into_iter().find(|t| t.id == id).map(|t| t.active())
    };

    // Deliver Ctrl+Q presses caught by the Linux GTK capture hook to the active terminal.
    set_interval(Duration::from_millis(15), move || {
        let n = crate::ui::terminal_view::CTRL_Q_PENDING.swap(0, std::sync::atomic::Ordering::Relaxed);
        if n == 0 {
            return;
        }
        if let Some(p) = active_pane() {
            for _ in 0..n {
                p.key("q", crate::term::Mods { ctrl: true, ..Default::default() });
            }
            tick.update(|x| *x += 1);
        }
    });

    let copy_active: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(p) = active_pane() {
            if let Some(txt) = p.copy_selection() {
                let _ = set_clipboard_text(txt);
            }
        }
        focus_token.update(|x| *x += 1);
    });

    let paste_active: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(p) = active_pane() {
            spawn(async move {
                let txt = clipboard_text().await;
                if !txt.is_empty() {
                    p.paste(&txt);
                }
            });
        }
        focus_token.update(|x| *x += 1);
    });

    let zoom: Rc<dyn Fn(AppShortcut)> = {
        let save_config = save_config.clone();
        Rc::new(move |a: AppShortcut| {
            let mut cfg = config.get_untracked();
            let next = match a {
                AppShortcut::ZoomIn => (cfg.font_size_sp + 1.0).min(32.0),
                AppShortcut::ZoomOut => (cfg.font_size_sp - 1.0).max(8.0),
                AppShortcut::ZoomReset => 14.0,
                _ => return,
            };
            if (next - cfg.font_size_sp).abs() > 0.01 {
                cfg.font_size_sp = next;
                save_config(cfg);
            }
        })
    };

    let toggle_search: Rc<dyn Fn()> = Rc::new(move || {
        let Some(id) = active_tab.get_untracked() else { return };
        tabs.update(|list| {
            if let Some(tab) = list.iter_mut().find(|t| t.id == id) {
                tab.search_visible = !tab.search_visible;
                if !tab.search_visible {
                    tab.search_query.clear();
                    tab.active().set_search("");
                }
            }
        });
    });

    let toggle_split: Rc<dyn Fn()> = {
        let creds = credentials.clone();
        Rc::new(move || {
            let Some(id) = active_tab.get_untracked() else { return };
            let cfg = config.get_untracked();
            let d = is_dark(cfg.theme_mode, dark(), hour.get_untracked());
            tabs.update(|list| {
                if let Some(tab) = list.iter_mut().find(|t| t.id == id) {
                    if let Some(sec) = tab.secondary.take() {
                        sec.close();
                        tab.active_pane = 0;
                    } else if let Some(prof) = tab.primary.profile.clone() {
                        let sec = PaneController::new(prof, creds.clone(), cfg.scrollback_lines.max(100) as usize);
                        sec.set_palette(terminal_palette(d));
                        sec.connect();
                        tab.secondary = Some(sec);
                        tab.active_pane = 1;
                    }
                }
            });
            focus_token.update(|x| *x += 1);
        })
    };

    let handle_shortcut: Rc<dyn Fn(AppShortcut)> = {
        let (cp, pa, sr, sp, zm) = (
            copy_active.clone(),
            paste_active.clone(),
            toggle_search.clone(),
            toggle_split.clone(),
            zoom.clone(),
        );
        Rc::new(move |a: AppShortcut| match a {
            AppShortcut::Copy => cp(),
            AppShortcut::Paste => pa(),
            AppShortcut::Search => sr(),
            AppShortcut::Split => sp(),
            AppShortcut::ZoomIn | AppShortcut::ZoomOut | AppShortcut::ZoomReset => zm(a),
        })
    };

    // ---------------- toolbar (nsh_base::toolbar) ----------------
    let toolbar = {
        let save_config = save_config.clone();
        let (copy_active, paste_active, toggle_search, toggle_split) = (
            copy_active.clone(),
            paste_active.clone(),
            toggle_search.clone(),
            toggle_split.clone(),
        );
        let t = t.clone();
        move || {
            tick.get();
            let has_tab = active_tab.get().is_some();
            let can_copy = active_pane().is_some_and(|p| p.has_selection());
            let is_split = active_tab
                .get()
                .and_then(|id| tabs.get().into_iter().find(|tb| tb.id == id))
                .is_some_and(|tb| tb.secondary.is_some());
            let is_search = active_tab
                .get()
                .and_then(|id| tabs.get().into_iter().find(|tb| tb.id == id))
                .is_some_and(|tb| tb.search_visible);

            let mut strip = view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden();

            for tab in tabs.get() {
                let selected = active_tab.get().as_deref() == Some(tab.id.as_str());
                let disconnected = tab.disconnected();
                let id_sel = tab.id.clone();
                let id_close = tab.id.clone();
                let close_tab = close_tab.clone();
                let title = tab.title();
                let t_tab = t.clone();
                let t_close = t.clone();

                let tab_item = view()
                    .h(px(28.0))
                    .px(px(8.0))
                    .rounded(radius_control())
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .border(px(1.0))
                    .border_color(if selected { t_tab.border } else { AdaptiveColor::TRANSPARENT })
                    .bg(if selected { t_tab.secondary } else { AdaptiveColor::TRANSPARENT })
                    .hover(move |s| if selected { s } else { s.bg(t_tab.accent) })
                    .cursor_pointer()
                    .on_press(move |_: &PressEvent| {
                        active_tab.set(Some(id_sel.clone()));
                        focus_token.update(|x| *x += 1);
                    })
                    .child(
                        view()
                            .size(px(6.0))
                            .rounded(px(3.0))
                            .bg(if disconnected { t.destructive } else { AdaptiveColor::from(rgb(0x22C55E)) }),
                    )
                    .child(
                        text(if disconnected { format!("{title} (已断开)") } else { title })
                            .text_size(px(12.5))
                            .font_weight(if selected { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                            .text_color(if selected { t.foreground } else { t.muted_foreground })
                            .whitespace_nowrap()
                            .truncate()
                            .max_w(px(176.0)),
                    )
                    .child(
                        base_button()
                            .accessibility_label(Some(SharedString::from("关闭标签")))
                            .on_press(move || close_tab(id_close.clone()))
                            .size(px(18.0))
                            .rounded(px(4.0))
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(t_close.accent))
                            .child(lucide(Icon::X, 12.0, t.muted_foreground)),
                    );
                strip = strip.child(tab_item);
            }

            strip = strip.child(ui_icon_button(
                Icon::Plus,
                "新建会话",
                || true,
                || false,
                28.0,
                15.0,
                move || {
                    dialog.set(Some(DialogState { editing: None, default_protocol: Protocol::SSH }));
                },
            ));

            let save_sb = save_config.clone();
            let sb_open = config.get().sidebar_visible;
            let sep = || {
                base_toolbar_separator()
                    .w(px(1.0))
                    .h(px(18.0))
                    .mx(px(4.0))
                    .bg(t.border)
            };

            let mut right = base_toolbar_group()
                .accessibility_label(Some(SharedString::from("终端操作")))
                .flex_row()
                .items_center()
                .gap(px(2.0));

            if has_tab {
                let (cp, pa, sr, sp) = (
                    copy_active.clone(),
                    paste_active.clone(),
                    toggle_search.clone(),
                    toggle_split.clone(),
                );
                right = right
                    .child(ui_icon_button(
                        Icon::Copy,
                        "复制选中内容 (Ctrl+Shift+C)",
                        move || can_copy,
                        || false,
                        28.0,
                        15.0,
                        move || cp(),
                    ))
                    .child(ui_icon_button(
                        Icon::ClipboardPaste,
                        "粘贴剪贴板内容 (Ctrl+Shift+V)",
                        || true,
                        || false,
                        28.0,
                        15.0,
                        move || pa(),
                    ))
                    .child(ui_icon_button(
                        Icon::Search,
                        "标签内搜索 (Ctrl+Shift+F)",
                        || true,
                        move || is_search,
                        28.0,
                        15.0,
                        move || sr(),
                    ))
                    .child(ui_icon_button(
                        Icon::Columns2,
                        "左右分屏 (Ctrl+Shift+D)",
                        || true,
                        move || is_split,
                        28.0,
                        15.0,
                        move || sp(),
                    ))
                    .child(sep());
            }

            right = right.child(ui_icon_button(
                Icon::Settings,
                "外观与终端设置",
                || true,
                move || settings_open.get(),
                28.0,
                15.0,
                move || settings_open.set(true),
            ));

            base_toolbar()
                .accessibility_label(Some(SharedString::from("主工具栏")))
                .h(px(40.0))
                .px(px(8.0))
                .bg(t.background)
                .border_b(px(1.0))
                .border_color(t.border)
                .items_center()
                .gap(px(4.0))
                .child(ui_icon_button(
                    Icon::PanelLeft,
                    "显示/隐藏会话侧栏",
                    || true,
                    move || sb_open,
                    28.0,
                    15.0,
                    move || {
                        let mut next = config.get_untracked();
                        next.sidebar_visible = !next.sidebar_visible;
                        save_sb(next);
                    },
                ))
                .child(sep())
                .child(strip)
                .child(right)
        }
    };

    // ---------------- sidebar ----------------
    let sidebar = {
        let open_session = open_session.clone();
        let store = config_store.clone();
        let creds = credentials.clone();
        let t = t.clone();
        move || {
            if !config.get().sidebar_visible {
                return view().into_element();
            }
            let filter_q = sidebar_filter.get().trim().to_lowercase();
            let all = sessions.get();
            let filtered: Vec<SessionProfile> = if filter_q.is_empty() {
                all.clone()
            } else {
                all.iter()
                    .filter(|s| {
                        s.effective_title().to_lowercase().contains(&filter_q)
                            || s.subtitle().to_lowercase().contains(&filter_q)
                            || s.protocol.display_name().to_lowercase().contains(&filter_q)
                    })
                    .cloned()
                    .collect()
            };

            let mut list = view().flex_col().gap(px(2.0)).p(px(8.0)).w_full();
            if filtered.is_empty() {
                list = list.child(
                    view().p(px(16.0)).items_center().child(
                        text(if all.is_empty() { "还没有保存的会话" } else { "没有匹配的会话" })
                            .text_size(px(12.5))
                            .text_color(t.muted_foreground),
                    ),
                );
            } else {
                for s in filtered {
                    let s_open = s.clone();
                    let s_open2 = s.clone();
                    let s_edit = s.clone();
                    let s_del_id = s.id.clone();
                    let open1 = open_session.clone();
                    let open2 = open_session.clone();
                    let store_del = store.clone();
                    let creds_del = creds.clone();
                    let t_row = t.clone();

                    list = list.child(
                        view()
                            .w_full()
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(radius_control())
                            .bg(AdaptiveColor::TRANSPARENT)
                            .hover(move |st| st.bg(t_row.sidebar_accent))
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .cursor_pointer()
                            .on_press(move |_: &PressEvent| open1(s_open.clone()))
                            .child(
                                view()
                                    .size(px(28.0))
                                    .rounded(px(6.0))
                                    .bg(t.muted)
                                    .border(px(1.0))
                                    .border_color(t.sidebar_border)
                                    .items_center()
                                    .justify_center()
                                    .flex_shrink(0.0)
                                    .child(lucide(protocol_icon(s.protocol), 14.0, t.sidebar_foreground)),
                            )
                            .child(
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex_col()
                                    .gap(px(1.0))
                                    .child(
                                        text(s.effective_title())
                                            .whitespace_nowrap()
                                            .truncate()
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(t.sidebar_foreground),
                                    )
                                    .child(
                                        text(format!("{} · {}", s.protocol.display_name(), s.subtitle()))
                                            .whitespace_nowrap()
                                            .truncate()
                                            .text_size(px(11.5))
                                            .text_color(t.muted_foreground),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(1.0))
                                    .flex_shrink(0.0)
                                    .child(ui_row_icon_button(Icon::Play, "连接", false, move || {
                                        open2(s_open2.clone())
                                    }))
                                    .child(ui_row_icon_button(Icon::Pencil, "编辑", false, move || {
                                        dialog.set(Some(DialogState {
                                            editing: Some(s_edit.clone()),
                                            default_protocol: s_edit.protocol,
                                        }));
                                    }))
                                    .child(ui_row_icon_button(Icon::Trash2, "删除", true, move || {
                                        creds_del.delete_password(&s_del_id);
                                        let mut cur = sessions.get_untracked();
                                        cur.retain(|x| x.id != s_del_id);
                                        store_del.save_sessions(&cur);
                                        sessions.set(cur);
                                    })),
                            ),
                    );
                }
            }

            let filter_focused = signal(false);
            view()
                .w(move || px(config.get().sidebar_width_dp.clamp(280.0, 420.0)))
                .h_full()
                .flex_col()
                .bg(t.sidebar)
                .border_r(px(1.0))
                .border_color(t.sidebar_border)
                .child(
                    view()
                        .px(px(12.0))
                        .pt(px(10.0))
                        .pb(px(8.0))
                        .flex_col()
                        .gap(px(8.0))
                        .border_b(px(1.0))
                        .border_color(t.sidebar_border)
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            text("会话")
                                                .text_size(px(13.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(t.sidebar_foreground),
                                        )
                                        .child(
                                            view()
                                                .px(px(6.0))
                                                .py(px(1.0))
                                                .rounded(px(4.0))
                                                .bg(t.muted)
                                                .child(
                                                    text(all.len().to_string())
                                                        .text_size(px(11.0))
                                                        .text_color(t.muted_foreground),
                                                ),
                                        ),
                                )
                                .child(ui_button_with_icon(
                                    Icon::Plus,
                                    "新建",
                                    ButtonVariant::Outline,
                                    move || {
                                        dialog.set(Some(DialogState {
                                            editing: None,
                                            default_protocol: Protocol::SSH,
                                        }));
                                    },
                                )),
                        )
                        .child(
                            view()
                                .h(px(30.0))
                                .px(px(8.0))
                                .rounded(radius_control())
                                .border(px(1.0))
                                .border_color(move || if filter_focused.get() { theme().ring } else { theme().input })
                                .bg(t.background)
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(lucide(Icon::Search, 13.5, t.muted_foreground))
                                .child(
                                    base_input()
                                        .flex_1()
                                        .h(px(28.0))
                                        .border(px(0.0))
                                        .bg(AdaptiveColor::TRANSPARENT)
                                        .text_size(px(12.5))
                                        .text_color(t.foreground)
                                        .placeholder("筛选主机、协议或名称…")
                                        .placeholder_color(move || resolve_hsla(theme().muted_foreground))
                                        .value(move || sidebar_filter.get())
                                        .on_change(move |v: &str| sidebar_filter.set(v.to_string()))
                                        .on_focus(move || filter_focused.set(true))
                                        .on_blur(move || filter_focused.set(false)),
                                ),
                        ),
                )
                .child(scroll().flex_1().min_h(px(0.0)).child(list))
                .into_element()
        }
    };

    // ---------------- welcome ----------------
    let welcome = {
        let open_session = open_session.clone();
        let t = t.clone();
        move || {
            let mut recent = sessions.get();
            recent.sort_by(|a, b| b.last_used_at.cmp(&a.last_used_at));
            recent.truncate(5);
            let has_recent = !recent.is_empty();

            let mut quick = view().flex_col().w(px(460.0)).rounded(px(8.0)).border(px(1.0)).border_color(t.border).bg(t.card);
            for (idx, s) in recent.into_iter().enumerate() {
                let s_open = s.clone();
                let open = open_session.clone();
                let t_item = t.clone();
                let mut row = view()
                    .w_full()
                    .px(px(12.0))
                    .py(px(9.0))
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .hover(move |st| st.bg(t_item.accent))
                    .on_press(move |_: &PressEvent| open(s_open.clone()));
                if idx > 0 {
                    row = row.border_t(px(1.0)).border_color(t.border);
                }
                row = row
                    .child(lucide(protocol_icon(s.protocol), 15.0, t.muted_foreground))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex_col()
                            .child(
                                text(s.effective_title())
                                    .whitespace_nowrap()
                                    .truncate()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.card_foreground),
                            )
                            .child(
                                text(s.subtitle())
                                    .whitespace_nowrap()
                                    .truncate()
                                    .text_size(px(11.5))
                                    .text_color(t.muted_foreground),
                            ),
                    )
                    .child(
                        view()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(t.muted)
                            .child(
                                text(s.protocol.display_name())
                                    .text_size(px(11.0))
                                    .text_color(t.muted_foreground),
                            ),
                    );
                quick = quick.child(row);
            }

            let mut col = view()
                .w(px(460.0))
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .child(
                    view()
                        .size(px(48.0))
                        .rounded(px(10.0))
                        .bg(t.muted)
                        .border(px(1.0))
                        .border_color(t.border)
                        .items_center()
                        .justify_center()
                        .child(lucide(Icon::Terminal, 22.0, t.foreground)),
                )
                .child(
                    text(format!("VoiletXterm {VERSION}"))
                        .text_size(px(22.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.foreground),
                )
                .child(
                    text("SSH · Telnet · 串口原生终端工作台")
                        .text_size(px(13.0))
                        .text_color(t.muted_foreground),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .mt(px(4.0))
                        .child(ui_button_with_icon(
                            Icon::Terminal,
                            "新建 SSH",
                            ButtonVariant::Primary,
                            move || {
                                dialog.set(Some(DialogState { editing: None, default_protocol: Protocol::SSH }));
                            },
                        ))
                        .child(ui_button_with_icon(
                            Icon::Radio,
                            "新建 Telnet",
                            ButtonVariant::Outline,
                            move || {
                                dialog.set(Some(DialogState { editing: None, default_protocol: Protocol::TELNET }));
                            },
                        ))
                        .child(ui_button_with_icon(
                            Icon::Cpu,
                            "打开串口",
                            ButtonVariant::Outline,
                            move || {
                                dialog.set(Some(DialogState { editing: None, default_protocol: Protocol::SERIAL }));
                            },
                        )),
                );

            if has_recent {
                col = col
                    .child(
                        view()
                            .w(px(460.0))
                            .mt(px(12.0))
                            .child(
                                text("快速连接")
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.muted_foreground),
                            ),
                    )
                    .child(quick);
            }

            col = col.child(
                view()
                    .mt(px(12.0))
                    .flex_col()
                    .items_center()
                    .gap(px(3.0))
                    .child(
                        text("快捷键：Ctrl+Shift+F 标签内搜索 · Ctrl+Shift+D 左右分屏")
                            .text_size(px(11.5))
                            .text_color(t.muted_foreground),
                    )
                    .child(
                        text("Ctrl+Shift+C/V 复制粘贴 · Ctrl+滚轮 缩放字体")
                            .text_size(px(11.5))
                            .text_color(t.muted_foreground),
                    ),
            );

            view().flex_1().h_full().items_center().justify_center().bg(t.background).child(col)
        }
    };

    // ---------------- workspace ----------------
    let workspace = {
        let handle_shortcut = handle_shortcut.clone();
        let welcome = welcome.clone();
        let t = t.clone();
        move || {
            let current = active_tab
                .get()
                .and_then(|id| tabs.get().into_iter().find(|tb| tb.id == id));
            let Some(tab) = current else {
                return welcome().into_element();
            };
            let tab_id = tab.id.clone();

            let make_pane = |pane: Arc<PaneController>, idx: u8| {
                let is_active = signal(tab.active_pane == idx);
                let tid = tab_id.clone();
                let pane_rec = pane.clone();
                let sh = handle_shortcut.clone();
                let auto_copy_cfg = config;
                let view_el = terminal_view(TerminalViewProps {
                    pane: pane.clone(),
                    font_size,
                    tick,
                    focus_token,
                    active: is_active,
                    on_activate: Rc::new(move || {
                        tabs.update(|list| {
                            if let Some(tb) = list.iter_mut().find(|x| x.id == tid) {
                                tb.active_pane = idx;
                            }
                        });
                    }),
                    on_shortcut: sh,
                    on_auto_copy: Rc::new(move |txt: String| {
                        if auto_copy_cfg.get_untracked().auto_copy_on_select {
                            let _ = set_clipboard_text(txt);
                        }
                    }),
                });

                let t_banner = t.clone();
                view()
                    .flex_1()
                    .h_full()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .flex_col()
                    .child(dynamic(move || {
                        tick.get();
                        if pane_rec.state() == SessionState::Disconnected {
                            let p2 = pane_rec.clone();
                            view()
                                .px(px(12.0))
                                .py(px(6.0))
                                .bg(t_banner.muted)
                                .border_b(px(1.0))
                                .border_color(t_banner.border)
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    text(format!("连接已断开：{}", pane_rec.status()))
                                        .text_size(px(12.0))
                                        .text_color(t_banner.foreground),
                                )
                                .child(ui_button("重新连接", ButtonVariant::Primary, move || {
                                    p2.reconnect();
                                }))
                                .into_element()
                        } else {
                            view().into_element()
                        }
                    }))
                    .child(view_el)
            };

            let mut panes = view()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .flex_row()
                .child(make_pane(tab.primary.clone(), 0));
            if let Some(sec) = tab.secondary.clone() {
                panes = panes
                    .child(view().w(px(1.0)).h_full().bg(t.border))
                    .child(make_pane(sec, 1));
            }

            let mut outer = view().flex_1().h_full().min_w(px(0.0)).min_h(px(0.0)).flex_col();
            if tab.search_visible {
                let q = signal(tab.search_query.clone());
                let p_search = tab.active();
                let p_prev = p_search.clone();
                let p_next = p_search.clone();
                let p_close = p_search.clone();
                let tid_q = tab_id.clone();
                let tid_close = tab_id.clone();
                let bar = view()
                    .h(px(40.0))
                    .px(px(10.0))
                    .bg(t.card)
                    .border_b(px(1.0))
                    .border_color(t.border)
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        base_input()
                            .w(px(240.0))
                            .h(px(28.0))
                            .px(px(8.0))
                            .rounded(radius_control())
                            .border(px(1.0))
                            .border_color(t.input)
                            .bg(t.background)
                            .text_size(px(12.5))
                            .text_color(t.foreground)
                            .placeholder("在当前终端缓冲区中搜索…")
                            .placeholder_color(move || resolve_hsla(theme().muted_foreground))
                            .value(move || q.get())
                            .on_change(move |v: &str| {
                                q.set(v.to_string());
                                p_search.set_search(v);
                                let tid_q = tid_q.clone();
                                tabs.update(|list| {
                                    if let Some(tb) = list.iter_mut().find(|x| x.id == tid_q) {
                                        tb.search_query = v.to_string();
                                    }
                                });
                                tick.update(|x| *x += 1);
                            }),
                    )
                    .child(ui_row_icon_button(Icon::ChevronUp, "上一处", false, move || {
                        p_prev.prev_search();
                        tick.update(|x| *x += 1);
                    }))
                    .child(ui_row_icon_button(Icon::ChevronDown, "下一处", false, move || {
                        p_next.next_search();
                        tick.update(|x| *x += 1);
                    }))
                    .child(ui_row_icon_button(Icon::X, "关闭搜索", false, move || {
                        p_close.set_search("");
                        let tid_close = tid_close.clone();
                        tabs.update(|list| {
                            if let Some(tb) = list.iter_mut().find(|x| x.id == tid_close) {
                                tb.search_visible = false;
                                tb.search_query.clear();
                            }
                        });
                    }));
                outer = outer.child(bar);
            }
            outer.child(panes).into_element()
        }
    };

    // ---------------- root ----------------
    let content = {
        let store = config_store.clone();
        let creds = credentials.clone();
        let open_session = open_session.clone();
        let save_config = save_config.clone();
        let toolbar = toolbar.clone();
        let sidebar = sidebar.clone();
        let workspace = workspace.clone();
        let t = t.clone();
        move || {
            let mut root = view()
                .size_full()
                .relative()
                .flex_col()
                .bg(t.background)
                .child(dynamic(toolbar.clone()))
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .flex_row()
                        .child(dynamic(sidebar.clone()))
                        .child(dynamic(workspace.clone())),
                );

            if let Some(d) = dialog.get() {
                let store_s = store.clone();
                let open_s = open_session.clone();
                root = root.child(session_dialog(
                    d.editing,
                    d.default_protocol,
                    creds.clone(),
                    Rc::new(move || dialog.set(None)),
                    Rc::new(move |prof, connect| {
                        let mut list = sessions.get_untracked();
                        if let Some(slot) = list.iter_mut().find(|x| x.id == prof.id) {
                            *slot = prof.clone();
                        } else {
                            list.push(prof.clone());
                        }
                        store_s.save_sessions(&list);
                        sessions.set(list);
                        dialog.set(None);
                        if connect {
                            open_s(prof);
                        }
                    }),
                ));
            }

            if settings_open.get() {
                let save = save_config.clone();
                root = root.child(settings_dialog(
                    config,
                    Rc::new(move |next| save(next)),
                    Rc::new(move || settings_open.set(false)),
                ));
            }
            root
        }
    };

    app_window().id("main").content(move || dynamic(content.clone()))
}
