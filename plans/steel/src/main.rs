//! Run only the fixed research inputs. Use an external watchdog for each invocation.
use std::{
    env,
    time::{Duration, Instant},
};
use steel::steel_vm::{engine::Engine, interrupt::InterruptHandler};

#[cfg(target_os = "macos")]
mod worker;

#[global_allocator]
static HEAP: cap::Cap<std::alloc::System> = cap::Cap::new(std::alloc::System, usize::MAX);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let case = env::args().nth(1).ok_or("missing probe")?;
    #[cfg(target_os = "macos")]
    if case == "worker" {
        return worker::run();
    }
    let mut vm = Engine::new_sandboxed();
    let source = match case.as_str() {
        "compile" => "(+ 1 2)\n".repeat(50_000),
        "macro" => "(define-syntax again (syntax-rules () ((again) (again)))) (again)".into(),
        "loop" => "(define (spin) (spin)) (spin)".into(),
        "memory" | "capped" => "(string-length (make-string 33554432 #\\x))".into(),
        "fs" => r#"(open-input-file "plugin.toml")"#.into(),
        "process" => {
            r#"(require-builtin steel/process) (spawn-process (command "/usr/bin/true" '()))"#
                .into()
        }
        "tcp" => "(require-builtin steel/tcp) (procedure? tcp-connect)".into(),
        "native" => "(feature-dylib-build?)".into(),
        "import" => r#"(require "theme.scm") (next 'system)"#.into(),
        "outside" => r#"(require "../outside.scm") marker"#.into(),
        "syntax" => "(define broken".into(),
        _ => return Err("unknown probe".into()),
    };
    if case == "capped" {
        HEAP.set_limit(HEAP.allocated() + 8 * 1024 * 1024)
            .map_err(|()| "could not set heap cap")?;
    }
    let limit = if case == "memory" { 2000 } else { 100 };
    let timer = InterruptHandler::new(&mut vm, Duration::from_millis(limit));
    let path = std::fs::canonicalize("init.scm")?;
    let start = Instant::now();
    let result = timer.run_with_timeout(|| {
        if case == "compile" || case == "macro" {
            vm.emit_raw_program_no_path(source)
                .map(|_| String::from("compiled"))
        } else {
            vm.compile_and_run_raw_program_with_path(source, path)
                .map(|values| values.last().map(ToString::to_string).unwrap_or_default())
        }
    });
    let elapsed = start.elapsed();
    match result {
        Ok(value) => println!("{case} {elapsed:?} OK {value}"),
        Err(error) => println!("{case} {elapsed:?} {error} {:?}", error.span()),
    }
    Ok(())
}
