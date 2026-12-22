use super::*;
use crate::desktop::{self, Desktop};
use crate::layout;
use crate::selection;
use gpui::{Context, Div, IntoElement, KeyDownEvent, Window, div, prelude::*, px};
use native_bridge::instance::SingleInstance;
use native_ui::gpui_kit::{Button, Keys, TextField, dip, gpui_rgb, icon_in};
use serde_json::{Value, json};
use std::{
    ptr::null_mut,
    sync::mpsc,
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        },
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    w,
};
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let _guard = match SingleInstance::acquire(&ID[7..]) {
        Ok(g) => g,
        Err(native_bridge::instance::InstanceError::AlreadyRunning) => {
            unsafe {
                // The class keeps Windows' own "Run" dialog (#32770) from matching.
                let old = FindWindowW(w!("Zed::Window"), w!("Run"));
                if !old.is_null() {
                    ShowWindow(old, SW_RESTORE);
                    SetForegroundWindow(old);
                }
            }
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    };
    let catalog = Catalog::current()?;
    if ID == "native.hub" {
        std::thread::spawn(|| {
            let _ = native_bridge::host::serve(false);
        });
    }
    desktop::open(
        "Run",
        (layout::WIDTH, layout::INITIAL_HEIGHT),
        (440., layout::INITIAL_HEIGHT),
        "Поиск приложений и действий",
        Box::new(move |_target| {
            let (send, events) = mpsc::sync_channel::<Command>(32);
            let (publish, updates) = async_channel::bounded::<Value>(8);
            std::thread::spawn(move || {
                let mut previous = None;
                let mut core = catalog.preferences(ID);
                let mut subscription = native_contracts::runtime::Subscription::new(&catalog);
                loop {
                    let (apps, status) = match events.recv_timeout(Duration::from_secs(2)) {
                        Ok(cmd) => {
                            let status = perform(&catalog, cmd).unwrap_or_else(|e| {
                                if e.kind() == io::ErrorKind::ConnectionAborted {
                                    "Нет ответа от Bridge. Проверьте, открылась ли программа."
                                } else if e.kind() == io::ErrorKind::PermissionDenied {
                                    "Связь отключена"
                                } else {
                                    "Не удалось выполнить команду. Проверьте установку."
                                }
                            });
                            {
                                subscription.poll(&catalog);
                                (subscription.current().apps.clone(), status)
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            let next = catalog.preferences(ID);
                            let settings_changed = core != next;
                            if settings_changed {
                                core = next;
                            }
                            let Some(items) = subscription
                                .poll(&catalog)
                                .or_else(|| settings_changed.then(|| catalog.list()))
                            else {
                                let current = flow_label(&catalog);
                                if current != previous {
                                    let payload = serde_json::json!(current);
                                    if publish.send_blocking(json!({"flowOnly":payload})).is_err() {
                                        break;
                                    }

                                    previous = current;
                                }
                                continue;
                            };
                            (items, "")
                        }
                    };
                    previous = flow_label(&catalog);
                    let payload = serde_json::json!({"core":core,"apps":apps,"manifests":subscription.current().manifests,"flow":previous,"status":status});
                    if publish.send_blocking(payload).is_err() {
                        break;
                    }
                }
            });
            let _ = send.try_send(Command::Refresh);
            (
                Box::new(move |v| {
                    if let Ok(cmd) = serde_json::from_value::<Command>(v) {
                        let _ = send.try_send(cmd);
                    }
                }),
                updates,
            )
        }),
    );
    Ok(())
}
fn flow_label(c: &Catalog) -> Option<String> {
    use native_contracts::flow;
    use std::io::Read;
    if !c.enabled(ID)
        || c.resolve("native.flow", Some("flow.transfer.get_status"))
            .is_err()
    {
        return None;
    }
    let file = std::fs::File::open(flow::directory().ok()?.join("current.json")).ok()?;
    let id: String = serde_json::from_reader(file.take(128)).ok()?;
    let status = flow::progress(&id).ok()?;
    let label = match status.state.as_str() {
        "running" if status.total > 0 => {
            return Some(format!(
                "Передача · {} %",
                (100 * status.bytes as u128 / status.total as u128).min(100)
            ));
        }
        "running" => "Передача файлов",
        "verifying" => "Проверка копии",
        "scanning" => "Подготовка файлов",
        "queued" => "В очереди",
        "conflict" => "Совпадают имена",
        "confirm" => "Подтвердите перенос",
        "paused" => "На паузе",
        "failed" => "Ошибка передачи",
        _ => return None,
    };
    Some(label.to_owned())
}

use native_ui::Icon;
impl Desktop {
    fn fit_results(&self, cx: &mut Context<Self>) {
        self.fit_count(self.choices().len(), cx);
    }

    fn fit_count(&self, row_count: usize, cx: &mut Context<Self>) {
        let desired = crate::suggestion::height(self.theme.tokens, row_count);
        let id = self.hwnd;
        // Don't resize during render, don't recreate the window or input, and
        // don't activate it when the catalog refreshes behind another window.
        cx.foreground_executor()
            .spawn(async move {
                let hwnd = id as HWND;
                let mut owner = 0;
                unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
                if owner != std::process::id()
                    || unsafe { IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 }
                {
                    return;
                }
                unsafe {
                    let mut outer = RECT::default();
                    let mut client = RECT::default();
                    let mut monitor = MONITORINFO {
                        cbSize: size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if GetWindowRect(hwnd, &mut outer) == 0
                        || GetClientRect(hwnd, &mut client) == 0
                        || GetMonitorInfoW(
                            MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                            &mut monitor,
                        ) == 0
                    {
                        return;
                    }
                    let current = outer.bottom - outer.top;
                    if let Some(height) = layout::outer_height(
                        desired,
                        GetDpiForWindow(hwnd) as f32 / 96.0,
                        current - (client.bottom - client.top),
                        monitor.rcWork.bottom - outer.top,
                        current,
                    ) {
                        let _ = SetWindowPos(
                            hwnd,
                            null_mut(),
                            0,
                            0,
                            outer.right - outer.left,
                            height,
                            SWP_NOMOVE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
            })
            .detach();
    }

    pub(crate) fn receive(&mut self, update: Value, _: &mut Window, cx: &mut Context<Self>) {
        let flow = update.get("flowOnly");
        // Without a query, progress only changes a row subtitle: neither
        // membership nor order can change.
        if self.search.trim().is_empty() {
            if let Some(f) = flow {
                self.data["flow"] = f.clone();
                return;
            }
        }
        // The serialized command includes its component/arguments (pause is
        // not resume). Labels, positions and live progress are not identity.
        let previous = self.choices().get(self.selected).map(|row| row.3.clone());
        if let Some(f) = flow {
            self.data["flow"] = f.clone();
        } else {
            self.theme_name = update["core"]["theme"].as_str().unwrap_or("system").into();
            self.data = update;
        }
        let rows = self.choices();
        let selected =
            selection::reconcile(self.selected, previous.as_ref(), rows.iter().map(|r| &r.3));
        if selected != self.selected && selected < rows.len() {
            self.scroll.scroll_to_item(selected);
        }
        self.selected = selected;
        self.fit_count(rows.len(), cx);
    }
    fn choices(&self) -> Vec<(Icon, String, String, Value)> {
        let mut rows = Vec::new();
        let apps = self.data["apps"].as_array().into_iter().flatten();
        if apps.clone().any(|a| a["id"] == ID && a["enabled"] == false) {
            return rows;
        }
        let q = self.search.to_lowercase();
        // Shell is listed for discovery only; the catalog refuses to launch it.
        for app in apps
            .filter(|a| a["enabled"] == true && a["id"] != ID && a["id"] != "native.shell")
        {
            let id = app["id"].as_str().unwrap_or_default();
            let name = app["name"].as_str().unwrap_or(id);
            let meta = self.data["manifests"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|m| m["id"] == id)
                .unwrap_or(&Value::Null);
            let help = if id == "native.flow" {
                self.data["flow"].as_str()
            } else {
                None
            }
            .or_else(|| meta["help"].as_str())
            .unwrap_or("Открыть приложение");
            let tags = match id {
                "native.pack" => "zip 7z rar архив распаковать",
                "native.path" => "проводник папки",
                "native.flow" => "очередь копирование",
                "native.clip" => "буфер обмена",
                "native.srez" => "снимок экрана",
                _ => "",
            };
            let mut add = |icon, label: &str, cmd| {
                let hay = format!("{label} {help} {tags} {id} {}", meta["tags"]).to_lowercase();
                if q.split_whitespace().all(|word| hay.contains(word)) {
                    rows.push((icon, label.to_string(), help.to_string(), cmd));
                }
            };
            add(
                match id {
                    "native.path" => Icon::Folder,
                    "native.clip" => Icon::Paste,
                    "native.flow" => Icon::Copy,
                    "native.srez" => Icon::Cut,
                    "native.hub" => Icon::Home,
                    _ => Icon::Play,
                },
                name,
                json!({"cmd":"open","id":id}),
            );
            for a in app["actions"].as_array().into_iter().flatten() {
                match a.as_str() {
                    Some("srez.capture.open") => {
                        add(Icon::Cut, "Srez · Сделать снимок", json!({"cmd":"capture"}));
                        add(
                            Icon::Settings,
                            "Srez · Настройки",
                            json!({"cmd":"settings"}),
                        );
                    }
                    Some("clip.history.pause") => {
                        add(
                            Icon::Pause,
                            "Clip · Приостановить историю",
                            json!({"cmd":"pause","paused":true}),
                        );
                        add(
                            Icon::Play,
                            "Clip · Возобновить историю",
                            json!({"cmd":"pause","paused":false}),
                        );
                    }
                    _ => {}
                }
            }
        }
        rows
    }
    pub(crate) fn act(&mut self, a: Value, _: &mut Window, cx: &mut Context<Self>) {
        if a["ui"] == "search" {
            self.fit_results(cx);
        } else if a["ui"] == "enter" {
            if let Some(row) = self.choices().get(self.selected) {
                (self.send)(row.3.clone())
            }
        } else if a.get("cmd").is_some() && self.choices().iter().any(|row| row.3 == a) {
            // A catalogue update can arrive between pointer-down and pointer-up.
            // Never send an action that went away, even from a stale row handler.
            (self.send)(a)
        }
    }
    pub(crate) fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let mods = e.keystroke.modifiers;
        if mods.control || mods.alt || mods.platform {
            return;
        }
        let refresh_focused = self.refresh_focus.is_focused(w);
        match e.keystroke.key.as_str() {
            "tab" if !e.is_held => {
                if refresh_focused {
                    self.query.update(cx, |q, cx| q.focus(w, cx));
                } else {
                    w.focus(&self.refresh_focus, cx);
                }
                cx.stop_propagation();
            }
            "enter" | "space" if refresh_focused && !e.is_held => {
                (self.send)(json!({"cmd":"refresh"}));
                cx.stop_propagation();
            }
            "up" | "down" if !refresh_focused => {
                let len = self.choices().len();
                let next =
                    selection::navigate(self.selected, len, e.keystroke.key.as_str() == "down");
                if next < len {
                    self.selected = next;
                    self.scroll.scroll_to_item(next);
                }
            }
            "escape" if e.is_held => {}
            "escape" if self.search.is_empty() => w.remove_window(),
            "escape" => {
                self.reset(w, cx);
                self.fit_results(cx);
            }
            "f5" => (self.send)(json!({"cmd":"refresh"})),
            _ => {}
        }
    }
    pub(crate) fn draw(
        &mut self,
        shell: Div,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme.tokens;
        let refresh_focused = self.refresh_focus.is_focused(w);
        let rows = self.choices();
        let row_height = dip(t.metrics.roomy_row_height);
        let padding = px(f32::from(t.metrics.gap_sm));
        let mut pane = div()
            .id("scroll")
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .min_w_0()
            .bg(gpui_rgb(t.colors.paper))
            .overflow_y_scroll()
            .px(padding);
        if rows.is_empty() {
            let (title, help) = if self.search.trim().is_empty() {
                (
                    "Нет доступных действий",
                    "Подключите приложения native. в Hub.",
                )
            } else {
                (
                    "Ничего не найдено",
                    "Попробуйте другое название или команду.",
                )
            };
            pane = pane.child(
                div()
                    .flex()
                    .items_center()
                    .h(row_height)
                    .px(px(f32::from(t.metrics.gap_md)))
                    .child(self.run_labels(title, help)),
            )
        }
        let has_results = !rows.is_empty();
        for (i, (icon, title, sub, cmd)) in rows.into_iter().enumerate() {
            pane = pane.child(
                self.row(format!("choice:{cmd}"), i == self.selected, cmd, cx)
                    .h(row_height)
                    .py(px(0.))
                    .child(icon_in(
                        icon,
                        if i == self.selected {
                            t.colors.ink
                        } else {
                            t.colors.muted
                        },
                        cx,
                    ))
                    .child(self.run_labels(title, sub))
                    .when(i == self.selected, |s| s.child(Keys::new("Enter"))),
            );
        }
        let keys = match (has_results, self.search.is_empty()) {
            (true, _) if self.selected == selection::NONE => {
                "Список изменился · ↑ ↓ Выберите действие"
            }
            (true, true) => "↑ ↓ Выбор   Enter Открыть   Esc Закрыть",
            (true, false) => "↑ ↓ Выбор   Enter Открыть   Esc Очистить",
            (false, true) => "Esc Закрыть",
            (false, false) => "Esc Очистить",
        };
        shell
            .child(
                div()
                    .h(dip(t.metrics.toolbar_height))
                    .w_full()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(dip(t.metrics.gap_sm))
                    .px(dip(t.metrics.gap_md))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(TextField::new(&self.query).icon(Icon::Search).clearable("Очистить")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .py(padding)
                    .bg(gpui_rgb(t.colors.paper))
                    .child(pane),
            )
            .child(
                div()
                    .h(dip(t.metrics.compact_height))
                    .w_full()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(dip(t.metrics.gap_sm))
                    .px(dip(t.metrics.gap_md))
                    .border_t_1()
                    .border_color(gpui_rgb(t.colors.rule))
                    .text_size(dip(t.typography.caption_size))
                    .text_color(gpui_rgb(t.colors.muted))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(self.data["status"].as_str().unwrap_or("").to_owned()),
                    )
                    .child(Keys::new(keys))
                    .child(
                        Button::new("refresh", "Обновить")
                            .focus(
                                self.refresh_focus.clone(),
                                refresh_focused && w.last_input_was_keyboard(),
                            )
                            .on_click(
                                cx.listener(|this, _, _, _| (this.send)(json!({"cmd":"refresh"}))),
                            ),
                    ),
            )
    }
    fn run_labels(
        &self,
        title: impl Into<gpui::SharedString>,
        text: impl Into<gpui::SharedString>,
    ) -> Div {
        let t = self.theme.tokens;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(dip(t.metrics.gap_xs / 2))
            .child(
                div()
                    .truncate()
                    .line_height(dip(t.typography.body_size + 3))
                    .child(title.into()),
            )
            .child(
                div()
                    .text_size(px(f32::from(t.typography.secondary_size)))
                    .text_color(native_ui::gpui_kit::gpui_rgb(t.colors.muted))
                    .line_height(dip(t.typography.secondary_size + 2))
                    .truncate()
                    .child(text.into()),
            )
    }
}
