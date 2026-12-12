use super::*;
use crate::desktop::{self, Desktop};
use gpui::{Context, Div, IntoElement, KeyDownEvent, Window, prelude::*};
use native_bridge::instance::SingleInstance;
use serde_json::{Value, json};
use std::{ptr::null, sync::mpsc, time::Duration};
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
    if ID == "native.hub" {
        std::thread::spawn(|| {
            let _ = native_bridge::host::serve(false);
        });
    }
    desktop::open(
        "native. / Run",
        (666., 468.),
        (460., 310.),
        false,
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
    pub(crate) fn receive(&mut self, update: Value, _: &mut Window, _: &mut Context<Self>) {
        if let Some(f) = update.get("flowOnly") {
            self.data["flow"] = f.clone();
            return;
        }
        self.theme_name = update["core"]["theme"].as_str().unwrap_or("system").into();
        self.data = update;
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
    pub(crate) fn act(&mut self, a: Value, _: &mut Window, _: &mut Context<Self>) {
        if a["ui"] == "enter" {
            if let Some(row) = self.choices().get(self.selected) {
                (self.send)(row.3.clone())
            }
        } else if a.get("cmd").is_some() {
            (self.send)(a)
        }
    }
    pub(crate) fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        match e.keystroke.key.as_str() {
            "up" => self.select(self.choices().len(), -1),
            "down" => self.select(self.choices().len(), 1),
            "escape" if self.search.is_empty() => w.remove_window(),
            "escape" => self.reset(w, cx),
            "f5" => (self.send)(json!({"cmd":"refresh"})),
            _ => {}
        }
    }
    pub(crate) fn draw(
        &mut self,
        shell: Div,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let rows = self.choices();
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        let mut pane = self.panel();
        if rows.is_empty() {
            pane = pane.child(
                self.item()
                    .child(self.labels("Нет доступных действий", "Проверьте запрос и связи в Hub")),
            )
        }
        for (i, (icon, title, sub, cmd)) in rows.into_iter().enumerate() {
            pane = pane.child(
                self.row(format!("choice-{i}"), i == self.selected, cmd, cx)
                    .child(self.theme.icon(icon))
                    .child(self.labels(title, sub))
                    .when(i == self.selected, |s| s.child(self.caption("Enter"))),
            );
        }
        shell
            .child(
                self.theme
                    .toolbar()
                    .child(self.heading("Run"))
                    .child(self.filter())
                    .child(self.button("refresh", "Обновить", false, json!({"cmd":"refresh"}), cx)),
            )
            .child(pane)
            .child(self.theme.status_bar(
                self.data["status"].as_str().unwrap_or("").to_string(),
                "↑ ↓   Выбор     Esc   Закрыть",
            ))
    }
}
