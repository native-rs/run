use super::*;
use native_bridge::{
    instance::SingleInstance,
    window::{WindowChrome, apply_chrome},
};
use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use std::{
    cell::RefCell,
    mem::zeroed,
    num::NonZeroIsize,
    ptr::{null, null_mut},
    sync::mpsc,
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    w,
};
use wry::{WebView, WebViewBuilder, WebViewBuilderExtWindows};
struct Host(NonZeroIsize);
impl HasWindowHandle for Host {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        Ok(unsafe {
            WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(self.0)))
        })
    }
}
thread_local! {static VIEW:RefCell<Option<WebView>>=const{RefCell::new(None)};}
const UPDATE: u32 = WM_APP + 28;
const CLASS: *const u16 = w!("native.run.window");
fn resize(hwnd: HWND) {
    VIEW.with_borrow(|slot| {
        if let Some(view) = slot {
            let mut rect = RECT::default();
            unsafe {
                GetClientRect(hwnd, &mut rect);
            }
            let _ = view.set_bounds(wry::Rect {
                position: wry::dpi::PhysicalPosition::new(0, 0).into(),
                size: wry::dpi::PhysicalSize::new(
                    rect.right.max(1) as u32,
                    rect.bottom.max(1) as u32,
                )
                .into(),
            });
        }
    });
}
fn chrome(hwnd: HWND) {
    let _ = apply_chrome(
        hwnd as isize,
        WindowChrome {
            dark_mode: native_contracts::core::preferences(ID).theme.dark(
                native_bridge::theme::detect_system_theme()
                    == native_bridge::theme::SystemTheme::Dark,
            ),
            ..Default::default()
        },
    );
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_SIZE => {
                resize(hwnd);
                0
            }
            WM_DPICHANGED => {
                let r = &*(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                0
            }
            WM_SETTINGCHANGE => {
                chrome(hwnd);
                0
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lp as *mut MINMAXINFO);
                info.ptMinTrackSize = POINT { x: 440, y: 350 };
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let _guard = match SingleInstance::acquire(&ID[7..]) {
        Ok(g) => g,
        Err(native_bridge::instance::InstanceError::AlreadyRunning) => {
            unsafe {
                let old = FindWindowW(CLASS, null());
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
    let hwnd = unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let module = GetModuleHandleW(null());
        let spec = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: module,
            hIcon: LoadIconW(module, 1usize as _),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: CLASS,
            ..zeroed()
        };
        if RegisterClassW(&spec) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let dpi = GetDpiForSystem() as i32;
        let (width, height) = if ID == "native.run" {
            (580, 420)
        } else {
            (760, 560)
        };
        CreateWindowExW(
            0,
            CLASS,
            w!("native. / Run"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width * dpi / 96,
            height * dpi / 96,
            null_mut(),
            null_mut(),
            module,
            null(),
        )
    };
    let host = Host(NonZeroIsize::new(hwnd as isize).ok_or_else(io::Error::last_os_error)?);
    chrome(hwnd);
    let (send, events) = mpsc::sync_channel::<Command>(16);
    let (publish, updates) = mpsc::sync_channel::<String>(8);
    let target = hwnd as usize;
    let mut ctx = wry::WebContext::new(Some(
        std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
            .join("native")
            .join(ID)
            .join("webview"),
    ));
    let html = include_str!("../ui/index.html")
        .replace("__TOKENS__", include_str!("../ui/native-ui.v2.css"))
        .replace("__STYLE__", include_str!("../ui/style.css"))
        .replace("__SCRIPT__", include_str!("../ui/script.js"))
        .replace("__ID__", ID);
    let view = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_html(html)
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .with_devtools(false)
        .with_navigation_handler(|s| s == "about:blank" || s.starts_with("data:text/html"))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            if req.body().len() < 1024 {
                if let Ok(cmd) = serde_json::from_str(req.body()) {
                    let _ = send.try_send(cmd);
                }
            }
        })
        .build_as_child(&host)?;
    VIEW.with_borrow_mut(|slot| *slot = Some(view));
    resize(hwnd);
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
    }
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
                        unsafe {
                            PostMessageW(target as HWND, WM_SETTINGCHANGE, 0, 0);
                        }
                    }
                    let Some(items) = subscription
                        .poll(&catalog)
                        .or_else(|| settings_changed.then(|| catalog.list()))
                    else {
                        let current = flow_label(&catalog);
                        if current != previous {
                            let payload = serde_json::json!(current);
                            if publish
                                .send(format!("window.updateFlow({payload})"))
                                .is_err()
                            {
                                break;
                            }
                            unsafe {
                                PostMessageW(target as HWND, UPDATE, 0, 0);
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
            if publish.send(format!("window.render({payload})")).is_err() {
                break;
            }
            unsafe {
                PostMessageW(target as HWND, UPDATE, 0, 0);
            }
        }
    });
    unsafe {
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.hwnd == hwnd && msg.message == UPDATE {
                while let Ok(js) = updates.try_recv() {
                    VIEW.with_borrow(|slot| {
                        if let Some(v) = slot {
                            let _ = v.evaluate_script(&js);
                        }
                    });
                }
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    VIEW.with_borrow_mut(Option::take);
    Ok(())
}

// Read one anonymous SDK snapshot without touching Flow's private job list.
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
