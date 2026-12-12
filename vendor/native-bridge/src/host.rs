//! Typed request broker. Each client owns one session-local connection per request.
use native_contracts::{Action, Request, Response, Status, runtime::Catalog};
use serde_json::{Value, json};
use std::io;

pub fn handle(catalog: &Catalog, req: &Request) -> Response<Value> {
    let (status, result) = match &req.action {
        Action::Hello {} => (
            Status::Ok,
            Some(json!({"protocol":native_contracts::PROTOCOL,"service":"native.host"})),
        ),
        Action::Catalog {} => (Status::Ok, Some(json!(catalog.list()))),
        _ if !catalog.enabled(req.sender.as_str()) => (Status::Denied, None),
        _ => match catalog.dispatch(req) {
            Ok(process) => (Status::Accepted, Some(json!({"pid":process.id()}))),
            Err(e) => (
                match e.kind() {
                    io::ErrorKind::PermissionDenied => Status::Denied,
                    io::ErrorKind::NotFound => Status::Unavailable,
                    io::ErrorKind::InvalidInput => Status::InvalidArguments,
                    io::ErrorKind::TimedOut => Status::TimedOut,
                    io::ErrorKind::Unsupported => Status::Unsupported,
                    _ => Status::Unavailable,
                },
                None,
            ),
        },
    };
    Response {
        request_id: req.request_id.clone(),
        status,
        result,
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::{
        instance::{SingleInstance, current_session_id},
        ipc::{PipeListener, connect_pipe, read_frame, write_frame},
    };
    use std::{
        fs::File,
        io::Read,
        os::windows::io::AsRawHandle,
        thread,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;
    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
    fn read_bounded(stream: &mut File) -> Result<Vec<u8>> {
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut bytes = Vec::new();
        let mut need = 4;
        loop {
            if Instant::now() >= deadline {
                return Err(io::Error::from(io::ErrorKind::TimedOut).into());
            }
            let mut count = 0;
            // Peek before reading so an idle client cannot monopolise the host.
            if unsafe {
                PeekNamedPipe(
                    stream.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut count,
                    std::ptr::null_mut(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error().into());
            }
            if count == 0 {
                thread::sleep(Duration::from_millis(5));
                continue;
            }
            let old = bytes.len();
            let size = (count as usize).min(need - old);
            bytes.resize(old + size, 0);
            stream.read_exact(&mut bytes[old..])?;
            if bytes.len() == 4 && need == 4 {
                let n = u32::from_le_bytes(bytes[..4].try_into()?) as usize;
                if !(1..=crate::ipc::MAX_FRAME).contains(&n) {
                    return Err("invalid size".into());
                }
                need += n;
            }
            if bytes.len() == need {
                return Ok(read_frame(&mut bytes.as_slice())?);
            }
        }
    }
    pub fn call(req: &Request) -> Result<Response<Value>> {
        let mut pipe = connect_pipe("host", current_session_id()?, Duration::from_millis(400))?;
        write_frame(&mut pipe, &native_contracts::encode_payload(req)?)?;
        let body = read_frame(&mut pipe)?;
        Ok(Response::decode(&body, req)?)
    }
    fn serve_one(catalog: &Catalog, mut pipe: File) -> Result<()> {
        let req = Request::decode(&read_bounded(&mut pipe)?)?;
        let response = handle(catalog, &req);
        write_frame(&mut pipe, &response.encode_payload()?)?;
        Ok(())
    }
    pub fn serve(once: bool) -> Result<()> {
        let _guard = SingleInstance::acquire("host")?;
        let mut listener = PipeListener::bind("host", current_session_id()?)?;
        let catalog = Catalog::current()?;
        if once {
            return serve_one(&catalog, listener.accept()?);
        }
        let (tx, rx) = std::sync::mpsc::sync_channel::<File>(16);
        let clients = std::sync::Arc::new(std::sync::Mutex::new(rx));
        for _ in 0..4 {
            let clients = clients.clone();
            let catalog = catalog.clone();
            thread::spawn(move || {
                loop {
                    let conn = clients.lock().unwrap().recv();
                    let Ok(pipe) = conn else { break };
                    let _ = serve_one(&catalog, pipe);
                }
            });
        }
        loop {
            let _ = tx.try_send(listener.accept()?);
        }
    }
}
#[cfg(windows)]
pub use windows::{call, serve};
