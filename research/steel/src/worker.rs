use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpListener,
    os::{fd::AsFd, unix::net::UnixStream},
    process::Command,
};
use steel::steel_vm::engine::Engine;

#[link(name = "sandbox")]
unsafe extern "C" {
    fn sandbox_init(
        profile: *const libc::c_char,
        flags: u64,
        error: *mut *mut libc::c_char,
    ) -> libc::c_int;
}

pub(super) fn run() -> Result<(), Box<dyn std::error::Error>> {
    // Apply after dyld has mapped the executable and before taking any plugin input.
    let profile = c"(version 1)(deny default)(allow file-read-metadata (literal \"/\"))";
    // SAFETY: profile is a static C string. No error buffer is requested.
    if unsafe { sandbox_init(profile.as_ptr(), 0, std::ptr::null_mut()) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    if std::fs::read("/etc/hosts").is_ok()
        || Command::new("/usr/bin/true").status().is_ok()
        || TcpListener::bind("127.0.0.1:0").is_ok()
    {
        return Err("worker isolation failed".into());
    }
    let mut vm = Engine::new_sandboxed();
    // The parent owns a private duplex socket. Scheme stdout never carries replies.
    let mut replies = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
    let mut input = BufReader::new(replies.try_clone()?);
    replies.write_all(b"R")?;
    let mut frame = String::new();
    input.by_ref().take(256 * 1024).read_line(&mut frame)?;
    if !frame.ends_with('\n') {
        return Err("missing or oversized snapshot".into());
    }
    let (entry, module): (String, String) = serde_json::from_str(&frame)?;
    vm.register_steel_module("theme.scm".into(), module);
    vm.run(
        "(define (theme-scheme) 'system)
            (define (set-theme-scheme! s) s)
            (define (log! kind) kind)
            (define (run-command! id) id)",
    )?;
    if vm.run(entry).is_err()
        || !["cycle-theme", "compact"]
            .iter()
            .all(|name| vm.extract_value(name).is_ok_and(|v| v.is_function()))
    {
        replies.write_all(b"E")?;
        // Retain the candidate until the parent receives the rejection and closes the socket.
        input.read_exact(&mut [0])?;
        return Err("rejected snapshot".into());
    }
    replies.write_all(b"A")?;
    let mut command = [0];
    while input.read(&mut command)? != 0 {
        let call = match command[0] {
            b'T' => "cycle-theme",
            b'C' => "compact",
            b'X' => "stress",
            _ => return Err("unknown command".into()),
        };
        let procedure = vm.extract_value(call)?;
        let value = vm.call_function_with_args(procedure, vec![])?;
        let reply = match value.to_string().as_str() {
            "light" => b'L',
            "dark" => b'D',
            "system" => b'S',
            "\"session.compact\"" => b'C',
            _ => b'E',
        };
        replies.write_all(&[reply])?;
    }
    Ok(())
}
