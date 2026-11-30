//! The raw WebAssembly ABI for ScriptSaber Studio's browser host.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ptr;
use std::str;

use studio_engine::{CommandOutput, Session};

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Input = 1,
    Empty = 2,
    Text = 3,
    Json = 4,
    Session = 5,
    InvalidSession = 6,
    InvalidBuffer = 7,
    InvalidUtf8 = 8,
    UnknownCommand = 9,
    CommandError = 10,
    HandleLimit = 11,
}

struct Buffer {
    kind: Kind,
    bytes: Vec<u8>,
}

impl Buffer {
    fn text(kind: Kind, text: impl Into<String>) -> Self {
        Self {
            kind,
            bytes: text.into().into_bytes(),
        }
    }

    fn command_output(output: CommandOutput<'_>) -> Self {
        match output {
            CommandOutput::Text(text) => Self::text(Kind::Text, text),
            CommandOutput::Json(json) => Self::text(Kind::Json, json.to_string()),
            CommandOutput::Steps(steps) => Self::text(Kind::Json, steps.to_string()),
        }
    }
}

type CallResult<T> = Result<T, Buffer>;

struct State {
    last_handle: u32,
    buffers: BTreeMap<u32, Buffer>,
    sessions: BTreeMap<u32, Session>,
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State {
        last_handle: 0,
        buffers: BTreeMap::new(),
        sessions: BTreeMap::new(),
    }) };
}

impl State {
    fn next_handle(&mut self) -> Option<u32> {
        self.last_handle = self.last_handle.checked_add(1)?;
        Some(self.last_handle)
    }

    fn respond(&mut self, call: impl FnOnce(&mut Self) -> CallResult<Buffer>) -> u32 {
        // Reserve a response handle before any operation can change a session.
        let Some(handle) = self.next_handle() else {
            return 0;
        };
        let reply = call(self).unwrap_or_else(|error| error);
        self.buffers.insert(handle, reply);
        handle
    }

    fn alloc(&mut self, length: u32) -> u32 {
        let mut bytes = Vec::new();
        if bytes.try_reserve_exact(length as usize).is_err() {
            return 0;
        }
        let Some(handle) = self.next_handle() else {
            return 0;
        };
        bytes.resize(length as usize, 0);
        self.buffers.insert(
            handle,
            Buffer {
                kind: Kind::Input,
                bytes,
            },
        );
        handle
    }

    fn create_session(&mut self, session: studio_engine::Result<Session>) -> CallResult<Buffer> {
        let session =
            session.map_err(|error| Buffer::text(Kind::CommandError, error.to_string()))?;
        let handle = self
            .next_handle()
            .ok_or_else(|| Buffer::text(Kind::HandleLimit, "session handles exhausted"))?;
        self.sessions.insert(handle, session);
        Ok(Buffer::text(Kind::Session, handle.to_string()))
    }
}

fn input<'a>(buffers: &'a BTreeMap<u32, Buffer>, handle: u32, field: &str) -> CallResult<&'a str> {
    let buffer = buffers
        .get(&handle)
        .filter(|buffer| buffer.kind == Kind::Input)
        .ok_or_else(|| {
            Buffer::text(Kind::InvalidBuffer, format!("invalid {field} input handle"))
        })?;
    str::from_utf8(&buffer.bytes).map_err(|error| {
        Buffer::text(
            Kind::InvalidUtf8,
            format!("invalid UTF-8 in {field} at byte {}", error.valid_up_to()),
        )
    })
}

fn invalid_session() -> Buffer {
    Buffer::text(Kind::InvalidSession, "invalid session handle")
}

/// Allocate a zero-filled input buffer. Zero means allocation failure.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn studio_alloc_v1(length: u32) -> u32 {
    STATE.with_borrow_mut(|state| state.alloc(length))
}

/// Free an input or response buffer. Returns one if freed, zero for an invalid handle.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn studio_free_v1(buffer: u32) -> u32 {
    STATE.with_borrow_mut(|state| u32::from(state.buffers.remove(&buffer).is_some()))
}

/// Return the address of a live buffer, or null for an empty or invalid buffer.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn studio_buffer_ptr_v1(buffer: u32) -> *mut u8 {
    STATE.with_borrow_mut(|state| {
        state
            .buffers
            .get_mut(&buffer)
            .filter(|buffer| !buffer.bytes.is_empty())
            .map_or(ptr::null_mut(), |buffer| buffer.bytes.as_mut_ptr())
    })
}

/// Return a buffer's byte length, or zero for an invalid handle.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn studio_buffer_len_v1(buffer: u32) -> usize {
    STATE.with_borrow(|state| {
        state
            .buffers
            .get(&buffer)
            .map_or(0, |buffer| buffer.bytes.len())
    })
}

/// Return a buffer's kind code, or zero for an invalid handle.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn studio_buffer_kind_v1(buffer: u32) -> u32 {
    STATE.with_borrow(|state| {
        state
            .buffers
            .get(&buffer)
            .map_or(0, |buffer| buffer.kind as u32)
    })
}

/// Open a new session from a document name and source, supplied as separate buffers.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn studio_session_new_v1(name: u32, source: u32) -> u32 {
    STATE.with_borrow_mut(|state| {
        state.respond(|state| {
            let name = input(&state.buffers, name, "document name")?;
            let source = input(&state.buffers, source, "source")?;
            state.create_session(Session::new(name, source))
        })
    })
}

/// Open a different document in a live session, keeping its view and advancing the revision.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn studio_session_open_v1(session: u32, name: u32, source: u32) -> u32 {
    STATE.with_borrow_mut(|state| {
        state.respond(|state| {
            let session = state
                .sessions
                .get_mut(&session)
                .ok_or_else(invalid_session)?;
            let name = input(&state.buffers, name, "document name")?;
            let source = input(&state.buffers, source, "source")?;
            session
                .open_source(name, source)
                .map_err(|error| Buffer::text(Kind::CommandError, error.to_string()))?;
            Ok(Buffer::text(Kind::Empty, ""))
        })
    })
}

/// Open a new session from a built-in example name supplied in a buffer.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn studio_session_example_v1(name: u32) -> u32 {
    STATE.with_borrow_mut(|state| {
        state.respond(|state| {
            let name = input(&state.buffers, name, "example name")?;
            state.create_session(Session::from_example(name))
        })
    })
}

/// Restore a new session from a TOML session snapshot supplied in a UTF-8 buffer.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn studio_session_restore_v1(toml: u32) -> u32 {
    STATE.with_borrow_mut(|state| {
        state.respond(|state| {
            let snapshot = input(&state.buffers, toml, "session snapshot")?;
            state.create_session(Session::restore(snapshot))
        })
    })
}

/// Drop a session and return an empty response or an error.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn studio_session_drop_v1(session: u32) -> u32 {
    STATE.with_borrow_mut(|state| {
        state.respond(|state| {
            state
                .sessions
                .remove(&session)
                .ok_or_else(invalid_session)?;
            Ok(Buffer::text(Kind::Empty, ""))
        })
    })
}

/// Run a logical Engine command supplied in a UTF-8 buffer and return a response handle.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn studio_execute_v1(session: u32, command: u32) -> u32 {
    STATE.with_borrow_mut(|state| {
        state.respond(|state| {
            let session = state
                .sessions
                .get_mut(&session)
                .ok_or_else(invalid_session)?;
            let line = input(&state.buffers, command, "command")?
                .trim_end_matches(['\r', '\n'])
                .trim_start();
            let (command, args) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            let mut reply = Buffer::text(Kind::Empty, "");
            let handled = session
                .execute(command, args.trim_start(), |output| {
                    reply = Buffer::command_output(output);
                    Ok(())
                })
                .map_err(|error| Buffer::text(Kind::CommandError, error.to_string()))?;
            if handled {
                Ok(reply)
            } else {
                Err(Buffer::text(
                    Kind::UnknownCommand,
                    format!("unknown logical command: {command}"),
                ))
            }
        })
    })
}

#[cfg(test)]
mod tests;
