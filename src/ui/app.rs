//! Main window: toolbar, tabs, session sidebar, terminal workspace, dialogs.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use nsh_base::input;
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

use crate::controller::{PaneController, SessionState};
use crate::credentials::CredentialStore;
use crate::model::{AppConfig, Protocol, SeedPalette, SerialFlowControl, SerialParity, SessionProfile, ThemeMode, APP_NAME, VERSION};
use crate::storage::ConfigStore;
use crate::transport::list_serial_ports;
use crate::ui::terminal_view::{terminal_view, AppShortcut, TerminalViewProps};
use crate::ui::theme::{c, colors, is_dark, local_hour, terminal_palette, with_alpha, Colors};

#[derive(Default, Clone)]
pub struct LaunchOptions {
    pub theme_override: Option<ThemeMode>,
    pub initial_sessions: Vec<SessionProfile>,
}

static LAUNCH: OnceLock<LaunchOptions> = OnceLock::new();

pub fn set_launch_options(opts: LaunchOptions) {
    let _ = LAUNCH.set(opts);
}

fn launch_options() -> LaunchOptions {
    LAUNCH.get().cloned().unwrap_or_default()
}

#[derive(Clone)]
struct Tab {
    id: String,
    primary: Arc<PaneController>,
    secondary: Option<Arc<PaneController>>,
    active_pane: usize,
    search_visible: bool,
    search_query: String,
}

impl PartialEq for Tab {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.active_pane == other.active_pane
            && self.search_visible == other.search_visible
            && self.search_query == other.search_query
            && std::sync::Arc::ptr_eq(&self.primary, &other.primary)
            && match (&self.secondary, &other.secondary) {
                (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

impl Tab {
    fn active(&self) -> Arc<PaneController> {
        match (&self.secondary, self.active_pane) {
            (Some(s), 1) => s.clone(),
            _ => self.primary.clone(),
        }
    }
    fn title(&self) -> String {
        self.primary.title()
    }
    fn disconnected(&self) -> bool {
        self.active().state() == SessionState::Disconnected
    }
}

#[derive(Clone, PartialEq)]
struct DialogState {
    editing: Option<SessionProfile>,
    default_protocol: Protocol,
}

fn icon(path: &'static str, size: f32, color: impl Fn() -> Rgba + 'static) -> impl IntoElement {
    let p = nsh_core::canvas::svg_path(path);
    canvas(move || {
        Painter::new()
            .scale(size / 24.0, size / 24.0)
            .fill_color(color())
            .fill_path(&p, nsh_core::canvas::FillRule::NonZero)
    })
    .w(px(size))
    .h(px(size))
    .flex_shrink(0.0)
}

// Material Symbols (rounded-ish) 24px paths.
const IC_MENU: &str = "M3 18h18v-2H3v2zm0-5h18v-2H3v2zm0-7v2h18V6H3z";
const IC_ADD: &str = "M19 13h-6v6h-2v-6H5v-2h6V5h2v6h6v2z";
const IC_CLOSE: &str = "M19 6.41L17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z";
const IC_COPY: &str = "M16 1H4c-1.1 0-2 .9-2 2v14h2V3h12V1zm3 4H8c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h11c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2zm0 16H8V7h11v14z";
const IC_PASTE: &str = "M19 2h-4.18C14.4.84 13.3 0 12 0c-1.3 0-2.4.84-2.82 2H5c-1.1 0-2 .9-2 2v16c0 1.1.9 2 2 2h14c1.1 0 2-.9 2-2V4c0-1.1-.9-2-2-2zm-7 0c.55 0 1 .45 1 1s-.45 1-1 1-1-.45-1-1 .45-1 1-1zm7 18H5V4h2v3h10V4h2v16z";
const IC_SEARCH: &str = "M15.5 14h-.79l-.28-.27C15.41 12.59 16 11.11 16 9.5 16 5.91 13.09 3 9.5 3S3 5.91 3 9.5 5.91 16 9.5 16c1.61 0 3.09-.59 4.23-1.57l.27.28v.79l5 4.99L20.49 19l-4.99-5zm-6 0C7.01 14 5 11.99 5 9.5S7.01 5 9.5 5 14 7.01 14 9.5 11.99 14 9.5 14z";
const IC_SPLIT: &str = "M3 5v14h18V5H3zm8 12H5V7h6v10zm8 0h-6V7h6v10z";
const IC_SETTINGS: &str = "M19.14 12.94c.04-.3.06-.61.06-.94 0-.32-.02-.64-.07-.94l2.03-1.58c.18-.14.23-.41.12-.61l-1.92-3.32c-.12-.22-.37-.29-.59-.22l-2.39.96c-.5-.38-1.03-.7-1.62-.94l-.36-2.54c-.04-.24-.24-.41-.48-.41h-3.84c-.24 0-.43.17-.47.41l-.36 2.54c-.59.24-1.13.57-1.62.94l-2.39-.96c-.22-.08-.47 0-.59.22L2.74 8.87c-.12.21-.08.47.12.61l2.03 1.58c-.05.3-.09.63-.09.94s.02.64.07.94l-2.03 1.58c-.18.14-.23.41-.12.61l1.92 3.32c.12.22.37.29.59.22l2.39-.96c.5.38 1.03.7 1.62.94l.36 2.54c.05.24.24.41.48.41h3.84c.24 0 .44-.17.47-.41l.36-2.54c.59-.24 1.13-.56 1.62-.94l2.39.96c.22.08.47 0 .59-.22l1.92-3.32c.12-.22.07-.47-.12-.61l-2.01-1.58zM12 15.6c-1.98 0-3.6-1.62-3.6-3.6s1.62-3.6 3.6-3.6 3.6 1.62 3.6 3.6-1.62 3.6-3.6 3.6z";
const IC_UP: &str = "M7.41 15.41L12 10.83l4.59 4.58L18 14l-6-6-6 6z";
const IC_DOWN: &str = "M7.41 8.59L12 13.17l4.59-4.58L18 10l-6 6-6-6z";
const IC_PLAY: &str = "M8 5v14l11-7z";
const IC_EDIT: &str = "M3 17.25V21h3.75L17.81 9.94l-3.75-3.75L3 17.25zM20.71 7.04c.39-.39.39-1.02 0-1.41l-2.34-2.34c-.39-.39-1.02-.39-1.41 0l-1.83 1.83 3.75 3.75 1.83-1.83z";
const IC_DELETE: &str = "M6 19c0 1.1.9 2 2 2h8c1.1 0 2-.9 2-2V7H6v12zM19 4h-3.5l-1-1h-5l-1 1H5v2h14V4z";
const IC_TERMINAL: &str = "M20 4H4c-1.1 0-2 .9-2 2v12c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V6c0-1.1-.9-2-2-2zm0 14H4V8h16v10zm-2-1h-6v-2h6v2zM7.5 17l-1.41-1.41L8.67 13l-2.59-2.59L7.5 9l4 4-4 4z";

#[derive(Clone, Copy, PartialEq)]
enum ButtonKind {
    Filled,
    Tonal,
    Outlined,
    Text,
}

fn button(label: impl Into<String>, kind: ButtonKind, cols: Signal<Colors>, on_click: impl Fn() + 'static) -> impl IntoElement {
    let label = label.into();
    type Paint = Box<dyn Fn() -> Rgba>;
    let (bg, fg, border): (Paint, Paint, bool) = match kind {
        ButtonKind::Filled => (
            Box::new(move || c(cols.get().primary)),
            Box::new(move || c(cols.get().on_primary)),
            false,
        ),
        ButtonKind::Tonal => (
            Box::new(move || c(cols.get().secondary_container)),
            Box::new(move || c(cols.get().on_secondary_container)),
            false,
        ),
        ButtonKind::Outlined => (
            Box::new(move || with_alpha(0x000000, 0)),
            Box::new(move || c(cols.get().primary)),
            true,
        ),
        ButtonKind::Text => (
            Box::new(move || with_alpha(0x000000, 0)),
            Box::new(move || c(cols.get().primary)),
            false,
        ),
    };
    let overlay = move || cols.get().on_surface;
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .h(px(38.0))
        .px(px(18.0))
        .rounded(px(19.0))
        .bg(bg)
        .when_border(border, move || c(cols.get().outline))
        .cursor_pointer()
        .hover(move |s| s.bg(with_alpha_of(overlay(), 0.10)))
        .active(move |s| s.bg(with_alpha_of(overlay(), 0.18)))
        .on_press(move |_: &PressEvent| on_click())
        .child(text(label).text_size(px(14.0)).font_weight(FontWeight::MEDIUM).text_color(fg))
}

fn with_alpha_of(color: u32, a: f32) -> Rgba {
    let mut x = c(color);
    x.a = a;
    x
}

trait BorderExt: Sized {
    fn when_border(self, on: bool, color: impl Fn() -> Rgba + 'static) -> Self;
}

impl BorderExt for nsh_core::element::View {
    fn when_border(self, on: bool, color: impl Fn() -> Rgba + 'static) -> Self {
        if on {
            self.border(px(1.0)).border_color(color)
        } else {
            self
        }
    }
}

fn icon_button(
    path: &'static str,
    tooltip: &'static str,
    enabled: impl Fn() -> bool + 'static,
    active_tint: impl Fn() -> bool + 'static,
    cols: Signal<Colors>,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    let enabled = Rc::new(enabled);
    let en2 = enabled.clone();
    let tint = move || {
        let k = cols.get();
        if !en2() {
            with_alpha(k.on_surface, 97)
        } else if active_tint() {
            c(k.primary)
        } else {
            c(k.on_surface_variant)
        }
    };
    let en3 = enabled.clone();
    let en4 = enabled.clone();
    view()
        .size(px(38.0))
        .rounded(px(19.0))
        .items_center()
        .justify_center()
        .flex_shrink(0.0)
        .cursor_pointer()
        .hover(move |s| if en3() { s.bg(with_alpha(cols.get().on_surface, 22)) } else { s })
        .active(move |s| if en4() { s.bg(with_alpha(cols.get().on_surface, 40)) } else { s })
        .on_press(move |_: &PressEvent| {
            if enabled() {
                on_click();
            }
        })
        .label(tooltip)
        .child(icon(path, 21.0, tint))
}

fn field(
    value: Signal<String>,
    placeholder: &'static str,
    cols: Signal<Colors>,
    masked: bool,
) -> impl IntoElement {
    input()
        .h(px(42.0))
        .px(px(12.0))
        .rounded(px(10.0))
        .border(px(1.0))
        .border_color(move || c(cols.get().outline))
        .focus(move |s| s.border_color(c(cols.get().primary)).border(px(2.0)))
        .bg(move || c(cols.get().surface_container_high))
        .text_color(move || c(cols.get().on_surface))
        .text_size(px(14.0))
        .placeholder(placeholder.to_string())
        .placeholder_color(move || c(cols.get().on_surface_variant))
        .masked(masked)
        .value(move || value.get())
        .on_change(move |t: &str| value.set(t.to_string()))
}

fn label_text(s: &'static str, cols: Signal<Colors>) -> impl IntoElement {
    text(s).text_size(px(12.5)).font_weight(FontWeight::MEDIUM).text_color(move || c(cols.get().on_surface_variant))
}

fn chip(label: String, selected: impl Fn() -> bool + 'static, cols: Signal<Colors>, on_click: impl Fn() + 'static) -> impl IntoElement {
    let selected = Rc::new(selected);
    let s1 = selected.clone();
    let s2 = selected.clone();
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .h(px(34.0))
        .px(px(14.0))
        .rounded(px(10.0))
        .border(px(1.0))
        .border_color(move || c(if s1() { cols.get().primary } else { cols.get().outline_variant }))
        .bg(move || if s2() { c(cols.get().secondary_container) } else { with_alpha(0, 0) })
        .cursor_pointer()
        .hover(move |s| s.bg(with_alpha(cols.get().on_surface, 20)))
        .active(move |s| s.bg(with_alpha(cols.get().on_surface, 36)))
        .on_press(move |_: &PressEvent| on_click())
        .child(
            text(label)
                .text_size(px(13.0))
                .text_color(move || c(if selected() { cols.get().on_secondary_container } else { cols.get().on_surface })),
        )
}

fn toggle(label: &'static str, value: Signal<bool>, cols: Signal<Colors>, on_change: impl Fn(bool) + 'static) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .cursor_pointer()
        .on_press(move |_: &PressEvent| {
            let next = !value.get_untracked();
            value.set(next);
            on_change(next);
        })
        .child(
            view()
                .w(px(44.0))
                .h(px(26.0))
                .rounded(px(13.0))
                .p(px(3.0))
                .flex_row()
                .items_center()
                .justify_start()
                .bg(move || c(if value.get() { cols.get().primary } else { cols.get().surface_container_highest }))
                .border(px(1.0))
                .border_color(move || c(if value.get() { cols.get().primary } else { cols.get().outline }))
                .child(
                    view()
                        .size(move || px(if value.get() { 20.0 } else { 14.0 }))
                        .rounded(px(10.0))
                        .bg(move || c(if value.get() { cols.get().on_primary } else { cols.get().outline }))
                        .ml(move || px(if value.get() { 18.0 } else { 2.0 })),
                ),
        )
        .child(text(label).text_size(px(14.0)).text_color(move || c(cols.get().on_surface)))
}

#[component]
pub fn App() -> impl IntoElement {
    // Ctrl+Q belongs to the terminal (XON, nano search): keep it from quitting.
    nsh_core::element::desktop::on_quit_request(|| {});
    // Linux: GTK registers Ctrl+Q as an application accelerator that runs before
    // any view sees the key. Drop it once the window exists so Ctrl+Q is typed.
    // Even without the accelerator NSH does not deliver Ctrl+Q to views, so a
    // capture-phase GTK controller takes it while a terminal has focus.
    #[cfg(target_os = "linux")]
    set_timeout(std::time::Duration::from_millis(300), || {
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
                        if ctrl && !other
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

    let config = signal(initial.clone());
    let sessions = signal(config_store.load_sessions());
    let tabs: Signal<Vec<Tab>> = signal(Vec::new());
    let active_tab: Signal<Option<String>> = signal(None);
    let dialog: Signal<Option<DialogState>> = signal(None);
    let settings_open = signal(false);
    let focus_token = signal(0u64);
    let tick = signal(0u64);
    let font_size = signal(initial.font_size_sp);
    let sidebar_filter = signal(String::new());
    let hour = signal(local_hour());
    let cols: Signal<Colors> = signal(colors(initial.seed_palette, is_dark(initial.theme_mode, dark(), local_hour())));

    // Recompute colors when config, system appearance or time changes.
    effect(move || {
        let cfg = config.get();
        let d = is_dark(cfg.theme_mode, dark(), hour.get());
        cols.set(colors(cfg.seed_palette, d));
        set_color_scheme(match (cfg.theme_mode, d) {
            (ThemeMode::SYSTEM, _) => Appearance::System,
            (_, true) => Appearance::Dark,
            (_, false) => Appearance::Light,
        });
    });
    set_interval(Duration::from_secs(60), move || hour.set(local_hour()));
    // UI refresh for tab titles / connection state / selection availability.
    set_interval(Duration::from_millis(250), move || tick.update(|t| *t += 1));

    let save_config = {
        let store = config_store.clone();
        move |next: AppConfig| {
            font_size.set(next.font_size_sp);
            store.save_config(&next);
            config.set(next);
        }
    };
    let save_config = Rc::new(save_config);
    let save_sessions = {
        let store = config_store.clone();
        Rc::new(move |list: Vec<SessionProfile>| {
            store.save_sessions(&list);
            sessions.set(list);
        })
    };

    let open_session: Rc<dyn Fn(SessionProfile)> = {
        let creds = credentials.clone();
        let save_sessions = save_sessions.clone();
        Rc::new(move |profile: SessionProfile| {
            let cfg = config.get_untracked();
            let pane = PaneController::new(profile.clone(), creds.clone(), cfg.scrollback_lines.max(100) as usize);
            pane.auto_copy.store(cfg.auto_copy_on_select, std::sync::atomic::Ordering::SeqCst);
            pane.set_palette(terminal_palette(cfg.seed_palette, cols.get_untracked().dark));
            pane.connect();
            let tab = Tab {
                id: crate::model::new_id(),
                primary: pane,
                secondary: None,
                active_pane: 0,
                search_visible: false,
                search_query: String::new(),
            };
            let id = tab.id.clone();
            tabs.update(|t| t.push(tab));
            active_tab.set(Some(id));
            focus_token.update(|t| *t += 1);
            let mut list = sessions.get_untracked();
            if let Some(s) = list.iter_mut().find(|s| s.id == profile.id) {
                s.last_used_at = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                save_sessions(list);
            }
        })
    };

    // Apply palette changes to open panes.
    effect(move || {
        let k = cols.get();
        let seed = config.get().seed_palette;
        for t in tabs.get_untracked() {
            t.primary.set_palette(terminal_palette(seed, k.dark));
            if let Some(s) = &t.secondary {
                s.set_palette(terminal_palette(seed, k.dark));
            }
        }
        tick.update(|t| *t += 1);
    });

    if !opts.initial_sessions.is_empty() {
        let open = open_session.clone();
        let initial_sessions = opts.initial_sessions.clone();
        set_timeout(Duration::from_millis(50), move || {
            for s in initial_sessions {
                open(s);
            }
        });
    }

    let active_pane = move || -> Option<Arc<PaneController>> {
        let id = active_tab.get()?;
        tabs.get().into_iter().find(|t| t.id == id).map(|t| t.active())
    };

    // Deliver Ctrl+Q presses caught by the platform hook to the active terminal.
    {
        let tick = tick;
        set_interval(Duration::from_millis(15), move || {
            let n = crate::ui::terminal_view::CTRL_Q_PENDING.swap(0, std::sync::atomic::Ordering::Relaxed);
            if n == 0 {
                return;
            }
            if let Some(p) = active_pane() {
                for _ in 0..n {
                    p.key("q", crate::term::Mods { ctrl: true, ..Default::default() });
                }
                tick.update(|t| *t += 1);
            }
        });
    }

    let copy_active: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(p) = active_pane() {
            if let Some(t) = p.copy_selection() {
                let _ = set_clipboard_text(t);
            }
        }
        focus_token.update(|t| *t += 1);
    });
    let paste_active: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(p) = active_pane() {
            spawn(async move {
                let t = clipboard_text().await;
                if !t.is_empty() {
                    p.paste(&t);
                }
            });
        }
        focus_token.update(|t| *t += 1);
    });
    let zoom: Rc<dyn Fn(AppShortcut)> = {
        let save_config = save_config.clone();
        Rc::new(move |a: AppShortcut| {
            let mut cfg = config.get_untracked();
            cfg.font_size_sp = match a {
                AppShortcut::ZoomIn => (cfg.font_size_sp + 1.0).min(32.0),
                AppShortcut::ZoomOut => (cfg.font_size_sp - 1.0).max(8.0),
                _ => 14.0,
            };
            save_config(cfg);
        })
    };
    let toggle_search: Rc<dyn Fn()> = Rc::new(move || {
        let Some(id) = active_tab.get_untracked() else { return };
        tabs.update(|list| {
            if let Some(t) = list.iter_mut().find(|t| t.id == id) {
                t.search_visible = !t.search_visible;
                if !t.search_visible {
                    t.active().set_search("");
                    t.primary.set_search("");
                    if let Some(s) = &t.secondary {
                        s.set_search("");
                    }
                }
            }
        });
        focus_token.update(|t| *t += 1);
    });
    let toggle_split: Rc<dyn Fn()> = {
        let creds = credentials.clone();
        Rc::new(move || {
            let Some(id) = active_tab.get_untracked() else { return };
            let cfg = config.get_untracked();
            let creds = creds.clone();
            tabs.update(|list| {
                if let Some(t) = list.iter_mut().find(|t| t.id == id) {
                    if let Some(s) = t.secondary.take() {
                        s.close();
                        t.active_pane = 0;
                    } else if let Some(profile) = t.primary.profile.clone() {
                        let pane = PaneController::new(profile, creds.clone(), cfg.scrollback_lines.max(100) as usize);
                        pane.auto_copy.store(cfg.auto_copy_on_select, std::sync::atomic::Ordering::SeqCst);
                        pane.set_palette(terminal_palette(cfg.seed_palette, cols.get_untracked().dark));
                        pane.connect();
                        t.secondary = Some(pane);
                        t.active_pane = 1;
                    } else {
                        let pane = PaneController::new_local(&crate::transport::default_shell(), &[], cfg.scrollback_lines.max(100) as usize);
                        pane.connect();
                        t.secondary = Some(pane);
                        t.active_pane = 1;
                    }
                }
            });
            focus_token.update(|t| *t += 1);
        })
    };
    let shortcut: Rc<dyn Fn(AppShortcut)> = {
        let (copy_active, paste_active, zoom, toggle_search, toggle_split) =
            (copy_active.clone(), paste_active.clone(), zoom.clone(), toggle_search.clone(), toggle_split.clone());
        Rc::new(move |a| match a {
            AppShortcut::Copy => copy_active(),
            AppShortcut::Paste => paste_active(),
            AppShortcut::Search => toggle_search(),
            AppShortcut::Split => toggle_split(),
            AppShortcut::ZoomIn | AppShortcut::ZoomOut | AppShortcut::ZoomReset => zoom(a),
        })
    };

    let close_tab: Rc<dyn Fn(String)> = Rc::new(move |id: String| {
        let mut list = tabs.get_untracked();
        if let Some(idx) = list.iter().position(|t| t.id == id) {
            let t = list.remove(idx);
            t.primary.close();
            if let Some(s) = &t.secondary {
                s.close();
            }
            if active_tab.get_untracked().as_deref() == Some(id.as_str()) {
                active_tab.set(list.get(idx.saturating_sub(1)).or(list.first()).map(|t| t.id.clone()));
            }
            tabs.set(list);
            focus_token.update(|t| *t += 1);
        }
    });

    // ---------------- toolbar ----------------
    let toolbar = {
        let save_config = save_config.clone();
        let (copy_active, paste_active, toggle_search, toggle_split) =
            (copy_active.clone(), paste_active.clone(), toggle_search.clone(), toggle_split.clone());
        move || {
            tick.get();
            let has_tab = active_tab.get().is_some();
            let can_copy = active_pane().is_some_and(|p| p.has_selection());
            let mut strip = view().flex_row().items_center().gap(px(6.0)).flex_1().min_w(px(0.0)).overflow_hidden();
            for tab in tabs.get() {
                let selected = active_tab.get().as_deref() == Some(tab.id.as_str());
                let disconnected = tab.disconnected();
                let id_sel = tab.id.clone();
                let id_close = tab.id.clone();
                let close_tab = close_tab.clone();
                let title = tab.title();
                strip = strip.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .h(px(36.0))
                        .pl(px(12.0))
                        .pr(px(4.0))
                        .rounded(px(18.0))
                        .bg(move || c(if selected { cols.get().secondary_container } else { cols.get().surface_container_high }))
                        .cursor_pointer()
                        .hover(move |s| s.bg(if selected { c(cols.get().secondary_container) } else { c(cols.get().surface_container_highest) }))
                        .active(move |s| s.opacity(0.85))
                        .on_press(move |_: &PressEvent| {
                            active_tab.set(Some(id_sel.clone()));
                            focus_token.update(|t| *t += 1);
                        })
                        .child(view().size(px(8.0)).rounded(px(4.0)).bg(move || {
                            c(if disconnected { cols.get().error } else { 0x4CAF50 })
                        }))
                        .child(
                            text(if disconnected { format!("{title} (已断开)") } else { title })
                                .text_size(px(13.0))
                                .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                .text_color(move || c(if selected { cols.get().on_secondary_container } else { cols.get().on_surface_variant }))
                                .max_w(px(180.0)),
                        )
                        .child(
                            view()
                                .size(px(26.0))
                                .rounded(px(13.0))
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(with_alpha(cols.get().on_surface, 30)))
                                .active(move |s| s.bg(with_alpha(cols.get().on_surface, 50)))
                                .on_press(move |_: &PressEvent| close_tab(id_close.clone()))
                                .label("关闭标签")
                                .child(icon(IC_CLOSE, 16.0, move || c(cols.get().on_surface_variant))),
                        ),
                );
            }
            strip = strip.child(icon_button(IC_ADD, "新建会话", || true, || false, cols, move || {
                { dialog.set(Some(DialogState { editing: None, default_protocol: Protocol::SSH })); }
            }));

            let mut actions = view().flex_row().items_center().gap(px(2.0));
            if has_tab {
                let search_on = {
                    let id = active_tab.get();
                    tabs.get().iter().any(|t| Some(&t.id) == id.as_ref() && t.search_visible)
                };
                let split_on = {
                    let id = active_tab.get();
                    tabs.get().iter().any(|t| Some(&t.id) == id.as_ref() && t.secondary.is_some())
                };
                let cp = copy_active.clone();
                let pa = paste_active.clone();
                let ts = toggle_search.clone();
                let tsp = toggle_split.clone();
                actions = actions
                    .child(icon_button(IC_COPY, "复制选中内容 (Ctrl+Shift+C)", move || can_copy, || false, cols, move || cp()))
                    .child(icon_button(IC_PASTE, "粘贴剪贴板内容 (Ctrl+Shift+V)", || true, || false, cols, move || pa()))
                    .child(icon_button(IC_SEARCH, "标签内搜索 (Ctrl+Shift+F)", || true, move || search_on, cols, move || ts()))
                    .child(icon_button(IC_SPLIT, "左右分屏 (Ctrl+Shift+D)", || true, move || split_on, cols, move || tsp()));
            }
            let mut swatches = view()
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .px(px(10.0))
                .h(px(32.0))
                .rounded(px(16.0))
                .bg(move || c(cols.get().surface_container_high));
            let save_sw = save_config.clone();
            for seed in SeedPalette::ALL {
                let save_sw = save_sw.clone();
                swatches = swatches.child(
                    view()
                        .size(px(22.0))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .label(seed.label())
                        .on_press(move |_: &PressEvent| {
                            let mut cfg = config.get_untracked();
                            cfg.seed_palette = seed;
                            save_sw(cfg);
                        })
                        .child(
                            view()
                                .size(move || px(if config.get().seed_palette == seed { 18.0 } else { 14.0 }))
                                .rounded(px(9.0))
                                .bg(c(seed.accent()))
                                .border(move || px(if config.get().seed_palette == seed { 2.0 } else { 0.0 }))
                                .border_color(move || c(cols.get().on_surface)),
                        ),
                );
            }
            let save_side = save_config.clone();
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .h(px(56.0))
                .px(px(8.0))
                .bg(move || c(cols.get().surface_container))
                .border_b(px(1.0))
                .border_color(move || with_alpha(cols.get().outline_variant, 140))
                .child(icon_button(IC_MENU, "切换侧边栏", || true, || false, cols, move || {
                    let mut cfg = config.get_untracked();
                    cfg.sidebar_visible = !cfg.sidebar_visible;
                    save_side(cfg);
                }))
                .child(strip)
                .child(actions)
                .child(swatches)
                .child(icon_button(IC_SETTINGS, "外观与终端设置", || true, || false, cols, move || settings_open.set(true)))
        }
    };

    // ---------------- sidebar ----------------
    let sidebar = {
        let creds = credentials.clone();
        let save_sessions = save_sessions.clone();
        let open_session = open_session.clone();
        move || {
            let filter = sidebar_filter.get().trim().to_lowercase();
            let all = sessions.get();
            let shown: Vec<SessionProfile> = all
                .iter()
                .filter(|s| {
                    filter.is_empty()
                        || s.effective_title().to_lowercase().contains(&filter)
                        || s.subtitle().to_lowercase().contains(&filter)
                        || s.protocol.display_name().to_lowercase().contains(&filter)
                })
                .cloned()
                .collect();
            let mut list = view().flex_col().gap(px(6.0)).p(px(8.0)).w_full();
            if shown.is_empty() {
                list = list.child(
                    text(if all.is_empty() { "还没有保存的会话\n点击上方「新建会话」开始" } else { "没有匹配的会话" })
                        .text_size(px(13.0))
                        .text_color(move || c(cols.get().on_surface_variant))
                        .p(px(12.0)),
                );
            }
            for s in shown {
                let proto_color = match s.protocol {
                    Protocol::SSH => 0x4CAF50,
                    Protocol::TELNET => 0xFF9800,
                    Protocol::SERIAL => 0x2196F3,
                };
                let s_conn = s.clone();
                let s_conn2 = s.clone();
                let s_edit = s.clone();
                let s_del = s.clone();
                let open1 = open_session.clone();
                let open2 = open_session.clone();
                let creds_del = creds.clone();
                let save_del = save_sessions.clone();
                let small = |path: &'static str, tip: &'static str, f: Rc<dyn Fn()>| {
                    view()
                        .size(px(26.0))
                        .flex_shrink(0.0)
                        .rounded(px(13.0))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |st| st.bg(with_alpha(cols.get().on_surface, 24)))
                        .active(move |st| st.bg(with_alpha(cols.get().on_surface, 42)))
                        .on_press(move |_: &PressEvent| f())
                        .label(tip)
                        .child(icon(path, 17.0, move || c(cols.get().on_surface_variant)))
                };
                list = list.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .p(px(10.0))
                        .rounded(px(12.0))
                        .bg(move || c(cols.get().surface_container))
                        .cursor_pointer()
                        .hover(move |st| st.bg(c(cols.get().surface_container_high)))
                        .active(move |st| st.bg(c(cols.get().surface_container_highest)))
                        .on_press(move |_: &PressEvent| open1(s_conn.clone()))
                        .child(
                            view()
                                .size(px(34.0))
                                .rounded(px(10.0))
                                .items_center()
                                .justify_center()
                                .bg(with_alpha(proto_color, 40))
                                .child(icon(IC_TERMINAL, 18.0, move || c(proto_color))),
                        )
                        .child(
                            view()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(2.0))
                                .child(
                                    text(s.effective_title())
                                        .whitespace_nowrap()
                                        .truncate()
                                        .text_size(px(13.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(move || c(cols.get().on_surface)),
                                )
                                .child(
                                    text(format!("{} · {}", s.protocol.display_name(), s.subtitle()))
                                        .whitespace_nowrap()
                                        .truncate()
                                        .text_size(px(11.5))
                                        .text_color(move || c(cols.get().on_surface_variant)),
                                ),
                        )
                        .child(small(IC_PLAY, "连接", Rc::new(move || open2(s_conn2.clone()))))
                        .child(small(IC_EDIT, "编辑", Rc::new(move || {
                            dialog.set(Some(DialogState { default_protocol: s_edit.protocol, editing: Some(s_edit.clone()) }));
                        })))
                        .child(small(IC_DELETE, "删除", Rc::new(move || {
                            let mut l = sessions.get_untracked();
                            l.retain(|x| x.id != s_del.id);
                            creds_del.delete_password(&s_del.id);
                            save_del(l);
                        }))),
                );
            }
            view()
                .w(move || px(config.get().sidebar_width_dp.clamp(340.0, 480.0)))
                .flex_shrink(0.0)
                .h_full()
                .flex_col()
                .bg(move || c(cols.get().surface))
                .border_r(px(1.0))
                .border_color(move || with_alpha(cols.get().outline_variant, 140))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(px(16.0))
                        .pt(px(14.0))
                        .pb(px(8.0))
                        .child(text("会话管理").text_size(px(16.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || c(cols.get().on_surface)))
                        .child(
                            view()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(10.0))
                                .bg(move || c(cols.get().secondary_container))
                                .child(text(move || sessions.get().len().to_string()).text_size(px(12.0)).text_color(move || c(cols.get().on_secondary_container))),
                        ),
                )
                .child(
                    view().px(px(12.0)).pb(px(8.0)).child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .h(px(40.0))
                            .rounded(px(20.0))
                            .bg(move || c(cols.get().primary))
                            .cursor_pointer()
                            .hover(move |s| s.opacity(0.9))
                            .active(move |s| s.opacity(0.8))
                            .on_press(move |_: &PressEvent| { dialog.set(Some(DialogState { editing: None, default_protocol: Protocol::SSH })); })
                            .child(icon(IC_ADD, 18.0, move || c(cols.get().on_primary)))
                            .child(text("新建会话").text_size(px(14.0)).font_weight(FontWeight::MEDIUM).text_color(move || c(cols.get().on_primary))),
                    ),
                )
                .child(view().px(px(12.0)).pb(px(4.0)).child(field(sidebar_filter, "筛选主机、协议或名称...", cols, false)))
                .child(scroll().flex_1().min_h(px(0.0)).child(list))
        }
    };

    // ---------------- welcome ----------------
    let welcome = {
        let open_session = open_session.clone();
        move || {
            let mut recent = sessions.get();
            recent.sort_by(|a, b| b.last_used_at.cmp(&a.last_used_at));
            recent.truncate(6);
            let quick = |label: &'static str, proto: Protocol, kind: ButtonKind| {
                button(label, kind, cols, move || { dialog.set(Some(DialogState { editing: None, default_protocol: proto })); })
            };
            let mut cards = view().flex_col().gap(px(8.0)).w_full();
            let has_recent = !recent.is_empty();
            for s in recent {
                let open = open_session.clone();
                let s2 = s.clone();
                cards = cards.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(14.0))
                        .py(px(10.0))
                        .rounded(px(12.0))
                        .bg(move || c(cols.get().surface_container))
                        .cursor_pointer()
                        .hover(move |st| st.bg(c(cols.get().surface_container_high)))
                        .active(move |st| st.bg(c(cols.get().surface_container_highest)))
                        .on_press(move |_: &PressEvent| open(s2.clone()))
                        .child(icon(IC_TERMINAL, 20.0, move || c(cols.get().primary)))
                        .child(
                            view()
                                .flex_col()
                                .flex_1()
                                .child(text(s.effective_title()).text_size(px(14.0)).font_weight(FontWeight::MEDIUM).text_color(move || c(cols.get().on_surface)))
                                .child(text(s.subtitle()).text_size(px(12.0)).text_color(move || c(cols.get().on_surface_variant))),
                        )
                        .child(
                            text(s.protocol.display_name())
                                .text_size(px(11.0))
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(8.0))
                                .bg(move || c(cols.get().secondary_container))
                                .text_color(move || c(cols.get().on_secondary_container)),
                        ),
                );
            }
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .p(px(24.0))
                .bg(move || c(cols.get().background))
                .child(
                    view()
                        .flex_col()
                        .items_center()
                        .gap(px(14.0))
                        .w(px(520.0))
                        .max_w_full()
                        .child(
                            view()
                                .size(px(72.0))
                                .rounded(px(22.0))
                                .items_center()
                                .justify_center()
                                .bg(move || c(cols.get().primary_container))
                                .child(icon(IC_TERMINAL, 38.0, move || c(cols.get().on_primary_container))),
                        )
                        .child(text(format!("{APP_NAME} {VERSION}")).text_size(px(28.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || c(cols.get().on_surface)))
                        .child(
                            text("Native Shell · Material 风格原生终端工作台")
                                .text_size(px(14.0))
                                .text_color(move || c(cols.get().on_surface_variant)),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap(px(10.0))
                                .mt(px(6.0))
                                .child(quick("新建 SSH", Protocol::SSH, ButtonKind::Filled))
                                .child(quick("新建 Telnet", Protocol::TELNET, ButtonKind::Tonal))
                                .child(quick("打开串口", Protocol::SERIAL, ButtonKind::Outlined)),
                        )
                        .children(has_recent.then(|| {
                            text("快速连接")
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || c(cols.get().primary))
                                .mt(px(12.0))
                                .self_start()
                        }))
                        .children(has_recent.then(|| cards))
                        .child(
                            view()
                                .flex_col()
                                .items_center()
                                .gap(px(4.0))
                                .mt(px(8.0))
                                .child(
                                    text("快捷键：Ctrl+Shift+F 标签内搜索 · Ctrl+Shift+D 左右分屏")
                                        .text_size(px(12.0))
                                        .text_color(move || c(cols.get().on_surface_variant)),
                                )
                                .child(
                                    text("Ctrl+Shift+C/V 复制粘贴 · Ctrl+滚轮 缩放字体")
                                        .text_size(px(12.0))
                                        .text_color(move || c(cols.get().on_surface_variant)),
                                ),
                        ),
                )
        }
    };

    // ---------------- workspace ----------------
    let workspace = {
        let shortcut = shortcut.clone();
        move || {
            let Some(id) = active_tab.get() else { return welcome().into_element() };
            let Some(tab) = tabs.get().into_iter().find(|t| t.id == id) else { return welcome().into_element() };
            let active = tab.active();
            let mut col = view().flex_1().flex_col().min_w(px(0.0)).min_h(px(0.0)).bg(move || c(cols.get().terminal_bg));

            if active.state() == SessionState::Disconnected {
                let p = active.clone();
                col = col.child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(px(16.0))
                        .py(px(8.0))
                        .bg(move || c(cols.get().error_container))
                        .child(
                            text(format!("{}（在终端中按 R 或点击右侧按钮重连）", active.status()))
                                .text_size(px(13.0))
                                .text_color(move || c(cols.get().on_error_container)),
                        )
                        .child(button("立即重连", ButtonKind::Tonal, cols, move || {
                            p.reconnect();
                            focus_token.update(|t| *t += 1);
                        })),
                );
            }

            if tab.search_visible {
                let id_q = tab.id.clone();
                let query = signal(tab.search_query.clone());
                let pane = active.clone();
                let pane_next = active.clone();
                let pane_prev = active.clone();
                let pane_close = active.clone();
                let id_close = tab.id.clone();
                let (idx, count) = active.search_status();
                let search_input = input()
                    .flex_1()
                    .h(px(34.0))
                    .px(px(10.0))
                    .rounded(px(8.0))
                    .bg(move || c(cols.get().surface_container_high))
                    .text_color(move || c(cols.get().on_surface))
                    .text_size(px(13.0))
                    .placeholder("搜索终端内容...".to_string())
                    .value(tab.search_query.clone())
                    .on_change(move |t: &str| {
                        query.set(t.to_string());
                        pane.set_search(t);
                        let q = t.to_string();
                        tabs.update(|list| {
                            if let Some(t) = list.iter_mut().find(|t| t.id == id_q) {
                                t.search_query = q.clone();
                            }
                        });
                        tick.update(|t| *t += 1);
                    })
                    .on_submit(move |_: &str| {
                        pane_next.next_search();
                        tick.update(|t| *t += 1);
                    });
                let pn = active.clone();
                col = col.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(10.0))
                        .py(px(6.0))
                        .bg(move || c(cols.get().surface_container))
                        .child(icon(IC_SEARCH, 18.0, move || c(cols.get().on_surface_variant)))
                        .child(search_input)
                        .child(
                            text(if count == 0 { "0/0".to_string() } else { format!("{idx}/{count}") })
                                .text_size(px(12.0))
                                .text_color(move || c(cols.get().on_surface_variant)),
                        )
                        .child(icon_button(IC_UP, "上一个", || true, || false, cols, move || {
                            pane_prev.prev_search();
                            tick.update(|t| *t += 1);
                        }))
                        .child(icon_button(IC_DOWN, "下一个", || true, || false, cols, move || {
                            pn.next_search();
                            tick.update(|t| *t += 1);
                        }))
                        .child(icon_button(IC_CLOSE, "关闭搜索", || true, || false, cols, move || {
                            pane_close.set_search("");
                            tabs.update(|list| {
                                if let Some(t) = list.iter_mut().find(|t| t.id == id_close) {
                                    t.search_visible = false;
                                    t.search_query.clear();
                                }
                            });
                            focus_token.update(|t| *t += 1);
                        })),
                );
            }

            let mut row = view().flex_row().flex_1().min_h(px(0.0));
            let panes: Vec<(Arc<PaneController>, usize)> = match &tab.secondary {
                Some(s) => vec![(tab.primary.clone(), 0), (s.clone(), 1)],
                None => vec![(tab.primary.clone(), 0)],
            };
            let split = panes.len() > 1;
            for (i, (pane, idx)) in panes.into_iter().enumerate() {
                if i > 0 {
                    row = row.child(view().w(px(2.0)).h_full().bg(move || c(cols.get().outline_variant)));
                }
                let is_active = !split || tab.active_pane == idx;
                let id_act = tab.id.clone();
                let shortcut = shortcut.clone();
                let auto_copy = config.get().auto_copy_on_select;
                pane.auto_copy.store(auto_copy, std::sync::atomic::Ordering::SeqCst);
                let view_el = terminal_view(TerminalViewProps {
                    pane: pane.clone(),
                    font_size,
                    focus_token,
                    active: signal(is_active),
                    on_shortcut: shortcut,
                    on_activate: Rc::new(move || {
                        tabs.update(|list| {
                            if let Some(t) = list.iter_mut().find(|t| t.id == id_act) {
                                t.active_pane = idx;
                            }
                        });
                    }),
                    on_auto_copy: Rc::new(|t| {
                        let _ = set_clipboard_text(t);
                    }),
                    tick,
                });
                row = row.child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_col()
                        .when_active_border(split && is_active, move || c(cols.get().primary))
                        .child(view_el),
                );
            }
            col = col.child(row);
            col.into_element()
        }
    };

    let content = move || {
        let mut body = view().flex_row().flex_1().min_h(px(0.0));
        if config.get().sidebar_visible {
            body = body.child(dynamic(sidebar.clone()));
        }
        body = body.child(dynamic(workspace.clone()));
        let mut root = view()
            .flex_col()
            .size_full()
            .bg(move || c(cols.get().background))
            .text_color(move || c(cols.get().on_surface))
            .child(dynamic(toolbar.clone()))
            .child(body);
        if let Some(d) = dialog.get() {
            root = root.child(session_dialog(d, cols, sessions, credentials.clone(), save_sessions.clone(), open_session.clone(), dialog));
        }
        if settings_open.get() {
            root = root.child(settings_dialog(cols, config, save_config.clone(), settings_open));
        }
        root
    };

    // Window content is built once per open, so wrap it in `dynamic` to
    // rebuild when structural state (dialogs, sidebar, tabs) changes.
    app_window().id("main").content(move || dynamic(content.clone()))
}

include!("dialogs.rs");
