use crate::storage::config::{AppConfig, ThemeMode};
use crate::storage::credentials::CredentialStore;
use crate::storage::sessions::{SessionSpec, SessionStore, SessionType};
use crate::ui::font_dialog::{FontDialog, FontDialogEvent};
use crate::ui::session_dialog::{SessionDialog, SessionDialogEvent};
use crate::ui::terminal_view::{TerminalView, TerminalViewEvent};
use crate::ui::text_input::{TextInput, TextInputEvent};
use crate::ui::theme::UiPalette;
use gpui::{
    div, prelude::*, px, Context, Entity, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    MouseMoveEvent, MouseUpEvent, SharedString, Window, WindowAppearance,
};

struct TabItem {
    id: u64,
    session_type: SessionType,
    title: String,
    connected: bool,
    view: Entity<TerminalView>,
}

pub struct MainWindow {
    focus_handle: FocusHandle,
    config: AppConfig,
    store: SessionStore,
    palette: UiPalette,
    tabs: Vec<TabItem>,
    active_tab_id: Option<u64>,
    split_tab_id: Option<u64>,
    focused_tab_id: Option<u64>,
    next_tab_id: u64,
    sidebar_filter: Entity<TextInput>,
    filter_text: String,
    resizing_sidebar: bool,
    session_dialog: Option<Entity<SessionDialog>>,
    font_dialog: Option<Entity<FontDialog>>,
}

impl Focusable for MainWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl MainWindow {
    pub fn new(
        theme_override: Option<ThemeMode>,
        initial_targets: Vec<SessionSpec>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut config = AppConfig::load();
        if let Some(m) = theme_override {
            config.theme_mode = m;
        }
        let system_dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let palette = UiPalette::for_dark(config.theme_mode.resolve_dark(system_dark));
        let store = SessionStore::load();

        let sidebar_filter = cx.new(|cx| TextInput::new("筛选会话...", "", false, palette, cx));
        cx.subscribe(&sidebar_filter, |this, _, ev, cx| {
            if let TextInputEvent::Changed(text) = ev {
                this.filter_text = text.to_lowercase();
                cx.notify();
            }
        })
        .detach();

        // Periodically re-evaluate Auto (schedule) & System theme every 30s
        cx.spawn(async move |weak, cx| loop {
            smol::Timer::after(std::time::Duration::from_secs(30)).await;
            let alive = weak
                .update(cx, |this, cx| {
                    if matches!(this.config.theme_mode, ThemeMode::Auto) {
                        let dark = this.config.theme_mode.resolve_dark(this.palette.is_dark);
                        if dark != this.palette.is_dark {
                            this.apply_palette(UiPalette::for_dark(dark), cx);
                        }
                    }
                    true
                })
                .unwrap_or(false);
            if !alive {
                break;
            }
        })
        .detach();

        let mut mw = Self {
            focus_handle: cx.focus_handle(),
            config,
            store,
            palette,
            tabs: Vec::new(),
            active_tab_id: None,
            split_tab_id: None,
            focused_tab_id: None,
            next_tab_id: 1,
            sidebar_filter,
            filter_text: String::new(),
            resizing_sidebar: false,
            session_dialog: None,
            font_dialog: None,
        };

        for spec in initial_targets {
            mw.open_session(spec, window, cx);
        }

        mw
    }

    fn apply_palette(&mut self, palette: UiPalette, cx: &mut Context<Self>) {
        self.palette = palette;
        self.sidebar_filter.update(cx, |inp, cx| inp.set_palette(palette, cx));
        for tab in &self.tabs {
            tab.view.update(cx, |v, cx| {
                v.set_appearance(
                    self.config.terminal_font_family.clone(),
                    self.config.terminal_font_size,
                    self.config.auto_copy_selection,
                    palette,
                    cx,
                );
            });
        }
        cx.notify();
    }

    fn cycle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config.theme_mode = self.config.theme_mode.next();
        let _ = self.config.save();
        let system_dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let dark = self.config.theme_mode.resolve_dark(system_dark);
        self.apply_palette(UiPalette::for_dark(dark), cx);
    }

    fn update_font_size(&mut self, new_size: f32, cx: &mut Context<Self>) {
        self.config.terminal_font_size = new_size.clamp(8.0, 36.0);
        let _ = self.config.save();
        self.apply_palette(self.palette, cx);
    }

    fn open_session(&mut self, spec: SessionSpec, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let title = spec.display_name();
        let session_type = spec.session_type;

        let view = cx.new(|cx| {
            TerminalView::new(
                spec,
                self.config.terminal_font_family.clone(),
                self.config.terminal_font_size,
                self.config.auto_copy_selection,
                self.config.scrollback_lines,
                self.palette,
                cx,
            )
        });

        cx.subscribe(&view, move |this, _v, ev, cx| match ev {
            TerminalViewEvent::TitleChanged(new_title) => {
                if let Some(t) = this.tabs.iter_mut().find(|t| t.id == id) {
                    t.title = new_title.clone();
                    cx.notify();
                }
            }
            TerminalViewEvent::ConnectionStateChanged(connected) => {
                if let Some(t) = this.tabs.iter_mut().find(|t| t.id == id) {
                    t.connected = *connected;
                    cx.notify();
                }
            }
            TerminalViewEvent::FontSizeDelta(delta) => {
                this.update_font_size(this.config.terminal_font_size + *delta, cx);
            }
            TerminalViewEvent::Focused => {
                this.focused_tab_id = Some(id);
                cx.notify();
            }
        })
        .detach();

        let fh = view.read(cx).focus_handle(cx);
        self.tabs.push(TabItem {
            id,
            session_type,
            title,
            connected: true,
            view,
        });
        self.active_tab_id = Some(id);
        self.focused_tab_id = Some(id);
        window.focus(&fh, cx);
        cx.notify();
    }

    fn close_tab(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pos) = self.tabs.iter().position(|t| t.id == id) {
            let removed = self.tabs.remove(pos);
            removed.view.update(cx, |v, _| v.close_transport());
            if self.split_tab_id == Some(id) {
                self.split_tab_id = None;
            }
            if self.active_tab_id == Some(id) {
                self.active_tab_id = self
                    .tabs
                    .get(pos.saturating_sub(1))
                    .or_else(|| self.tabs.first())
                    .map(|t| t.id);
                if self.active_tab_id == self.split_tab_id {
                    self.split_tab_id = None;
                }
            }
            self.focused_tab_id = self.active_tab_id;
            if let Some(active_id) = self.active_tab_id {
                if let Some(tab) = self.tabs.iter().find(|t| t.id == active_id) {
                    let fh = tab.view.read(cx).focus_handle(cx);
                    window.focus(&fh, cx);
                }
            }
            cx.notify();
        }
    }

    fn toggle_split(&mut self, cx: &mut Context<Self>) {
        if self.split_tab_id.is_some() {
            self.split_tab_id = None;
        } else if self.tabs.len() >= 2 {
            let active = self.active_tab_id;
            let other = self.tabs.iter().find(|t| Some(t.id) != active).map(|t| t.id);
            self.split_tab_id = other;
        }
        cx.notify();
    }

    fn active_terminal_view(&self) -> Option<Entity<TerminalView>> {
        let target_id = self.focused_tab_id.or(self.active_tab_id)?;
        self.tabs.iter().find(|t| t.id == target_id).map(|t| t.view.clone())
    }

    fn open_session_dialog_with_window(
        &mut self,
        existing: Option<SessionSpec>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = cx.new(|cx| SessionDialog::new(existing, self.palette, cx));
        cx.subscribe_in(&dialog, window, |this, _, ev, window, cx| {
            let event = ev.clone();
            this.session_dialog = None;
            match event {
                SessionDialogEvent::Cancel => {}
                SessionDialogEvent::SaveOnly(spec) => {
                    this.persist_session_and_cred(&spec);
                }
                SessionDialogEvent::ConnectOnly(spec) => {
                    this.open_session(spec, window, cx);
                }
                SessionDialogEvent::SaveAndConnect(spec) => {
                    this.persist_session_and_cred(&spec);
                    this.open_session(spec, window, cx);
                }
            }
            cx.notify();
        })
        .detach();
        self.session_dialog = Some(dialog);
        cx.notify();
    }

    fn open_font_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = cx.new(|cx| {
            FontDialog::new(
                &self.config.terminal_font_family,
                self.config.terminal_font_size,
                self.config.auto_copy_selection,
                self.palette,
                cx,
            )
        });
        cx.subscribe_in(&dialog, window, |this, _, ev, _window, cx| {
            let event = ev.clone();
            this.font_dialog = None;
            if let FontDialogEvent::Apply {
                font_family,
                font_size,
                auto_copy,
            } = event
            {
                this.config.terminal_font_family = font_family;
                this.config.terminal_font_size = font_size;
                this.config.auto_copy_selection = auto_copy;
                let _ = this.config.save();
                this.apply_palette(this.palette, cx);
            }
            cx.notify();
        })
        .detach();
        self.font_dialog = Some(dialog);
        cx.notify();
    }

    fn persist_session_and_cred(&mut self, spec: &SessionSpec) {
        if spec.save_password {
            if !spec.password.is_empty() {
                let _ = CredentialStore::store(&spec.credential_key(), &spec.password);
            }
        } else {
            let _ = CredentialStore::remove(&spec.credential_key());
        }
        let _ = self.store.upsert(spec.clone());
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let ctrl = ks.modifiers.control;
        let shift = ks.modifiers.shift;

        if ctrl && shift {
            match ks.key.to_ascii_lowercase().as_str() {
                "n" => {
                    self.open_session_dialog_with_window(None, window, cx);
                    cx.stop_propagation();
                    return;
                }
                "w" => {
                    if let Some(id) = self.focused_tab_id.or(self.active_tab_id) {
                        self.close_tab(id, window, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                "c" => {
                    if let Some(v) = self.active_terminal_view() {
                        v.update(cx, |tv, cx| tv.copy_selection(cx));
                    }
                    cx.stop_propagation();
                    return;
                }
                "v" => {
                    if let Some(v) = self.active_terminal_view() {
                        v.update(cx, |tv, cx| tv.paste_clipboard(cx));
                    }
                    cx.stop_propagation();
                    return;
                }
                "f" => {
                    if let Some(v) = self.active_terminal_view() {
                        v.update(cx, |tv, cx| tv.toggle_search(window, cx));
                    }
                    cx.stop_propagation();
                    return;
                }
                "d" => {
                    self.toggle_split(cx);
                    cx.stop_propagation();
                    return;
                }
                _ => {}
            }
        }

        if ctrl && !shift {
            match ks.key.as_str() {
                "+" | "=" => {
                    self.update_font_size(self.config.terminal_font_size + 1.0, cx);
                    cx.stop_propagation();
                }
                "-" => {
                    self.update_font_size(self.config.terminal_font_size - 1.0, cx);
                    cx.stop_propagation();
                }
                "0" => {
                    self.update_font_size(13.5, cx);
                    cx.stop_propagation();
                }
                _ => {}
            }
        }
    }

    fn badge_colors(&self, ty: SessionType) -> (gpui::Hsla, gpui::Hsla) {
        let p = self.palette;
        match ty {
            SessionType::Ssh => (p.badge_ssh_bg, p.badge_ssh_fg),
            SessionType::Telnet => (p.badge_telnet_bg, p.badge_telnet_fg),
            SessionType::Serial => (p.badge_serial_bg, p.badge_serial_fg),
        }
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // React to OS theme change when in System mode
        if self.config.theme_mode == ThemeMode::System {
            let sys_dark = matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            );
            if sys_dark != self.palette.is_dark {
                self.apply_palette(UiPalette::for_dark(sys_dark), cx);
            }
        }

        let p = self.palette;

        let filtered_sessions: Vec<SessionSpec> = self
            .store
            .sessions()
            .iter()
            .filter(|s| {
                if self.filter_text.is_empty() {
                    return true;
                }
                s.display_name().to_lowercase().contains(&self.filter_text)
                    || s.summary().to_lowercase().contains(&self.filter_text)
            })
            .cloned()
            .collect();

        let active_view = self
            .active_tab_id
            .and_then(|id| self.tabs.iter().find(|t| t.id == id))
            .map(|t| t.view.clone());
        let split_view = self
            .split_tab_id
            .and_then(|id| self.tabs.iter().find(|t| t.id == id))
            .map(|t| t.view.clone());

        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(p.window_bg)
            .text_color(p.text_primary)
            .font_family("JetBrains Mono NL")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
                if this.resizing_sidebar {
                    let w = f32::from(ev.position.x).clamp(160.0, 520.0);
                    this.config.sidebar_width = w;
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, _| {
                if this.resizing_sidebar {
                    this.resizing_sidebar = false;
                    let _ = this.config.save();
                }
            }))
            // Top bar
            .child(
                div()
                    .h(px(42.0))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .bg(p.topbar_bg)
                    .border_b_1()
                    .border_color(p.border)
                    // Sidebar toggle
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(5.0))
                            .rounded(px(6.0))
                            .bg(p.panel_bg)
                            .hover(|s| s.bg(p.panel_hover))
                            .border_1()
                            .border_color(p.border)
                            .text_size(px(12.0))
                            .text_color(p.text_primary)
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.config.sidebar_visible = !this.config.sidebar_visible;
                                    let _ = this.config.save();
                                    cx.notify();
                                }),
                            )
                            .child(if self.config.sidebar_visible { "◧ 会话" } else { "◨ 会话" }),
                    )
                    // New session button
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(6.0))
                            .bg(p.accent)
                            .hover(|s| s.bg(p.accent_hover))
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.accent_fg)
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.open_session_dialog_with_window(None, window, cx);
                                }),
                            )
                            .child("+ 新建"),
                    )
                    // Tab strip
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .overflow_hidden()
                            .children(self.tabs.iter().map(|tab| {
                                let id = tab.id;
                                let is_active = self.active_tab_id == Some(id);
                                let is_split = self.split_tab_id == Some(id);
                                let (bg_b, fg_b) = self.badge_colors(tab.session_type);
                                let label = if tab.connected {
                                    tab.title.clone()
                                } else {
                                    format!("{} (已断开)", tab.title)
                                };

                                div()
                                    .h(px(30.0))
                                    .max_w(px(220.0))
                                    .px(px(8.0))
                                    .rounded(px(6.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .bg(if is_active {
                                        p.panel_active
                                    } else if is_split {
                                        p.panel_hover
                                    } else {
                                        gpui::transparent_black()
                                    })
                                    .border_1()
                                    .border_color(if is_active {
                                        p.accent
                                    } else if is_split {
                                        p.border
                                    } else {
                                        gpui::transparent_black()
                                    })
                                    .hover(|s| s.bg(p.panel_hover))
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            this.active_tab_id = Some(id);
                                            this.focused_tab_id = Some(id);
                                            if this.split_tab_id == Some(id) {
                                                this.split_tab_id = None;
                                            }
                                            if let Some(t) = this.tabs.iter().find(|t| t.id == id) {
                                                let fh = t.view.read(cx).focus_handle(cx);
                                                window.focus(&fh, cx);
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .child(
                                        div()
                                            .px(px(4.0))
                                            .py(px(1.0))
                                            .rounded(px(3.0))
                                            .bg(bg_b)
                                            .text_size(px(10.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg_b)
                                            .child(tab.session_type.badge()),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .overflow_hidden()
                                            .text_size(px(12.0))
                                            .font_weight(if is_active {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::NORMAL
                                            })
                                            .text_color(if tab.connected {
                                                p.text_primary
                                            } else {
                                                p.danger
                                            })
                                            .child(SharedString::from(label)),
                                    )
                                    .child(
                                        div()
                                            .px(px(4.0))
                                            .rounded(px(4.0))
                                            .text_size(px(11.0))
                                            .text_color(p.text_muted)
                                            .hover(|s| s.bg(p.danger_bg).text_color(p.danger))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, window, cx| {
                                                    this.close_tab(id, window, cx);
                                                    cx.stop_propagation();
                                                }),
                                            )
                                            .child("✕"),
                                    )
                            })),
                    )
                    // Right toolbar actions: Search, Split, Font, Theme
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .when(self.active_tab_id.is_some(), |el| {
                                el.child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(5.0))
                                        .bg(p.panel_bg)
                                        .hover(|s| s.bg(p.panel_hover))
                                        .border_1()
                                        .border_color(p.border)
                                        .text_size(px(11.5))
                                        .text_color(p.text_secondary)
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, window, cx| {
                                                if let Some(v) = this.active_terminal_view() {
                                                    v.update(cx, |tv, cx| tv.toggle_search(window, cx));
                                                }
                                            }),
                                        )
                                        .child("搜索"),
                                )
                            })
                            .when(self.tabs.len() >= 2, |el| {
                                let active = self.split_tab_id.is_some();
                                el.child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(5.0))
                                        .bg(if active { p.accent } else { p.panel_bg })
                                        .border_1()
                                        .border_color(if active { p.accent } else { p.border })
                                        .text_size(px(11.5))
                                        .text_color(if active { p.accent_fg } else { p.text_secondary })
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.toggle_split(cx);
                                            }),
                                        )
                                        .child("分屏"),
                                )
                            })
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(p.panel_bg)
                                    .hover(|s| s.bg(p.panel_hover))
                                    .border_1()
                                    .border_color(p.border)
                                    .text_size(px(11.5))
                                    .text_color(p.text_secondary)
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            this.open_font_dialog(window, cx);
                                        }),
                                    )
                                    .child(format!("字体 {:.0}", self.config.terminal_font_size)),
                            )
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(p.panel_bg)
                                    .hover(|s| s.bg(p.panel_hover))
                                    .border_1()
                                    .border_color(p.border)
                                    .text_size(px(11.5))
                                    .text_color(p.text_secondary)
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            this.cycle_theme(window, cx);
                                        }),
                                    )
                                    .child(format!("主题: {}", self.config.theme_mode.label())),
                            ),
                    ),
            )
            // Body: Sidebar + Splitter + Terminal Workspace
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .when(self.config.sidebar_visible, |el| {
                        el.child(
                            div()
                                .w(px(self.config.sidebar_width))
                                .h_full()
                                .flex()
                                .flex_col()
                                .bg(p.sidebar_bg)
                                .border_r_1()
                                .border_color(p.border)
                                .p(px(10.0))
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(p.text_secondary)
                                                .child(format!(
                                                    "已保存会话 ({})",
                                                    self.store.sessions().len()
                                                )),
                                        ),
                                )
                                .child(self.sidebar_filter.clone())
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(5.0))
                                        .overflow_hidden()
                                        .when(filtered_sessions.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .pt(px(24.0))
                                                    .flex()
                                                    .flex_col()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .text_size(px(12.0))
                                                    .text_color(p.text_muted)
                                                    .child("暂无会话")
                                                    .child("点击左上角「+ 新建」添加"),
                                            )
                                        })
                                        .children(filtered_sessions.into_iter().map(|spec| {
                                            let spec_connect = spec.clone();
                                            let spec_edit = spec.clone();
                                            let id_delete = spec.id.clone();
                                            let (bg_b, fg_b) = self.badge_colors(spec.session_type);

                                            div()
                                                .px(px(9.0))
                                                .py(px(8.0))
                                                .rounded(px(7.0))
                                                .bg(p.panel_bg)
                                                .hover(|s| s.bg(p.panel_hover))
                                                .border_1()
                                                .border_color(p.border)
                                                .flex()
                                                .flex_col()
                                                .gap(px(4.0))
                                                .cursor_pointer()
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, ev: &gpui::MouseDownEvent, window, cx| {
                                                        if ev.click_count >= 2 {
                                                            this.open_session(spec_connect.clone(), window, cx);
                                                        }
                                                    }),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap(px(6.0))
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(6.0))
                                                                .overflow_hidden()
                                                                .child(
                                                                    div()
                                                                        .px(px(5.0))
                                                                        .py(px(1.0))
                                                                        .rounded(px(4.0))
                                                                        .bg(bg_b)
                                                                        .text_size(px(10.0))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(fg_b)
                                                                        .child(spec.session_type.badge()),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .text_size(px(12.5))
                                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                                        .text_color(p.text_primary)
                                                                        .child(SharedString::from(spec.display_name())),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(3.0))
                                                                .child(
                                                                    div()
                                                                        .px(px(5.0))
                                                                        .py(px(1.0))
                                                                        .rounded(px(4.0))
                                                                        .text_size(px(11.0))
                                                                        .text_color(p.text_muted)
                                                                        .hover(|s| s.bg(p.panel_active).text_color(p.text_primary))
                                                                        .on_mouse_down(
                                                                            MouseButton::Left,
                                                                            cx.listener(move |this, _, window, cx| {
                                                                                this.open_session_dialog_with_window(
                                                                                    Some(spec_edit.clone()),
                                                                                    window,
                                                                                    cx,
                                                                                );
                                                                                cx.stop_propagation();
                                                                            }),
                                                                        )
                                                                        .child("改"),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .px(px(5.0))
                                                                        .py(px(1.0))
                                                                        .rounded(px(4.0))
                                                                        .text_size(px(11.0))
                                                                        .text_color(p.text_muted)
                                                                        .hover(|s| s.bg(p.danger_bg).text_color(p.danger))
                                                                        .on_mouse_down(
                                                                            MouseButton::Left,
                                                                            cx.listener(move |this, _, _, cx| {
                                                                                if let Ok(Some(removed)) = this.store.remove(&id_delete) {
                                                                                    let _ = CredentialStore::remove(&removed.credential_key());
                                                                                }
                                                                                cx.notify();
                                                                                cx.stop_propagation();
                                                                            }),
                                                                        )
                                                                        .child("删"),
                                                                ),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(p.text_muted)
                                                        .child(SharedString::from(spec.summary())),
                                                )
                                        })),
                                ),
                        )
                        // Drag resize handle
                        .child(
                            div()
                                .w(px(4.0))
                                .h_full()
                                .cursor_col_resize()
                                .hover(|s| s.bg(p.accent))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, _| {
                                        this.resizing_sidebar = true;
                                    }),
                                ),
                        )
                    })
                    // Workspace area
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .flex()
                            .when_some(active_view.clone(), |el, primary| {
                                el.child(div().flex_1().min_w(px(0.0)).h_full().child(primary))
                                    .when_some(split_view.clone(), |el, secondary| {
                                        el.child(div().w(px(2.0)).h_full().bg(p.border))
                                            .child(div().flex_1().min_w(px(0.0)).h_full().child(secondary))
                                    })
                            })
                            .when(active_view.is_none(), |el| {
                                el.items_center().justify_center().child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .items_center()
                                        .gap(px(14.0))
                                        .p(px(32.0))
                                        .rounded(px(14.0))
                                        .bg(p.panel_bg)
                                        .border_1()
                                        .border_color(p.border)
                                        .child(
                                            div()
                                                .text_size(px(22.0))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(p.text_primary)
                                                .child("VoiletXterm"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .text_color(p.text_secondary)
                                                .child("Rust + GPUI 跨平台 SSH / Telnet / 串口终端工作台"),
                                        )
                                        .child(
                                            div()
                                                .pt(px(6.0))
                                                .flex()
                                                .gap(px(10.0))
                                                .child(
                                                    div()
                                                        .px(px(16.0))
                                                        .py(px(8.0))
                                                        .rounded(px(7.0))
                                                        .bg(p.accent)
                                                        .hover(|s| s.bg(p.accent_hover))
                                                        .text_size(px(13.0))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(p.accent_fg)
                                                        .cursor_pointer()
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(|this, _, window, cx| {
                                                                this.open_session_dialog_with_window(None, window, cx);
                                                            }),
                                                        )
                                                        .child("新建会话 (Ctrl+Shift+N)"),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .pt(px(6.0))
                                                .text_size(px(11.5))
                                                .text_color(p.text_muted)
                                                .child("Ctrl+Shift+C/V 复制粘贴 · Ctrl+Shift+F 搜索 · Ctrl+Shift+D 分屏 · 断线按 r 重连"),
                                        ),
                                )
                            }),
                    ),
            )
            .when_some(self.session_dialog.clone(), |el, dlg| el.child(dlg))
            .when_some(self.font_dialog.clone(), |el, dlg| el.child(dlg))
    }
}
