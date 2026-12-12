#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use native_contracts::{
    Action, CaptureMode,
    runtime::{Catalog, activate, request},
};
use serde::Deserialize;
use std::io;

const ID: &str = "native.run";
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Refresh,
    Open { id: String },
    Folder { id: String },
    Link { id: String, enabled: bool },
    Capture,
    Pause { paused: bool },
    Settings,
}

fn perform(c: &Catalog, cmd: Command) -> io::Result<&'static str> {
    let req = match cmd {
        Command::Refresh => return Ok(""),
        Command::Link { id, enabled } => {
            if id == ID || c.find(&id).is_none() {
                return Err(io::ErrorKind::NotFound.into());
            }
            c.set_enabled(&id, enabled)?;
            return Ok(if enabled {
                "Связь включена"
            } else {
                "Связь отключена. Файлы и настройки сохранены."
            });
        }
        Command::Folder { id } => {
            let app = c.find(&id).ok_or(io::ErrorKind::NotFound)?;
            let dir = app.executable.parent().ok_or(io::ErrorKind::NotFound)?;
            #[cfg(windows)]
            {
                let root = std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
                let _process =
                    std::process::Command::new(std::path::PathBuf::from(root).join("explorer.exe"))
                        .arg(dir)
                        .spawn()?;
            }
            #[cfg(not(windows))]
            let _ = dir;
            return Ok("Папка открыта");
        }
        Command::Open { id } if id != ID => activate(ID, &id)?,
        Command::Open { .. } => return Err(io::ErrorKind::InvalidInput.into()),
        Command::Capture => request(
            ID,
            Action::CaptureOpen {
                mode: CaptureMode::Region,
            },
        )?,
        Command::Settings => request(ID, Action::CaptureSettings {})?,
        Command::Pause { paused } => request(ID, Action::ClipPause { paused })?,
    };
    if !c.enabled(ID) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let result = native_bridge::host::handle(c, &req);
    match result.status {
        native_contracts::Status::Accepted => Ok("Команда передана"),
        native_contracts::Status::Denied => Err(io::ErrorKind::PermissionDenied.into()),
        _ => Err(io::ErrorKind::NotFound.into()),
    }
}
#[cfg(windows)]
mod window;
fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--native-register")
    {
        std::process::exit(i32::from(
            native_contracts::runtime::register_self(ID).is_err(),
        ));
    }
    #[cfg(windows)]
    if let Err(e) = window::run() {
        eprintln!("{e}");
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                windows_sys::w!("Проверьте установку Microsoft Edge WebView2 Runtime."),
                windows_sys::w!("native."),
                16,
            );
        };
        std::process::exit(1);
    }
    #[cfg(not(windows))]
    {
        let _ = perform;
        eprintln!("Windows 11 required")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_unknown_input() {
        for s in [
            r#"{"cmd":"exec","path":"test"}"#,
            r#"{"cmd":"open","id":"native.path","args":["x"]}"#,
        ] {
            assert!(serde_json::from_str::<Command>(s).is_err());
        }
    }
    #[test]
    fn manage_without_launching() {
        let root = std::env::temp_dir().join(request(ID, Action::Hello {}).unwrap().request_id);
        let app = root.join("Programs/native/Pack/Pack.exe");
        std::fs::create_dir_all(app.parent().unwrap()).unwrap();
        std::fs::write(&app, []).unwrap();
        let c = Catalog::new(root.clone()).unwrap();
        let link = |enabled| Command::Link {
            id: "native.pack".into(),
            enabled,
        };
        perform(&c, link(false)).unwrap();
        assert!(
            perform(
                &c,
                Command::Open {
                    id: "native.pack".into()
                }
            )
            .is_err()
        );
        perform(&c, link(true)).unwrap();
        assert!(c.enabled("native.pack"));
        assert!(app.is_file());
        std::fs::remove_dir_all(root).unwrap();
    }
}
