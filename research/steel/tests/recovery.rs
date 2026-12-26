#![cfg(target_os = "macos")]
#[path = "support/snapshot.rs"]
mod snapshot;
#[path = "support/worker.rs"]
mod worker;
use snapshot::digest;
use std::time::Duration;
use worker::{Failure, Worker};

const MANIFEST: &str = include_str!("../fixture/plugin.toml");
const ENTRY: &str = include_str!("../fixture/init.scm");
const MODULE: &str = include_str!("../fixture/theme.scm");

#[test]
fn worker_requires_isolation_before_loading_code() {
    let mut w = Worker::boot().unwrap();
    let mut input = serde_json::to_vec(&(ENTRY, MODULE)).unwrap();
    input.push(b'\n');
    assert_eq!(w.exchange(&input, Duration::from_secs(2)), Ok(b'A'));
    assert_eq!(w.exchange(b"T", Duration::from_secs(1)), Ok(b'L'));
}

#[path = "support/supervisor.rs"]
mod supervisor;
use supervisor::{Snapshot, Supervisor, Trust};

fn example(module: &str) -> Snapshot {
    Snapshot {
        entry: ENTRY.into(),
        module: module.into(),
    }
}

#[test]
fn each_policy_keeps_the_last_approved_generation() {
    for trust in [Trust::Personal, Trust::Installed] {
        let mut host = Supervisor::enabled(trust, false);
        let old = example(MODULE);
        let approved = old.digest();
        host.reload(old, Some(approved)).unwrap();
        let changed = MODULE.replace("'light", "'dark");
        let next = example(&changed);
        let result = host.reload(next, Some(approved));
        if trust == Trust::Installed {
            assert_eq!(result, Err(Failure::Approval));
            assert_eq!(host.call(b'T'), Ok(b'L'));
            let next = example(&changed);
            let digest = next.digest();
            host.reload(next, Some(digest)).unwrap();
        } else {
            result.unwrap();
        }
        assert_eq!(host.call(b'T'), Ok(b'D'));
        let pid = host.pid();
        let outside = std::fs::canonicalize("outside.scm").unwrap();
        let mut bad = example(MODULE);
        bad.entry = format!("(require \"{}\") marker\n{ENTRY}", outside.display());
        let hash = bad.digest();
        assert_eq!(host.reload(bad, Some(hash)), Err(Failure::Rejected));
        assert_eq!(pid, host.pid());
        assert_eq!(host.call(b'C'), Err(Failure::Approval));
        host.crash();
        assert_eq!(host.call(b'C'), Err(Failure::Disconnected));
        assert_ne!(pid, host.pid());
        assert_eq!(host.call(b'T'), Ok(b'D'));
        assert_eq!(host.call(b'C'), Err(Failure::Approval));
        assert_eq!(host.writes, 0);
        host.revoke();
        assert_eq!(host.call(b'T'), Err(Failure::Disconnected));
        assert_eq!(
            host.reload(example(MODULE), Some(approved)),
            Err(Failure::Approval)
        );
    }
}

#[test]
fn deadline_and_memory_restart_without_command_replay() {
    for trust in [Trust::Personal, Trust::Installed] {
        let mut host = Supervisor::enabled(trust, true);
        for (body, reason) in [
            ("(stress)", Failure::Deadline),
            (
                "(string-length (make-string 134217728 #\\x))",
                Failure::Memory,
            ),
        ] {
            let mut snapshot = example(MODULE);
            snapshot
                .entry
                .push_str(&format!("\n(define (stress) {body})"));
            let approved = snapshot.digest();
            host.reload(snapshot, Some(approved)).unwrap();
            let pid = host.pid();
            assert_eq!(host.call(b'X'), Err(reason));
            assert_ne!(pid, host.pid());
            assert_eq!(host.call(b'T'), Ok(b'L'));
        }
        let mut huge = example(MODULE);
        huge.entry = "(+ 1 2)\n".repeat(27000);
        let hash = huge.digest();
        let pid = host.pid();
        assert_eq!(host.reload(huge, Some(hash)), Err(Failure::Deadline));
        assert_eq!(host.pid(), pid);
        host.crash();
        assert_eq!(host.call(b'C'), Err(Failure::Disconnected));
        assert_eq!(host.writes, 0);
        assert_eq!(host.call(b'C'), Ok(b'C'));
        assert_eq!(host.writes, 1);
    }
}

#[test]
fn missing_command_cannot_become_the_recovery_copy() {
    let mut host = Supervisor::enabled(Trust::Personal, false);
    let mut bad = example(MODULE);
    bad.entry = "(define compact 0)".into();
    assert_eq!(host.reload(bad, None), Err(Failure::Rejected));
}

#[test]
fn revoked_personal_source_cannot_reload() {
    let mut host = Supervisor::enabled(Trust::Personal, true);
    host.revoke();
    assert_eq!(host.reload(example(MODULE), None), Err(Failure::Approval));
}
