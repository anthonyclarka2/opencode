//! Deterministic scenes for the Agent Dashboard (`--scene agent-dashboard`).

use opencode_feature_agent_dashboard::{AgentDashboardHost, LoadPhase};

use crate::{App, Route};

pub fn setup(s: &mut App) {
    crate::scenes::open_scene(s);
    s.finish_stream();
    *s.route = Route::Dashboard;
}

pub fn setup_default(s: &mut App) {
    setup(s);
    crate::agent_dashboard::seed_fixture(
        s,
        crate::agent_dashboard::fixture::fixture_snapshot(),
        Some(("alpha", "1", "P1-T2")),
    );
}

pub fn setup_empty(s: &mut App) {
    setup(s);
    crate::agent_dashboard::seed_fixture(
        s,
        crate::agent_dashboard::fixture::fixture_snapshot(),
        None,
    );
}

pub fn setup_unavailable(s: &mut App) {
    setup(s);
    let state = s.dashboard_mut();
    state.fixture = true;
    state.snapshot = None;
    state.load = LoadPhase::Unavailable;
    state.error = Some("Agent Dashboard plugin is not installed on this server".into());
}

pub fn setup_dirty(s: &mut App) {
    setup_default(s);
    crate::agent_dashboard::editor::seed_dirty(s.dashboard_mut());
}

pub fn setup_r4(s: &mut App) {
    setup(s);
    let mut snapshot = crate::agent_dashboard::fixture::fixture_snapshot();
    snapshot["auto"] = serde_json::json!({ "projects": ["alpha"], "grants": ["alpha/P1-T2"] });
    if let Some(tasks) = snapshot.get_mut("tasks").and_then(serde_json::Value::as_array_mut) {
        for task in tasks.iter_mut() {
            if task.get("id").and_then(serde_json::Value::as_str) == Some("P1-T2") {
                task["state"] = serde_json::json!("FAILED");
                task["lastEvent"] = serde_json::json!("Runner stopped before reporting. Inspect worktree.");
                task["revision"] = serde_json::json!("fixture-failed-revision");
            }
        }
        tasks.push(serde_json::json!({
            "id": "P1-T3", "project": "alpha", "phaseId": "1",
            "title": "Alpha running task",
            "state": "RUNNING",
            "revision": "fixture-running-revision",
            "instruction": "Inspect the running session output.",
            "kind": "phase", "tier": "impl", "localOk": true, "parentApproved": true,
            "runId": "P1-T3-fixture-run", "harness": "opencode", "pool": "qwen-local",
            "model": "strata/qwen4-35b-a3b-ud-q4_k_xl", "effortApplied": "default",
            "branch": "opencode-P1-T3",
            "worktree": "fixture/repo/alpha/.worktrees/opencode-P1-T3",
            "lastEvent": "Synthetic reply",
            "approvalDigest": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
        }));
    }
    snapshot["runRecords"] = serde_json::json!([{
        "runId": "P1-T3-fixture-run", "project": "alpha", "taskId": "P1-T3",
        "harness": "opencode", "model": "strata/qwen4-35b-a3b-ud-q4_k_xl",
        "effort": "default", "kind": "native", "pool": "qwen-local",
        "status": "running", "host": "fixture",
        "branch": "opencode-P1-T3",
        "worktree": "fixture/repo/alpha/.worktrees/opencode-P1-T3",
        "base": "fixture-base", "startedAt": "2026-12-24T00:00:00Z",
        "lastEvent": "Synthetic reply", "redacted": true,
        "events": [
            { "kind": "init", "harness": "opencode", "stream": "system", "summary": "session started", "redacted": true },
            { "kind": "progress", "harness": "opencode", "stream": "stdout", "summary": "Synthetic reply", "detail": "Synthetic reply", "redacted": true }
        ]
    }]);
    crate::agent_dashboard::seed_fixture(s, snapshot, Some(("alpha", "1", "P1-T3")));
}

pub fn setup_r4_log(s: &mut App) {
    setup_r4(s);
    let state = s.dashboard_mut();
    state.log.open = true;
    state.log.selected_run = Some("P1-T3-fixture-run".into());
}
