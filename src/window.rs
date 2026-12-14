use super::*;
use gpui::{prelude::*, *};
use native_bridge::instance::SingleInstance;
use native_ui::{
    Icon, Profile, ThemeMode,
    gpui_kit::{
        Button, Frame, InputEvent, InputState, List, ListRow, NativeTheme, TextField, WindowSpec,
        dip, gpui_rgb, init, open_window,
    },
};
use serde_json::{Value, json};
use std::{ptr::null, sync::Arc, sync::mpsc, time::Duration};
use windows_sys::{Win32::UI::WindowsAndMessaging::*, w};

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let _guard = match SingleInstance::acquire(&ID[7..]) {
        Ok(g) => g,
        Err(native_bridge::instance::InstanceError::AlreadyRunning) => {
            unsafe {
                let old = FindWindowW(null(), w!("native. / Run"));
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
                    subscription.poll(&catalog);
                    (subscription.current().apps.clone(), status)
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
            let payload = serde_json::json!({
                "core": core,
                "apps": apps,
                "manifests": subscription.current().manifests,
                "flow": previous,
                "status": status,
            });
            if publish.send_blocking(payload).is_err() {
                break;
            }
        }
    });
    let _ = send.try_send(Command::Refresh);

    gpui_platform::application().run(move |cx| {
        init(Profile::default(), cx);
        let send = Arc::new(send);
        open_window(
            WindowSpec::new("native. / Run", 666., 468.).min_size(460., 310.),
            cx,
            move |window, cx| RunView::new(send, updates, window, cx),
        );
    });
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

struct RunView {
    data: Value,
    query: Entity<InputState>,
    focus: FocusHandle,
    search: String,
    selected: usize,
    send: Arc<mpsc::SyncSender<Command>>,
    _subscriptions: Vec<Subscription>,
}

impl RunView {
    fn new(
        send: Arc<mpsc::SyncSender<Command>>,
        updates: async_channel::Receiver<Value>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new("Поиск приложений и действий", cx));
        let focus = cx.focus_handle();
        query.update(cx, |v, cx| v.focus(window, cx));
        let subscriptions = vec![cx.subscribe_in(
            &query,
            window,
            |this, q, e: &InputEvent, _, cx| {
                match e {
                    InputEvent::Change => {
                        this.search = q.read(cx).value().to_string();
                        this.selected = 0;
                    }
                    InputEvent::Submit => this.run_selected(),
                }
                cx.notify();
            },
        )];
        cx.spawn_in(window, async move |view, cx| {
            while let Ok(update) = updates.recv().await {
                if view
                    .update_in(cx, |this, _, cx| {
                        this.receive(update, cx);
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
            data: json!({}),
            query,
            focus,
            search: String::new(),
            selected: 0,
            send,
            _subscriptions: subscriptions,
        }
    }

    fn receive(&mut self, update: Value, cx: &mut Context<Self>) {
        if let Some(f) = update.get("flowOnly") {
            self.data["flow"] = f.clone();
            return;
        }
        let mode = match update["core"]["theme"].as_str() {
            Some("dark") => ThemeMode::Dark,
            Some("light") => ThemeMode::Light,
            _ => ThemeMode::System,
        };
        let mut profile = NativeTheme::get(cx).profile;
        if profile.mode != mode {
            profile.mode = mode;
            NativeTheme::set_profile(profile, cx);
        }
        self.data = update;
    }

    fn dispatch(&self, value: Value) {
        if let Ok(cmd) = serde_json::from_value::<Command>(value) {
            let _ = self.send.try_send(cmd);
        }
    }

    fn run_selected(&self) {
        if let Some(row) = self.choices().get(self.selected) {
            self.dispatch(row.3.clone());
        }
    }

    fn choices(&self) -> Vec<(Icon, String, String, Value)> {
        let mut rows = Vec::new();
        let apps = self.data["apps"].as_array().into_iter().flatten();
        if apps.clone().any(|a| a["id"] == ID && a["enabled"] == false) {
            return rows;
        }
        let q = self.search.to_lowercase();
        for app in apps.filter(|a| a["enabled"] == true && a["id"] != ID) {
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
}

impl Render for RunView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = NativeTheme::get(cx);
        let (c, m, ty) = (
            theme.tokens.colors,
            theme.tokens.metrics,
            theme.tokens.typography,
        );
        let choices = self.choices();
        self.selected = self.selected.min(choices.len().saturating_sub(1));
        let commands: Arc<Vec<Value>> = Arc::new(choices.iter().map(|r| r.3.clone()).collect());
        let rows: Vec<ListRow> = choices
            .into_iter()
            .enumerate()
            .map(|(i, (icon, title, sub, _))| {
                let mut row = ListRow::new(title).subtitle(sub).icon(icon);
                if i == self.selected {
                    row = row.detail("Enter");
                }
                row
            })
            .collect();

        let cmds_open = commands.clone();
        let list = List::new("run-list", rows)
            .selected([self.selected])
            .empty("Нет доступных действий. Проверьте запрос и связи в Hub.")
            .on_select(cx.listener(|this, rows: &Vec<usize>, w, cx| {
                if let Some(&idx) = rows.first() {
                    this.selected = idx;
                } else if this.search.is_empty() {
                    w.remove_window();
                } else {
                    this.search.clear();
                    this.selected = 0;
                    this.query.update(cx, |v, cx| v.set_value("", w, cx));
                }
                cx.notify();
            }))
            .on_open(cx.listener(move |this, idx: &usize, _, _| {
                if let Some(cmd) = cmds_open.get(*idx) {
                    this.dispatch(cmd.clone());
                }
            }));

        let toolbar = div()
            .w_full()
            .flex()
            .items_center()
            .gap(dip(m.gap_sm))
            .px(dip(m.gap_md))
            .py(dip(m.gap_sm))
            .border_b_1()
            .border_color(gpui_rgb(c.rule))
            .flex_shrink_0()
            .child(
                div().flex_1().min_w_0().child(
                    TextField::new(&self.query)
                        .icon(Icon::Search)
                        .clearable("Очистить поиск"),
                ),
            )
            .child(
                Button::new("run-refresh", "Обновить")
                    .icon(Icon::Refresh)
                    .on_click(cx.listener(|this, _, _, _| {
                        this.dispatch(json!({"cmd":"refresh"}));
                    })),
            );

        let status = self.data["status"].as_str().unwrap_or("");
        let footer = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .h(dip(m.compact_height))
            .px(dip(m.gap_md))
            .border_t_1()
            .border_color(gpui_rgb(c.rule))
            .text_size(dip(ty.secondary_size))
            .text_color(gpui_rgb(c.muted))
            .flex_shrink_0()
            .child(status.to_owned())
            .child("↑ ↓ · Выбор     Enter · Запустить     Esc · Закрыть");

        let content = div()
            .id("run-content")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                let key = &e.keystroke;
                if key.key == "f" && key.modifiers.control && !key.modifiers.alt {
                    this.query.update(cx, |v, cx| {
                        v.focus(w, cx);
                        v.select_all(w, cx);
                    });
                    cx.stop_propagation();
                    return;
                }
                let len = this.choices().len();
                match key.key.as_str() {
                    "up" if len > 0 => {
                        this.selected = if this.selected == 0 {
                            len - 1
                        } else {
                            this.selected - 1
                        };
                        cx.notify();
                    }
                    "down" if len > 0 => {
                        this.selected = (this.selected + 1) % len;
                        cx.notify();
                    }
                    "escape" if this.search.is_empty() => w.remove_window(),
                    "escape" => {
                        this.search.clear();
                        this.selected = 0;
                        this.query.update(cx, |v, cx| v.set_value("", w, cx));
                        cx.notify();
                    }
                    "f5" => this.dispatch(json!({"cmd":"refresh"})),
                    _ => {}
                }
            }))
            .child(toolbar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .p(dip(m.gap_xs))
                    .child(list),
            )
            .child(footer);

        Frame::new("Run").content(content)
    }
}
