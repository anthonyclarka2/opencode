//! Phase R4 run controls, Auto dispatch toggle, recovery, and explicit control state machine.

use std::sync::{Arc, Mutex};

use opencode_kit::client::DashboardCommandError;
use rune::Tx;
use serde_json::{Value, json};

use crate::host::AgentDashboardHost;
use crate::model::{self, DetailTarget};

#[path = "control_fixture.rs"]
mod control_fixture;
#[path = "control_ui.rs"]
mod control_ui;

pub use control_ui::{phase_controls, planning_controls, project_controls, task_controls};
use control_fixture::{
    fixture_cancel, fixture_complete, fixture_pause_auto, fixture_preview, fixture_recover, fixture_requeue,
    fixture_run, fixture_set_auto,
};
use crate::state::{Event, LoadPhase, State, apply_effect, step};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewCheckState {
    pub key: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunPreviewState {
    pub revision: String,
    pub digest: Option<String>,
    pub branch: Option<String>,
    pub worktree: Option<String>,
    pub runner: String,
    pub checks: Vec<PreviewCheckState>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum ControlPhase {
    #[default]
    Idle,
    Previewing {
        request_id: u64,
    },
    PreviewReady {
        request_id: u64,
        preview: RunPreviewState,
    },
    Starting {
        request_id: u64,
    },
    Cancelling {
        request_id: u64,
    },
    Requeueing {
        request_id: u64,
    },
    Completing {
        request_id: u64,
    },
    SettingAuto {
        request_id: u64,
        enabled: bool,
    },
    Pausing {
        request_id: u64,
    },
    Recovering {
        request_id: u64,
    },
    ConfirmCancel {
        revision: String,
        run_id: String,
    },
    Notice {
        message: String,
    },
    Error {
        message: String,
    },
}

impl ControlPhase {
    pub fn busy(&self) -> bool {
        matches!(
            self,
            Self::Previewing { .. }
                | Self::Starting { .. }
                | Self::Cancelling { .. }
                | Self::Requeueing { .. }
                | Self::Completing { .. }
                | Self::SettingAuto { .. }
                | Self::Pausing { .. }
                | Self::Recovering { .. }
        )
    }

    pub fn request_id(&self) -> Option<u64> {
        match self {
            Self::Previewing { request_id }
            | Self::PreviewReady { request_id, .. }
            | Self::Starting { request_id }
            | Self::Cancelling { request_id }
            | Self::Requeueing { request_id }
            | Self::Completing { request_id }
            | Self::SettingAuto { request_id, .. }
            | Self::Pausing { request_id }
            | Self::Recovering { request_id } => Some(*request_id),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    PreviewRun,
    Run,
    Cancel,
    Requeue,
    Complete,
    SetAuto,
    PauseAuto,
    Recover,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlSuccess {
    Preview(RunPreviewState),
    Ack {
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlFailure {
    pub message: String,
    pub unavailable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlOutcome {
    pub request_id: u64,
    pub kind: ControlKind,
    pub result: Result<ControlSuccess, ControlFailure>,
}

#[derive(Debug, Default)]
pub struct ControlState {
    pub phase: ControlPhase,
    pub preview: Option<RunPreviewState>,
    pub preview_target: Option<(String, String)>,
    pub seq: u64,
    pub results: Arc<Mutex<Vec<ControlOutcome>>>,
}

pub(super) fn field_str(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|text| !text.is_empty())
}

fn failure(message: impl Into<String>, unavailable: bool) -> ControlFailure {
    ControlFailure {
        message: message.into(),
        unavailable,
    }
}

fn command_failure(error: DashboardCommandError) -> ControlFailure {
    match error {
        DashboardCommandError::Unavailable => failure(
            "The Agent Dashboard server plugin is unavailable or read-only.",
            true,
        ),
        DashboardCommandError::Rejected(message) | DashboardCommandError::Other(message) => {
            failure(message, false)
        }
    }
}

fn parse_preview(output: &Value) -> Result<RunPreviewState, ControlFailure> {
    if output.get("kind").and_then(Value::as_str) != Some("run") {
        return Err(failure("Run preview response was missing its preview", false));
    }
    let preview = output
        .get("preview")
        .filter(|value| value.is_object())
        .ok_or_else(|| failure("Run preview response was missing its preview", false))?;
    let revision = field_str(preview, "revision")
        .ok_or_else(|| failure("Run preview did not include a revision", false))?;
    let runner = preview
        .get("runner")
        .filter(|value| value.is_object())
        .map(format_runner)
        .unwrap_or_else(|| "runner unresolved".into());
    let mut checks = Vec::new();
    if let Some(items) = preview.get("checks").and_then(Value::as_array) {
        for item in items {
            checks.push(PreviewCheckState {
                key: field_str(item, "key").unwrap_or_default(),
                ok: item.get("ok").and_then(Value::as_bool).unwrap_or(false),
                detail: field_str(item, "detail").unwrap_or_default(),
            });
        }
    }
    Ok(RunPreviewState {
        revision,
        digest: field_str(preview, "digest"),
        branch: field_str(preview, "branch"),
        worktree: field_str(preview, "worktree"),
        runner,
        checks,
    })
}

fn format_runner(runner: &Value) -> String {
    if let Some(error) = field_str(runner, "error") {
        return format!("error: {error}");
    }
    let mut parts = Vec::new();
    if let Some(harness) = field_str(runner, "harness") {
        parts.push(format!("harness {harness}"));
    }
    if let Some(pool) = field_str(runner, "pool") {
        parts.push(format!("pool {pool}"));
    }
    if let Some(model) = field_str(runner, "model") {
        parts.push(format!("model {model}"));
    }
    if let Some(effort) = field_str(runner, "effort") {
        parts.push(format!("effort {effort}"));
    }
    if let Some(wait) = field_str(runner, "wait") {
        parts.push(format!("waiting for {wait}"));
    }
    if parts.is_empty() {
        "runner pending".into()
    } else {
        parts.join(" · ")
    }
}

fn parse_ack(kind: ControlKind, output: &Value, project: Option<&str>) -> Result<ControlSuccess, ControlFailure> {
    if !output.is_object() {
        return Err(failure("Invalid command response from the server plugin", false));
    }
    let message = match kind {
        ControlKind::Run => match field_str(output, "runId") {
            Some(run_id) => format!("Run started ({})", short(&run_id, 20)),
            None => "Run started".into(),
        },
        ControlKind::Cancel => "Run cancelled".into(),
        ControlKind::Requeue => "Task returned to QUEUED — approve the new revision before running".into(),
        ControlKind::Complete => "Task completed".into(),
        ControlKind::SetAuto => {
            let enabled = output
                .get("autoEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            return Ok(ControlSuccess::Ack {
                message: if enabled {
                    format!("Auto dispatch enabled for {}", project.unwrap_or("project"))
                } else {
                    format!("Auto dispatch disabled for {}", project.unwrap_or("project"))
                },
            });
        }
        ControlKind::PauseAuto => {
            let cleared = output
                .get("clearedGrants")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            format!("Paused · cleared {cleared} pending grants")
        }
        ControlKind::Recover => {
            let status = field_str(output, "status").unwrap_or_else(|| "unchanged".into());
            if status == "recovered" {
                "Recovered interrupted runs without relaunching".into()
            } else {
                "No interrupted runs found".into()
            }
        }
        ControlKind::PreviewRun => "Preview ready".into(),
    };
    Ok(ControlSuccess::Ack { message })
}

fn short(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn rpc_request_id(host: &dyn AgentDashboardHost, seq: u64, kind: &str) -> String {
    format!("rune-dash-{}-{kind}-{seq}", host.dashboard_cell_id())
}

fn next_seq(host: &mut dyn AgentDashboardHost) -> u64 {
    let state = host.dashboard_mut();
    state.control.seq = state.control.seq.wrapping_add(1);
    state.control.seq
}

pub(super) fn set_phase(host: &mut dyn AgentDashboardHost, tx: &mut Tx, phase: ControlPhase) {
    host.dashboard_mut().control.phase = phase;
    tx.instant();
}

fn finish_local<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx, outcome: ControlOutcome) {
    let effect = step(host.dashboard_mut(), Event::ControlDone(outcome));
    apply_effect(host, effect, tx);
    tx.instant();
}

fn spawn_control<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    kind: ControlKind,
    request_id: u64,
    method: &'static str,
    input: Value,
    project: Option<String>,
) {
    let server = host.dashboard_server();
    let directory = host.dashboard_directory();
    let waker = host.dashboard_waker();
    let results = Arc::clone(&host.dashboard_untracked().control.results);
    let (Some(server), Some(directory)) = (server, directory) else {
        finish_local(
            host,
            tx,
            ControlOutcome {
                request_id,
                kind,
                result: Err(failure(
                    "The Agent Dashboard server plugin is unavailable.",
                    true,
                )),
            },
        );
        return;
    };
    let spawned = opencode_kit::async_task::spawn_async("agent-dashboard-control", async move {
        let result = match server.agent_dashboard_command(method, &directory, input).await {
            Ok(output) => {
                if kind == ControlKind::PreviewRun {
                    parse_preview(&output).map(ControlSuccess::Preview)
                } else {
                    parse_ack(kind, &output, project.as_deref())
                }
            }
            Err(error) => Err(command_failure(error)),
        };
        if let Ok(mut queue) = results.lock() {
            queue.push(ControlOutcome {
                request_id,
                kind,
                result,
            });
        }
        if let Some(wake) = waker {
            wake();
        }
    });
    if spawned.is_err() {
        finish_local(
            host,
            tx,
            ControlOutcome {
                request_id,
                kind,
                result: Err(failure("Could not start the dashboard control task", false)),
            },
        );
    }
}

fn request_reload(state: &mut State) {
    if state.snapshot.is_some() && !state.fixture {
        state.load = LoadPhase::Loading;
        state.in_flight = false;
        state.error = None;
        state.request_id = state.request_id.wrapping_add(1);
    }
}

/// Apply an asynchronous/fixture control result. Called from `state::step`.
pub fn apply_outcome(state: &mut State, outcome: ControlOutcome) -> crate::state::Effect {
    if state.control.phase.request_id() != Some(outcome.request_id) {
        return crate::state::Effect::None;
    }
    match outcome.result {
        Ok(ControlSuccess::Preview(preview)) => {
            state.control.preview = Some(preview.clone());
            state.control.phase = ControlPhase::PreviewReady {
                request_id: outcome.request_id,
                preview,
            };
        }
        Ok(ControlSuccess::Ack { message, .. }) => {
            state.control.preview = None;
            state.control.preview_target = None;
            state.control.phase = ControlPhase::Notice { message };
            if state.fixture {
                let snapshot = state.snapshot.clone();
                if let Some(snapshot) = snapshot {
                    state.snapshot = Some(snapshot);
                }
                crate::editor::sync(state);
            } else {
                request_reload(state);
            }
        }
        Err(error) => {
            state.control.preview = None;
            state.control.preview_target = None;
            state.control.phase = ControlPhase::Error {
                message: error.message,
            };
        }
    }
    crate::state::Effect::Redraw
}

pub fn preview_run<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx, project: &str, id: &str, revision: &str) {
    if host.dashboard().control.phase.busy() {
        return;
    }
    let seq = next_seq(host);
    host.dashboard_mut().control.preview_target = Some((project.to_owned(), id.to_owned()));
    if host.dashboard_fixture() {
        host.dashboard_mut().control.phase = ControlPhase::Previewing { request_id: seq };
        let outcome = fixture_preview(host.dashboard(), project, id, revision, seq);
        finish_local(host, tx, outcome);
        return;
    }
    set_phase(host, tx, ControlPhase::Previewing { request_id: seq });
    spawn_control(
        host,
        tx,
        ControlKind::PreviewRun,
        seq,
        "preview",
        json!({
            "kind": "run",
            "project": project,
            "type": "task",
            "id": id,
            "expectedRevision": revision,
        }),
        None,
    );
}

pub fn confirm_run<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx, project: &str, id: &str) {
    let preview = {
        let state = host.dashboard();
        if state.control.phase.busy() {
            return;
        }
        if state
            .control
            .preview_target
            .as_ref()
            .is_none_or(|(p, task)| p != project || task != id)
        {
            return;
        }
        match &state.control.phase {
            ControlPhase::PreviewReady { preview, .. } => preview.clone(),
            _ => return,
        }
    };
    let seq = next_seq(host);
    if host.dashboard_fixture() {
        host.dashboard_mut().control.phase = ControlPhase::Starting { request_id: seq };
        let outcome = fixture_run(host.dashboard_mut(), project, id, &preview, seq);
        finish_local(host, tx, outcome);
        return;
    }
    set_phase(host, tx, ControlPhase::Starting { request_id: seq });
    let mut command = json!({
        "command": "run",
        "requestId": rpc_request_id(host, seq, "run"),
        "project": project,
        "type": "task",
        "id": id,
        "expectedRevision": preview.revision,
        "confirmed": true,
    });
    if let Some(digest) = &preview.digest {
        command["expectedDigest"] = json!(digest);
    }
    spawn_control(host, tx, ControlKind::Run, seq, "run", command, None);
}

pub(super) fn clear_preview(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    let state = host.dashboard_mut();
    state.control.preview = None;
    state.control.preview_target = None;
    state.control.phase = ControlPhase::Idle;
    tx.instant();
}

pub fn arm_cancel<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    revision: &str,
    run_id: &str,
) {
    if host.dashboard().control.phase.busy() || run_id.is_empty() {
        return;
    }
    set_phase(
        host,
        tx,
        ControlPhase::ConfirmCancel {
            revision: revision.to_owned(),
            run_id: run_id.to_owned(),
        },
    );
}

pub fn dismiss_confirm<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    if matches!(host.dashboard().control.phase, ControlPhase::ConfirmCancel { .. }) {
        set_phase(host, tx, ControlPhase::Idle);
    }
}

pub fn confirm_cancel<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx, project: &str, id: &str) {
    let (revision, run_id) = {
        let state = host.dashboard();
        if state.control.phase.busy() {
            return;
        }
        match &state.control.phase {
            ControlPhase::ConfirmCancel { revision, run_id } => (revision.clone(), run_id.clone()),
            _ => return,
        }
    };
    let seq = next_seq(host);
    if host.dashboard_fixture() {
        host.dashboard_mut().control.phase = ControlPhase::Cancelling { request_id: seq };
        let outcome = fixture_cancel(host.dashboard_mut(), project, id, &run_id, seq);
        finish_local(host, tx, outcome);
        return;
    }
    set_phase(host, tx, ControlPhase::Cancelling { request_id: seq });
    spawn_control(
        host,
        tx,
        ControlKind::Cancel,
        seq,
        "cancel",
        json!({
            "command": "cancel",
            "requestId": rpc_request_id(host, seq, "cancel"),
            "project": project,
            "type": "task",
            "id": id,
            "expectedRevision": revision,
            "runId": run_id,
        }),
        None,
    );
}

pub fn requeue_task<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    id: &str,
    revision: &str,
) {
    if host.dashboard().control.phase.busy() {
        return;
    }
    let seq = next_seq(host);
    if host.dashboard_fixture() {
        host.dashboard_mut().control.phase = ControlPhase::Requeueing { request_id: seq };
        let outcome = fixture_requeue(host.dashboard_mut(), project, id, revision, seq);
        finish_local(host, tx, outcome);
        return;
    }
    set_phase(host, tx, ControlPhase::Requeueing { request_id: seq });
    spawn_control(
        host,
        tx,
        ControlKind::Requeue,
        seq,
        "requeue",
        json!({
            "command": "requeue",
            "requestId": rpc_request_id(host, seq, "requeue"),
            "project": project,
            "type": "task",
            "id": id,
            "expectedRevision": revision,
        }),
        None,
    );
}

pub fn complete_task<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    id: &str,
    revision: &str,
) {
    if host.dashboard().control.phase.busy() {
        return;
    }
    let seq = next_seq(host);
    if host.dashboard_fixture() {
        host.dashboard_mut().control.phase = ControlPhase::Completing { request_id: seq };
        let outcome = fixture_complete(host.dashboard_mut(), project, id, revision, seq);
        finish_local(host, tx, outcome);
        return;
    }
    set_phase(host, tx, ControlPhase::Completing { request_id: seq });
    spawn_control(
        host,
        tx,
        ControlKind::Complete,
        seq,
        "complete",
        json!({
            "command": "complete",
            "requestId": rpc_request_id(host, seq, "complete"),
            "project": project,
            "type": "task",
            "id": id,
            "expectedRevision": revision,
            "confirmed": true,
        }),
        None,
    );
}

pub fn toggle_auto<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    snapshot_revision: &str,
    enabled_now: bool,
) {
    if host.dashboard().control.phase.busy() {
        return;
    }
    let enabled = !enabled_now;
    let seq = next_seq(host);
    if host.dashboard_fixture() {
        host.dashboard_mut().control.phase = ControlPhase::SettingAuto { request_id: seq, enabled };
        let outcome = fixture_set_auto(host.dashboard_mut(), project, enabled, seq);
        finish_local(host, tx, outcome);
        return;
    }
    set_phase(host, tx, ControlPhase::SettingAuto { request_id: seq, enabled });
    spawn_control(
        host,
        tx,
        ControlKind::SetAuto,
        seq,
        "setAuto",
        json!({
            "command": "setAuto",
            "requestId": rpc_request_id(host, seq, "setAuto"),
            "project": project,
            "enabled": enabled,
            "backlogGrants": enabled,
            "expectedSnapshotRevision": snapshot_revision,
        }),
        Some(project.to_owned()),
    );
}

pub fn pause_auto<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: Option<&str>,
    snapshot_revision: &str,
) {
    if host.dashboard().control.phase.busy() {
        return;
    }
    let seq = next_seq(host);
    if host.dashboard_fixture() {
        host.dashboard_mut().control.phase = ControlPhase::Pausing { request_id: seq };
        let outcome = fixture_pause_auto(host.dashboard_mut(), project, seq);
        finish_local(host, tx, outcome);
        return;
    }
    set_phase(host, tx, ControlPhase::Pausing { request_id: seq });
    let mut command = json!({
        "command": "pauseAuto",
        "requestId": rpc_request_id(host, seq, "pauseAuto"),
        "expectedSnapshotRevision": snapshot_revision,
    });
    if let Some(project) = project {
        command["project"] = json!(project);
    }
    spawn_control(host, tx, ControlKind::PauseAuto, seq, "pauseAuto", command, None);
}

pub fn recover<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx, snapshot_revision: &str) {
    if host.dashboard().control.phase.busy() {
        return;
    }
    let seq = next_seq(host);
    if host.dashboard_fixture() {
        host.dashboard_mut().control.phase = ControlPhase::Recovering { request_id: seq };
        let outcome = fixture_recover(host.dashboard_mut(), seq);
        finish_local(host, tx, outcome);
        return;
    }
    set_phase(host, tx, ControlPhase::Recovering { request_id: seq });
    spawn_control(
        host,
        tx,
        ControlKind::Recover,
        seq,
        "reconcile",
        json!({
            "command": "reconcile",
            "target": "all",
            "requestId": rpc_request_id(host, seq, "recover"),
            "expectedSnapshotRevision": snapshot_revision,
        }),
        None,
    );
}

pub fn toggle_log(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    let state = host.dashboard_mut();
    state.log.open = !state.log.open;
    if state.log.open && state.log.selected_run.is_none() {
        state.log.selected_run = state.snapshot.as_ref().and_then(|snapshot| {
            model::array(snapshot, "runRecords")
                .last()
                .map(|run| model::text(run, "runId").to_owned())
                .filter(|id| !id.is_empty())
        });
    }
    tx.instant();
}

pub fn open_run_log<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    run_id: &str,
) {
    let state = host.dashboard_mut();
    state.log.selected_run = Some(run_id.to_owned());
    state.detail = Some(DetailTarget::Run {
        project: project.to_owned(),
        run_id: run_id.to_owned(),
    });
    if state.lens == crate::model::Lens::Browse {
        state.column = 3;
        state.browse_column = 3;
        tx.scroll_into_view_in("dashboard-strip", "dashboard-column-3");
    }
    state.focus_requested = false;
    tx.instant();
}

