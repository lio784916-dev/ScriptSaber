//! Windows-only local transport for commands to an open Studio window.

mod security;
mod windows_io;

use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, RecvTimeoutError, Sender},
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::Value;
use windows_sys::Win32::Foundation::{ERROR_BROKEN_PIPE, ERROR_NO_DATA, HANDLE};

use windows_io::{Event, Pipe, timed_out};

pub const MAX_REQUEST_BYTES: usize = 16 * 1024 * 1024;
const MAX_RESPONSE_BYTES: usize = 64 * 1024 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
const CLIENT_TIMEOUT: Duration = Duration::from_secs(35);
const ACK: u8 = 1;

#[derive(Debug, PartialEq)]
pub enum Response {
    Empty,
    Text(String),
    Json(Value),
    Error(String),
}

pub struct Request {
    pub command: String,
    reply: Sender<Response>,
    pending: Arc<AtomicBool>,
}

impl Request {
    /// Lets a host avoid applying work that remained queued after a client disconnected.
    pub fn is_pending(&self) -> bool {
        self.pending.load(Ordering::Acquire)
    }

    pub fn respond(self, response: Response) {
        let _ = self.reply.send(response);
    }
}

pub struct LiveServer {
    shutdown: Arc<Event>,
    worker: Option<JoinHandle<()>>,
}

impl LiveServer {
    /// Binds the endpoint before returning. Dispatch must enqueue the request without
    /// blocking on the window thread. Only the window thread may execute the command.
    pub fn start(
        name: &str,
        dispatch: impl Fn(Request) -> io::Result<()> + Send + 'static,
    ) -> io::Result<Self> {
        let path = pipe_path(name)?;
        let shutdown = Arc::new(Event::new()?);
        let pipe = Pipe::server(&path, Arc::clone(&shutdown))?;
        let stop = Arc::clone(&shutdown);
        let worker = thread::Builder::new()
            .name("studio-live-pipe".into())
            .spawn(move || serve(&pipe, &stop, dispatch))?;
        Ok(Self {
            shutdown,
            worker: Some(worker),
        })
    }
}

impl Drop for LiveServer {
    fn drop(&mut self) {
        self.shutdown.signal();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub fn validate_name(name: &str) -> io::Result<()> {
    if (1..=128).contains(&name.len())
        && !matches!(name, "." | "..")
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
    {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "expected a local pipe name with 1–128 ASCII letters, digits, dots, underscores, or hyphens",
    ))
}

fn pipe_path(name: &str) -> io::Result<Vec<u16>> {
    validate_name(name)?;
    Ok(format!(r"\\.\pipe\{name}")
        .encode_utf16()
        .chain([0])
        .collect())
}

pub fn connect(name: &str, command: &str) -> io::Result<Response> {
    connect_checked(name, command, security::verify_current_user_owner)
}

fn connect_checked(
    name: &str,
    command: &str,
    validate_owner: impl FnOnce(HANDLE) -> io::Result<()>,
) -> io::Result<Response> {
    check_length(command.len(), MAX_REQUEST_BYTES)?;
    let deadline = Instant::now() + CLIENT_TIMEOUT;
    let pipe = Pipe::client(&pipe_path(name)?, deadline)?;
    validate_owner(pipe.raw())?;
    write_frame(&pipe, command.as_bytes(), deadline)?;
    let frame = read_frame(&pipe, MAX_RESPONSE_BYTES, deadline)?;
    pipe.write_all(&[ACK], deadline)?;
    Response::decode(&frame)
}

fn serve(pipe: &Pipe, shutdown: &Event, dispatch: impl Fn(Request) -> io::Result<()>) {
    while !shutdown.is_signaled() {
        match pipe.accept() {
            Ok(()) => {
                let _ = transact(pipe, shutdown, &dispatch);
            }
            Err(error)
                if matches!(
                    error.raw_os_error().map(|code| code as u32),
                    Some(ERROR_BROKEN_PIPE | ERROR_NO_DATA)
                ) => {}
            Err(_) => break,
        }
        pipe.disconnect();
    }
}

fn transact(
    pipe: &Pipe,
    shutdown: &Event,
    dispatch: &impl Fn(Request) -> io::Result<()>,
) -> io::Result<()> {
    let command = String::from_utf8(read_frame(
        pipe,
        MAX_REQUEST_BYTES,
        Instant::now() + IO_TIMEOUT,
    )?)
    .map_err(invalid_data)?;
    let (reply, response) = mpsc::channel();
    let pending = Arc::new(AtomicBool::new(true));
    let result = dispatch(Request {
        command,
        reply,
        pending: Arc::clone(&pending),
    })
    .and_then(|()| wait_for_response(pipe, shutdown, response));
    pending.store(false, Ordering::Release);

    let mut frame = result?.encode()?;
    if frame.len() > MAX_RESPONSE_BYTES {
        frame = Response::Error("Studio response exceeds the pipe size limit".into()).encode()?;
    }
    write_frame(pipe, &frame, Instant::now() + IO_TIMEOUT)?;

    // DisconnectNamedPipe discards unread bytes. Wait for the client to finish
    // reading, with the same cancellation and timeout as any other pipe read.
    let mut ack = [0];
    pipe.read_exact(&mut ack, Instant::now() + IO_TIMEOUT)?;
    if ack != [ACK] {
        return Err(invalid_data("invalid Studio pipe acknowledgment"));
    }
    Ok(())
}

fn wait_for_response(
    pipe: &Pipe,
    shutdown: &Event,
    response: Receiver<Response>,
) -> io::Result<Response> {
    let deadline = Instant::now() + RESPONSE_TIMEOUT;
    loop {
        if shutdown.is_signaled() {
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        let wait = deadline
            .checked_duration_since(Instant::now())
            .ok_or_else(timed_out)?
            .min(Duration::from_millis(25));
        match response.recv_timeout(wait) {
            Ok(response) => return Ok(response),
            Err(RecvTimeoutError::Timeout) => pipe.peer_waiting()?,
            Err(RecvTimeoutError::Disconnected) => {
                return Err(io::Error::from(io::ErrorKind::BrokenPipe));
            }
        }
    }
}

fn read_frame(pipe: &Pipe, max_bytes: usize, deadline: Instant) -> io::Result<Vec<u8>> {
    let mut header = [0; size_of::<u32>()];
    pipe.read_exact(&mut header, deadline)?;
    let length = u32::from_le_bytes(header) as usize;
    check_length(length, max_bytes)?;
    let mut frame = vec![0; length];
    pipe.read_exact(&mut frame, deadline)?;
    Ok(frame)
}

fn write_frame(pipe: &Pipe, frame: &[u8], deadline: Instant) -> io::Result<()> {
    pipe.write_all(&(frame.len() as u32).to_le_bytes(), deadline)?;
    pipe.write_all(frame, deadline)
}

fn check_length(length: usize, max_bytes: usize) -> io::Result<()> {
    if length > max_bytes {
        return Err(invalid_data(format!(
            "Studio pipe frame exceeds the {max_bytes}-byte limit"
        )));
    }
    Ok(())
}

impl Response {
    fn encode(self) -> io::Result<Vec<u8>> {
        let mut frame = Vec::new();
        match self {
            Self::Empty => frame.push(0),
            Self::Text(text) => {
                frame.push(1);
                frame.extend_from_slice(text.as_bytes());
            }
            Self::Json(value) => {
                frame.push(2);
                serde_json::to_writer(&mut frame, &value).map_err(invalid_data)?;
            }
            Self::Error(error) => {
                frame.push(3);
                frame.extend_from_slice(error.as_bytes());
            }
        }
        Ok(frame)
    }

    fn decode(frame: &[u8]) -> io::Result<Self> {
        let Some((&kind, content)) = frame.split_first() else {
            return Err(invalid_data("empty Studio pipe response"));
        };
        match kind {
            0 if content.is_empty() => Ok(Self::Empty),
            1 | 3 => {
                let content = std::str::from_utf8(content)
                    .map_err(invalid_data)?
                    .to_owned();
                Ok(if kind == 1 {
                    Self::Text(content)
                } else {
                    Self::Error(content)
                })
            }
            2 => serde_json::from_slice(content)
                .map(Self::Json)
                .map_err(invalid_data),
            _ => Err(invalid_data("invalid Studio pipe response type")),
        }
    }
}

fn invalid_data(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

#[cfg(test)]
mod tests;
