//! Compact Run window. The HWND and native title bar stay with the desktop;
//! controls, typography and row states come from one native-ui SDK.
use gpui::{prelude::*, *};
use native_ui::gpui_kit::{InputEvent, InputState, NativeTheme, dip, gpui_rgb, init, painted};
use native_ui::{ColorScheme, Material, Profile, ThemeMode};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::{Value, json};


// Resolve the shared per-app accent without letting another program's density or
// material move Run's carefully-sized launcher. Read only on open, settings change
// and activation, never from paint, pointer moves, or keystrokes.
fn stored_profile(mode: ThemeMode) -> Profile {
    Profile { mode, material: Material::Solid,
        accent: Profile::from_stored_for(&native_ui::look(), "run").accent,
        ..Profile::DEFAULT }
}

fn display_tokens(profile: Profile, appearance: WindowAppearance) -> NativeTheme {
    let dark = matches!(appearance, WindowAppearance::Dark | WindowAppearance::VibrantDark);
    let mut theme = NativeTheme::resolve(profile, dark);
    if native_window_chrome::system_contrast() != native_window_chrome::Contrast::Standard {
        use windows_sys::Win32::Graphics::Gdi::*;
        let system = |index| {
            let b = unsafe { GetSysColor(index) }.to_le_bytes();
            native_ui::Rgb(b[0], b[1], b[2])
        };
        let c = &mut theme.tokens.colors;
        let paper = system(COLOR_WINDOW); let ink = system(COLOR_WINDOWTEXT);
        let selected = system(COLOR_HIGHLIGHT); let mark = system(COLOR_HIGHLIGHTTEXT);
        c.canvas=paper;c.paper=paper;c.panel=paper;c.raised=paper;c.ink=ink;c.muted=ink;
        c.edge=ink;c.rule=ink;c.focus=ink;c.disabled_text=system(COLOR_GRAYTEXT);
        c.action=selected;c.action_hover=selected;c.action_pressed=selected;c.action_text=mark;
        c.selected=selected;c.hover=paper;c.pressed=paper;
    }
    theme
}

/// Keep the OS caption and its system menu, keyboard controls and hit testing.
/// GPUI follows the Windows colour setting itself; Run also has an app-specific
/// setting. Reconcile only the owned HWND, after GPUI's theme event returns.
/// Do not force RGB values: DWM retains control of accessibility and contrast.
fn sync_native_caption(w: &Window) {
    w.on_next_frame(|w, cx| {
        use windows_sys::Win32::Graphics::Dwm::{
            DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
        };
        let Ok(handle) = HasWindowHandle::window_handle(w) else {
            return;
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return;
        };
        let dark: i32 = (NativeTheme::get(cx).scheme == ColorScheme::Dark).into();
        // Unsupported versions keep the system frame. No redraw loop or activation.
        unsafe {
            let _ = DwmSetWindowAttribute(
                win.hwnd.get() as _,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&dark as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            );
        }
    });
}

pub type SendAction = Box<dyn Fn(Value)>;
pub type Start = Box<dyn FnOnce(usize) -> (SendAction, async_channel::Receiver<Value>)>;
pub struct Desktop {
    pub theme: NativeTheme,
    pub data: Value,
    pub query: Entity<InputState>,
    pub scroll: ScrollHandle,
    focus: FocusHandle,
    pub refresh_focus: FocusHandle,
    pub selected: usize,
    pub search: String,
    pub theme_name: String,
    pub send: SendAction,
    pub hwnd: usize,
    _subscriptions: Vec<Subscription>,
}
impl Desktop {
    fn new(
        placeholder: &'static str,
        start: Start,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let hwnd = match HasWindowHandle::window_handle(w)
            .expect("native window handle")
            .as_raw()
        {
            RawWindowHandle::Win32(win) => win.hwnd.get() as usize,
            _ => unreachable!(),
        };
        let initial = display_tokens(NativeTheme::get(cx).profile, w.appearance());
        cx.set_global(initial);
        let query = cx.new(|cx| InputState::new(placeholder, cx));
        let focus = cx.focus_handle();
        let refresh_focus = cx.focus_handle();
        query.update(cx, |v, cx| v.focus(w, cx));
        let subscriptions = vec![
            cx.subscribe_in(&query, w, |this, q, event: &InputEvent, w, cx| {
                match event {
                    InputEvent::Change => {
                        this.search = q.read(cx).value().to_string();
                        this.selected = 0;
                        this.scroll.set_offset(point(px(0.), px(0.)));
                        this.act(json!({"ui":"search"}), w, cx);
                    }
                    InputEvent::Submit => this.act(json!({"ui":"enter"}), w, cx),
                }
                cx.notify();
            }),
            cx.observe_window_appearance(w, |this, w, cx| {
                this.sync_look(w, cx);
                sync_native_caption(w);
                cx.notify();
            }),
            cx.observe_window_activation(w, |this, w, cx| {
                if w.is_window_active() { this.sync_look(w, cx); }
            }),
        ];
        let (send, events) = start(hwnd);
        cx.spawn_in(w, async move |view, cx| {
            while let Ok(update) = events.recv().await {
                if view
                    .update_in(cx, |this, w, cx| {
                        this.receive(update, w, cx);
                        if this.mode() != this.theme.profile.mode { this.sync_look(w, cx); sync_native_caption(w); }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            theme: NativeTheme::get(cx),
            data: json!({}),
            query,
            scroll: ScrollHandle::new(),
            focus,
            refresh_focus,
            selected: 0,
            search: String::new(),
            theme_name: "system".into(),
            send,
            hwnd,
            _subscriptions: subscriptions,
        }
    }
    fn mode(&self) -> ThemeMode {
        match self.theme_name.as_str() { "dark" => ThemeMode::Dark, "light" => ThemeMode::Light, _ => ThemeMode::System }
    }
    fn sync_look(&mut self, w: &Window, cx: &mut Context<Self>) {
        let next=display_tokens(stored_profile(self.mode()),w.appearance());
        if self.theme.profile != next.profile || self.theme.tokens != next.tokens {
            self.theme=next; cx.set_global(next); cx.notify();
        }
    }
    pub fn reset(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.search.clear();
        self.selected = 0;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.query.update(cx, |q, cx| {
            q.set_value("", w, cx);
            q.focus(w, cx);
        });
    }
    pub fn row(
        &self,
        id: String,
        chosen: bool,
        action: Value,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme.tokens;
        let paint = crate::suggestion::suggestion_paint(t, chosen, false, false);
        let hover = crate::suggestion::suggestion_paint(t, chosen, true, false);
        painted(div().id(SharedString::from(id)), paint, &t)
            .flex()
            .items_center()
            .gap(dip(t.metrics.gap_sm))
            .px(dip(t.metrics.gap_md))
            .rounded(dip(t.metrics.control_radius))
            .cursor_pointer()
            // Never let the window root take focus while pressing a suggestion.
            // This includes the second press, which intentionally has no action.
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .hover(move |s| s.bg(gpui_rgb(hover.fill.over(t.colors.paper))))
            .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                // The second click of a double click must not send the command again.
                if event.click_count() == 1 {
                    this.query.update(cx, |q, cx| q.focus(w, cx));
                    this.act(action.clone(), w, cx);
                }
                cx.stop_propagation();
                cx.notify();
            }))
    }
}
impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme.tokens;
        let shell = div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(gpui_rgb(t.colors.canvas))
            .text_color(gpui_rgb(t.colors.ink))
            .font_family(t.typography.family)
            .text_size(dip(t.typography.body_size))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.modifiers.control
                    && !e.keystroke.modifiers.alt
                    && e.keystroke.key == "f"
                {
                    this.query.update(cx, |q, cx| {
                        q.focus(w, cx);
                        q.select_all(w, cx);
                    });
                    cx.stop_propagation();
                } else {
                    this.key(e, w, cx);
                }
                cx.notify();
            }));
        self.draw(shell, w, cx)
    }
}
pub fn open(
    name: &'static str,
    dimensions: (f32, f32),
    minimum: (f32, f32),
    placeholder: &'static str,
    start: Start,
) {
    gpui_platform::application().run(move |cx| {
        init(
            stored_profile(ThemeMode::System),
            cx,
        );
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(name.into()),
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(dimensions.0), px(dimensions.1)),
                cx,
            ))),
            window_min_size: Some(size(px(minimum.0), px(minimum.1))),
            ..Default::default()
        };
        let opened = cx.open_window(options, move |w, cx| {
            cx.new(|cx| Desktop::new(placeholder, start, w, cx))
        });
        cx.spawn(async move |cx| match opened.await {
            Ok(handle) => cx.update(|app| {
                let _ = handle.update(app, |_, w, _| w.activate_window());
            }),
            Err(err) => {
                eprintln!("Failed to create {name}: {err:#}");
                cx.update(|app| app.quit());
            }
        })
        .detach();
    });
}
