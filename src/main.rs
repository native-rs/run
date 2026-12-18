#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use native_contracts::{
    Action, CaptureMode,
    runtime::{Catalog, activate, request},
};
use serde::Deserialize;
use std::io;

#[cfg(any(windows, test))]
mod layout;
#[cfg(any(windows, test))]
mod selection;
#[cfg(any(windows, test))]
mod suggestion;

const ID: &str = "native.run";
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Refresh,
    Open { id: String },
    Capture,
    Pause { paused: bool },
    Settings,
}

fn perform(c: &Catalog, cmd: Command) -> io::Result<&'static str> {
    let req = match cmd {
        Command::Refresh => return Ok(""),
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
    #[cfg(windows)]
    let result =
        native_bridge::host::dispatch(c, &req).map_err(|_| io::ErrorKind::ConnectionAborted)?;
    #[cfg(not(windows))]
    let result = native_bridge::host::handle(c, &req);
    match result.status {
        native_contracts::Status::Accepted => Ok("Команда передана"),
        native_contracts::Status::Denied => Err(io::ErrorKind::PermissionDenied.into()),
        _ => Err(io::ErrorKind::NotFound.into()),
    }
}
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod registration;
#[cfg(windows)]
mod window;
fn main() {
    let mode = std::env::args_os().nth(1);
    #[cfg(windows)]
    if mode.as_deref() == Some(std::ffi::OsStr::new("--native-unregister")) {
        std::process::exit(i32::from(registration::unregister_self().is_err()));
    }
    if mode.as_deref() == Some(std::ffi::OsStr::new("--native-register")) {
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
                windows_sys::w!(
                    "Не удалось создать окно. Проверьте драйвер графики и повторите запуск."
                ),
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
    fn launcher_cannot_manage_links_or_open_install_directories() {
        for cmd in [
            r#"{"cmd":"folder","id":"native.pack"}"#,
            r#"{"cmd":"link","id":"native.clip","enabled":false}"#,
        ] {
            assert!(serde_json::from_str::<Command>(cmd).is_err());
        }
    }
}
