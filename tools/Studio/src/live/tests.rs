use std::ptr::{addr_of, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSidToSidW, GetSecurityInfo, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetSecurityDescriptorControl,
    SE_DACL_PROTECTED,
};

use super::security::{
    LocalAllocation, require_owner, verify_current_user_owner, with_current_user_sid,
};
use super::windows_io::{BUFFER_BYTES, check};
use super::*;

fn name() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("scriptsaber-studio-test-{}-{id}", std::process::id())
}

fn echo(request: Request) -> io::Result<()> {
    let text = request.command.clone();
    request.respond(Response::Text(text));
    Ok(())
}

fn client(name: &str) -> Pipe {
    Pipe::client(&pipe_path(name).unwrap(), Instant::now() + IO_TIMEOUT).unwrap()
}

#[test]
fn accepts_only_local_pipe_names() {
    assert!(validate_name("scriptsaber_1.0-124").is_ok());
    for name in [
        "",
        ".",
        "..",
        r"\\.\pipe\name",
        r"\\host\pipe\name",
        "a/b",
        "日本",
        "x\0",
    ] {
        assert!(validate_name(name).is_err(), "{name:?}");
    }
    assert!(validate_name(&"a".repeat(129)).is_err());
}

#[test]
fn created_pipe_has_one_protected_user_ace_and_keeps_its_first_instance() {
    let name = name();
    let _server = LiveServer::start(&name, echo).unwrap();
    assert!(LiveServer::start(&name, echo).is_err());
    let client = client(&name);
    verify_current_user_owner(client.raw()).unwrap();
    let mut dacl = null_mut();
    let mut descriptor = null_mut();
    assert_eq!(
        unsafe {
            GetSecurityInfo(
                client.raw(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                &mut dacl,
                null_mut(),
                &mut descriptor,
            )
        },
        ERROR_SUCCESS
    );
    let descriptor = LocalAllocation(descriptor);
    let mut control = 0;
    let mut revision = 0;
    check(unsafe { GetSecurityDescriptorControl(descriptor.0, &mut control, &mut revision) })
        .unwrap();
    assert_ne!(control & SE_DACL_PROTECTED, 0);
    assert!(!dacl.is_null());
    assert_eq!(unsafe { (*dacl).AceCount }, 1);
    let mut ace = null_mut();
    check(unsafe { GetAce(dacl, 0, &mut ace) }).unwrap();
    let ace = unsafe { &*ace.cast::<ACCESS_ALLOWED_ACE>() };
    assert_eq!(ace.Header.AceType, 0); // ACCESS_ALLOWED_ACE_TYPE
    let sid = addr_of!(ace.SidStart).cast_mut().cast();
    with_current_user_sid(|user| check(unsafe { EqualSid(user, sid) })).unwrap();
}

#[test]
fn rejects_a_mismatched_pipe_owner_before_writing_any_bytes() {
    let name = name();
    let server = Pipe::server(&pipe_path(&name).unwrap(), Arc::new(Event::new().unwrap())).unwrap();
    let (ready, accepted) = mpsc::channel();
    let observer = thread::spawn(move || {
        server.accept().unwrap();
        ready.send(()).unwrap();
        server.read_exact(&mut [0], Instant::now() + IO_TIMEOUT)
    });
    // Compare the real pipe's owner to the well-known null SID while exercising
    // the production order of connected-handle verification and command writes.
    let mut other = null_mut();
    check(unsafe { ConvertStringSidToSidW(windows_sys::core::w!("S-1-0-0"), &mut other) }).unwrap();
    let other = LocalAllocation(other);
    let error = connect_checked(&name, "private text", |pipe| {
        accepted.recv_timeout(IO_TIMEOUT).unwrap();
        unsafe { require_owner(pipe, other.0) }
    })
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(
        observer.join().unwrap().unwrap_err().raw_os_error(),
        Some(ERROR_BROKEN_PIPE as i32),
    );
}

#[test]
fn transfers_multiline_frames_and_reconnects_after_invalid_length() {
    let name = name();
    let _server = LiveServer::start(&name, echo).unwrap();
    let oversized = client(&name);
    oversized
        .write_all(&u32::MAX.to_le_bytes(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    assert!(
        oversized
            .read_exact(&mut [0], Instant::now() + IO_TIMEOUT)
            .is_err()
    );
    drop(oversized);
    let text = "日本語\r\n\n\"".repeat(BUFFER_BYTES as usize);
    assert_eq!(connect(&name, &text).unwrap(), Response::Text(text));
}

#[test]
fn abandons_the_reply_when_the_client_disconnects() {
    let name = name();
    let (queued, received) = mpsc::channel();
    let _server = LiveServer::start(&name, move |request| {
        if request.command == "hold" {
            queued.send(request).unwrap();
            Ok(())
        } else {
            echo(request)
        }
    })
    .unwrap();
    let client = client(&name);
    write_frame(&client, b"hold", Instant::now() + IO_TIMEOUT).unwrap();
    let held = received.recv_timeout(IO_TIMEOUT).unwrap();
    assert!(held.is_pending());
    drop(client);
    let started = Instant::now();
    assert_eq!(
        connect(&name, "continue").unwrap(),
        Response::Text("continue".into())
    );
    assert!(started.elapsed() < IO_TIMEOUT);
    assert!(!held.is_pending());
}

#[test]
fn joins_while_waiting_for_a_connection_or_client_io() {
    let idle_name = name();
    let idle = LiveServer::start(&idle_name, echo).unwrap();
    thread::sleep(Duration::from_millis(50));
    stop_and_reopen(idle, &idle_name);

    let read_name = name();
    let reader = LiveServer::start(&read_name, echo).unwrap();
    let stalled = client(&read_name);
    stalled
        .write_all(&[8, 0], Instant::now() + IO_TIMEOUT)
        .unwrap();
    thread::sleep(Duration::from_millis(50));
    stop_and_reopen(reader, &read_name);
    drop(stalled);

    let write_name = name();
    let writer = LiveServer::start(&write_name, |request| {
        request.respond(Response::Text("x".repeat(8 * BUFFER_BYTES as usize)));
        Ok(())
    })
    .unwrap();
    let stalled = client(&write_name);
    write_frame(&stalled, b"reply", Instant::now() + IO_TIMEOUT).unwrap();
    let mut header = [0; 4];
    stalled
        .read_exact(&mut header, Instant::now() + IO_TIMEOUT)
        .unwrap();
    assert!(u32::from_le_bytes(header) > BUFFER_BYTES);
    thread::sleep(Duration::from_millis(50));
    stop_and_reopen(writer, &write_name);
    drop(stalled);
}

fn stop_and_reopen(server: LiveServer, name: &str) {
    let started = Instant::now();
    drop(server);
    assert!(started.elapsed() < Duration::from_secs(2));
    let _next = LiveServer::start(name, echo).unwrap();
}
