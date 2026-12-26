#[path = "support/snapshot.rs"]
mod snapshot;
use snapshot::digest;
#[path = "host/lifecycle.rs"]
mod lifecycle;

const MANIFEST: &str = include_str!("../fixture/plugin.toml");
const ENTRY: &str = include_str!("../fixture/init.scm");
const MODULE: &str = include_str!("../fixture/theme.scm");

#[test]
fn approval_covers_the_import_only_for_scheme() {
    let js = MANIFEST.replace("init.scm", "init.js");
    assert_eq!(digest(&js, ENTRY, MODULE), digest(&js, ENTRY, "changed"));
    assert_ne!(
        digest(MANIFEST, ENTRY, MODULE),
        digest(MANIFEST, ENTRY, "changed")
    );
}

#[test]
fn approved_snapshot_wins_over_disk() {
    let mut vm = steel::steel_vm::engine::Engine::new_sandboxed();
    vm.register_steel_module("theme.scm".into(), MODULE.replace("'light", "'dark"));
    let result = vm
        .compile_and_run_raw_program_with_path(
            r#"(require "theme.scm") (next 'system)"#,
            std::fs::canonicalize("fixture/init.scm").unwrap(),
        )
        .unwrap();
    assert_eq!(result.last().unwrap().to_string(), "dark");
}
