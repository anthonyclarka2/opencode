//! Guarded editor actions: save through the server plugin, preview, confirm approve,
//! and deterministic fixture behavior for scenes and stories.

use std::sync::Arc;

use rune::{Key, KeyEvent, Tx};
use serde_json::{Value, json};

use opencode_kit::client::DashboardCommandError;

use crate::editor::{
    self, ActionFailure, ActionKind, ActionOutcome, ActionPhase, ActionSuccess, ApprovalPreviewState,
    EditorTarget,
};
use crate::host::AgentDashboardHost;
use crate::state::{Event, State, apply_effect, step};

fn rpc_request_id(host: &dyn AgentDashboardHost, seq: u64, kind: &str) -> String {
    format!("rune-dash-{}-{kind}-{seq}", host.dashboard_cell_id())
}

fn command_failure(error: DashboardCommandError) -> ActionFailure {
    match error {
        DashboardCommandError::Unavailable => ActionFailure::Unavailable,
        DashboardCommandError::Rejected(message) => ActionFailure::Rejected(message),
        DashboardCommandError::Other(message) => ActionFailure::Other(message),
    }
}

fn field_str(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|text| !text.is_empty())
}

fn parse_save_result(output: Value) -> Result<ActionSuccess, ActionFailure> {
    if !output.is_object() {
        return Err(ActionFailure::Other(
            "Invalid save response from the server plugin".into(),
        ));
    }
    Ok(ActionSuccess::Saved {
        revision: field_str(&output, "revision"),
    })
}

fn parse_approve_result(output: Value) -> Result<ActionSuccess, ActionFailure> {
    if !output.is_object() {
        return Err(ActionFailure::Other(
            "Invalid approve response from the server plugin".into(),
        ));
    }
    Ok(ActionSuccess::Approved {
        revision: field_str(&output, "revision"),
    })
}

fn parse_preview_result(output: Value) -> Result<ActionSuccess, ActionFailure> {
    let preview = if output.get("kind").and_then(Value::as_str) == Some("approval") {
        output.get("preview")
    } else {
        None
    };
    let Some(preview) = preview else {
        return Err(ActionFailure::Other(
            "Approval preview response was missing its preview".into(),
        ));
    };
    let Some(digest) = field_str(preview, "digest") else {
        return Err(ActionFailure::Other(
            "Approval preview did not include a digest".into(),
        ));
    };
    Ok(ActionSuccess::Preview(ApprovalPreviewState {
        digest,
        base: preview
            .get("base")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        base_ref: field_str(preview, "baseRef"),
        branch: field_str(preview, "branch"),
        worktree: field_str(preview, "worktree"),
        expected_head: field_str(preview, "expectedHead"),
    }))
}

fn can_edit(state: &State) -> bool {
    state.snapshot.as_ref().is_some_and(editor::editable)
}

fn selected_target(state: &State, target: &EditorTarget) -> bool {
    editor::selected_task_key(state)
        .is_some_and(|(project, id)| project == target.project && id == target.id)
}

fn finish_local<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx, outcome: ActionOutcome) {
    let effect = step(host.dashboard_mut(), Event::ActionDone(outcome));
    apply_effect(host, effect, tx);
    tx.instant();
}

fn spawn_command<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    kind: ActionKind,
    request_id: u64,
    method: &'static str,
    input: Value,
    parse: fn(Value) -> Result<ActionSuccess, ActionFailure>,
) {
    let server = host.dashboard_server();
    let directory = host.dashboard_directory();
    let waker = host.dashboard_waker();
    let results = Arc::clone(&host.dashboard_untracked().editor_results);
    let (Some(server), Some(directory)) = (server, directory) else {
        finish_local(
            host,
            tx,
            ActionOutcome {
                request_id,
                kind,
                result: Err(ActionFailure::Unavailable),
            },
        );
        return;
    };
    let spawned = opencode_kit::async_task::spawn_async("agent-dashboard-action", async move {
        let result = match server.agent_dashboard_command(method, &directory, input).await {
            Ok(output) => parse(output),
            Err(error) => Err(command_failure(error)),
        };
        if let Ok(mut queue) = results.lock() {
            queue.push(ActionOutcome {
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
            ActionOutcome {
                request_id,
                kind,
                result: Err(ActionFailure::Other(
                    "Could not start the dashboard action task".into(),
                )),
            },
        );
    }
}

fn fnv(seed: u64, bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64 ^ seed;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn fixture_digest(seed: &str, text: &str) -> String {
    let bytes = format!("{seed}\n{text}").into_bytes();
    let mut out = String::with_capacity(64);
    for index in 0..4u64 {
        out.push_str(&format!("{:016x}", fnv(index + 1, &bytes)));
    }
    out
}

fn fixture_task_mut<'a>(
    state: &'a mut State,
    project: &str,
    id: &str,
) -> Option<&'a mut serde_json::Map<String, Value>> {
    let snapshot = state.snapshot.as_mut()?;
    let tasks = snapshot.get_mut("tasks")?.as_array_mut()?;
    for task in tasks {
        let matches = task.get("project").and_then(Value::as_str) == Some(project)
            && task.get("id").and_then(Value::as_str) == Some(id);
        if matches {
            return task.as_object_mut();
        }
    }
    None
}

fn fixture_save(host: &mut dyn AgentDashboardHost, tx: &mut Tx, request_id: u64, target: &EditorTarget, text: &str) {
    let revision = fixture_digest(
        "save-revision",
        &format!("{}:{}:{text}", target.project, target.id),
    );
    let mutated = fixture_task_mut(host.dashboard_mut(), &target.project, &target.id)
        .map(|task| {
            task.insert("instruction".into(), json!(text));
            task.insert("revision".into(), json!(revision));
            if task.get("state").and_then(Value::as_str) == Some("QUEUED") {
                task.insert("state".into(), json!("DRAFT"));
                task.remove("approvalDigest");
                task.remove("taskApprovedAt");
            }
        })
        .is_some();
    let outcome = ActionOutcome {
        request_id,
        kind: ActionKind::Save,
        result: if mutated {
            Ok(ActionSuccess::Saved {
                revision: Some(revision),
            })
        } else {
            Err(ActionFailure::Rejected(
                "The fixture task is no longer in the snapshot".into(),
            ))
        },
    };
    let effect = step(host.dashboard_mut(), Event::ActionDone(outcome));
    apply_effect(host, effect, tx);
    tx.instant();
}

fn fixture_preview(
    host: &mut dyn AgentDashboardHost,
    tx: &mut Tx,
    request_id: u64,
    target: &EditorTarget,
    text: &str,
) {
    let digest = fixture_digest(
        "approval-digest",
        &format!(
            "{}:{}:{}:{text}",
            target.project, target.id, target.revision
        ),
    );
    let outcome = ActionOutcome {
        request_id,
        kind: ActionKind::Preview,
        result: Ok(ActionSuccess::Preview(ApprovalPreviewState {
            digest,
            base: String::new(),
            base_ref: Some("refs/remotes/origin/main".into()),
            branch: Some(format!("agy-{}", target.id)),
            worktree: None,
            expected_head: Some(String::new()),
        })),
    };
    let effect = step(host.dashboard_mut(), Event::ActionDone(outcome));
    apply_effect(host, effect, tx);
    tx.instant();
}

fn fixture_approve(
    host: &mut dyn AgentDashboardHost,
    tx: &mut Tx,
    request_id: u64,
    target: &EditorTarget,
    digest: &str,
    text: &str,
) {
    let revision = fixture_digest(
        "approve-revision",
        &format!("{}:{}:{digest}:{text}", target.project, target.id),
    );
    let mutated = fixture_task_mut(host.dashboard_mut(), &target.project, &target.id)
        .map(|task| {
            task.insert("state".into(), json!("QUEUED"));
            task.insert("approvalDigest".into(), json!(digest));
            task.insert("taskApprovedAt".into(), json!("[2026-12-24 Thu]"));
            task.insert("revision".into(), json!(revision));
        })
        .is_some();
    let outcome = ActionOutcome {
        request_id,
        kind: ActionKind::Approve,
        result: if mutated {
            Ok(ActionSuccess::Approved {
                revision: Some(revision),
            })
        } else {
            Err(ActionFailure::Rejected(
                "The fixture task is no longer in the snapshot".into(),
            ))
        },
    };
    let effect = step(host.dashboard_mut(), Event::ActionDone(outcome));
    apply_effect(host, effect, tx);
    tx.instant();
}

fn next_sequence(host: &mut dyn AgentDashboardHost) -> u64 {
    let state = host.dashboard_mut();
    state.action_seq = state.action_seq.wrapping_add(1);
    state.action_seq
}

pub fn editor_changed<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    let effect = step(host.dashboard_mut(), Event::EditorChanged);
    apply_effect(host, effect, tx);
}

pub fn editor_key<H: AgentDashboardHost + 'static>(host: &mut H, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        let clear = host.dashboard().approval_preview.is_some()
            || matches!(
                host.dashboard().action,
                ActionPhase::PreviewReady { .. } | ActionPhase::Error { .. } | ActionPhase::Notice { .. }
            );
        if clear {
            cancel_preview(host, tx);
            return true;
        }
        return false;
    }
    if let Key::Text(text) = &ev.key
        && text.eq_ignore_ascii_case("s")
        && (ev.mods.cmd || ev.mods.ctrl)
        && !ev.mods.alt
    {
        save(host, tx);
        return true;
    }
    false
}

pub fn save<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    let (target, text) = {
        let state = host.dashboard();
        if !can_edit(state) || state.action.busy() || !state.dirty_editor {
            return;
        }
        let Some(target) = state.editor_target.clone() else {
            return;
        };
        if !selected_target(state, &target) {
            return;
        }
        (target, state.editor.text.clone())
    };
    let seq = next_sequence(host);
    let effect = step(
        host.dashboard_mut(),
        Event::SaveStarted { request_id: seq },
    );
    apply_effect(host, effect, tx);
    if host.dashboard_fixture() {
        fixture_save(host, tx, seq, &target, &text);
        return;
    }
    let request_id = rpc_request_id(host, seq, "save");
    let command = json!({
        "command": "save",
        "requestId": request_id,
        "project": target.project,
        "type": "task",
        "id": target.id,
        "expectedRevision": target.revision,
        "title": target.title,
        "instruction": text,
    });
    spawn_command(host, tx, ActionKind::Save, seq, "save", command, parse_save_result);
}

pub fn preview<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    let target = {
        let state = host.dashboard();
        if !can_edit(state)
            || state.action.busy()
            || state.dirty_editor
            || state.approval_preview.is_some()
        {
            return;
        }
        let Some(target) = state.editor_target.clone() else {
            return;
        };
        if !selected_target(state, &target) {
            return;
        }
        let parent_approved = state
            .snapshot
            .as_ref()
            .and_then(|snapshot| crate::model::task_by_id(snapshot, &target.project, &target.id))
            .is_some_and(|task| crate::model::flag(task, "parentApproved"));
        if !parent_approved {
            return;
        }
        target
    };
    let text = host.dashboard().editor.text.clone();
    let seq = next_sequence(host);
    let effect = step(
        host.dashboard_mut(),
        Event::PreviewStarted { request_id: seq },
    );
    apply_effect(host, effect, tx);
    if host.dashboard_fixture() {
        fixture_preview(host, tx, seq, &target, &text);
        return;
    }
    let query = json!({
        "kind": "approval",
        "project": target.project,
        "type": "task",
        "id": target.id,
        "expectedRevision": target.revision,
    });
    spawn_command(host, tx, ActionKind::Preview, seq, "preview", query, parse_preview_result);
}

pub fn confirm_approve<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    let (target, digest, text) = {
        let state = host.dashboard();
        if !can_edit(state) || state.action.busy() || state.dirty_editor {
            return;
        }
        let Some(target) = state.editor_target.clone() else {
            return;
        };
        if !selected_target(state, &target) {
            return;
        }
        let Some(digest) = state.approval_preview.as_ref().map(|preview| preview.digest.clone()) else {
            return;
        };
        (target, digest, state.editor.text.clone())
    };
    let seq = next_sequence(host);
    let effect = step(
        host.dashboard_mut(),
        Event::ApproveStarted {
            request_id: seq,
            digest: digest.clone(),
        },
    );
    apply_effect(host, effect, tx);
    if host.dashboard_fixture() {
        fixture_approve(host, tx, seq, &target, &digest, &text);
        crate::laser::trigger(
            host,
            tx,
            "dashboard-confirm-approve",
            format!("dashboard-task-{}-{}", target.project, target.id),
        );
        return;
    }
    let request_id = rpc_request_id(host, seq, "approve");
    let command = json!({
        "command": "approve",
        "requestId": request_id,
        "project": target.project,
        "type": "task",
        "id": target.id,
        "expectedRevision": target.revision,
        "expectedDigest": digest,
        "confirmed": true,
    });
    spawn_command(host, tx, ActionKind::Approve, seq, "approve", command, parse_approve_result);
}

pub fn cancel_preview<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    let effect = step(host.dashboard_mut(), Event::ClearPreview);
    apply_effect(host, effect, tx);
    tx.instant();
}

pub fn discard<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    let effect = step(host.dashboard_mut(), Event::DiscardEdits);
    apply_effect(host, effect, tx);
    tx.instant();
}

pub fn return_to_draft<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    let target = host.dashboard().editor_target.clone();
    let Some(target) = target else {
        return;
    };
    let effect = step(
        host.dashboard_mut(),
        Event::FocusTask {
            project: target.project,
            id: target.id,
        },
    );
    apply_effect(host, effect, tx);
    tx.focus("dashboard-editor-input", true);
    tx.instant();
}
