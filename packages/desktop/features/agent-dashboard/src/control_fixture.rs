//! Deterministic fixture-mode mutations for R4 run controls.

use serde_json::{Value, json};

use crate::model;
use crate::state::State;

use super::{ControlKind, ControlOutcome, ControlSuccess, PreviewCheckState, RunPreviewState, failure, field_str};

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

fn fixture_task<'a>(state: &'a State, project: &str, id: &str) -> Option<&'a Value> {
    state
        .snapshot
        .as_ref()
        .and_then(|snapshot| model::task_by_id(snapshot, project, id))
}

fn fixture_task_mut<'a>(
    state: &'a mut State,
    project: &str,
    id: &str,
) -> Option<&'a mut serde_json::Map<String, Value>> {
    let snapshot = state.snapshot.as_mut()?;
    let tasks = snapshot.get_mut("tasks")?.as_array_mut()?;
    for task in tasks {
        if task.get("project").and_then(Value::as_str) == Some(project)
            && task.get("id").and_then(Value::as_str) == Some(id)
        {
            return task.as_object_mut();
        }
    }
    None
}

fn bump_snapshot_revision(state: &mut State, seed: &str) {
    let next = {
        let state = &*state;
        let rev = state
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.get("revision"))
            .and_then(Value::as_str)
            .unwrap_or("fixture")
            .to_owned();
        format!("{rev}-{}", &fixture_digest(seed, &rev)[..8])
    };
    if let Some(snapshot) = state.snapshot.as_mut() {
        snapshot["revision"] = json!(next);
    }
}

fn check(key: &str, ok: bool, detail: impl Into<String>) -> PreviewCheckState {
    PreviewCheckState {
        key: key.to_owned(),
        ok,
        detail: detail.into(),
    }
}

pub(super) fn fixture_preview(state: &State, project: &str, id: &str, revision: &str, seq: u64) -> ControlOutcome {
    let Some(task) = fixture_task(state, project, id) else {
        return ControlOutcome {
            request_id: seq,
            kind: ControlKind::PreviewRun,
            result: Err(failure("The fixture task is no longer in the snapshot", false)),
        };
    };
    if model::text(task, "revision") != revision {
        return ControlOutcome {
            request_id: seq,
            kind: ControlKind::PreviewRun,
            result: Err(failure("The fixture task revision changed; reload before running", false)),
        };
    }
    let state_name = model::text(task, "state");
    let approved = !model::text(task, "approvalDigest").is_empty();
    let contributor = model::text(task, "accessMode") == "contributor";
    let branch = format!("opencode-{id}");
    let worktree = format!("fixture/repo/{project}/.worktrees/{branch}");
    let preview = RunPreviewState {
        revision: revision.to_owned(),
        digest: field_str(task, "approvalDigest"),
        branch: Some(branch.clone()),
        worktree: Some(worktree.clone()),
        runner: "harness opencode · pool qwen-local · model strata/qwen4-35b-a3b-ud-q4_k_xl · effort default".into(),
        checks: vec![
            check(
                "state",
                state_name == "QUEUED",
                if state_name == "QUEUED" {
                    "QUEUED".into()
                } else {
                    format!("Task is {state_name}, not QUEUED")
                },
            ),
            check(
                "contributor",
                !contributor,
                if contributor {
                    "Contributor launch is gated until Phase R5 qualification"
                } else {
                    "Owned local task"
                },
            ),
            check(
                "digest",
                approved,
                if approved {
                    "Approval digest matches current inputs"
                } else {
                    "Task is not approved"
                },
            ),
            check("runner", true, "harness opencode · model strata/qwen4"),
            check("capacity", true, "Slot available"),
        ],
    };
    ControlOutcome {
        request_id: seq,
        kind: ControlKind::PreviewRun,
        result: Ok(ControlSuccess::Preview(preview)),
    }
}

pub(super) fn fixture_run(
    state: &mut State,
    project: &str,
    id: &str,
    preview: &RunPreviewState,
    seq: u64,
) -> ControlOutcome {
    let fail = |message: &str| ControlOutcome {
        request_id: seq,
        kind: ControlKind::Run,
        result: Err(failure(message, false)),
    };
    let task_state = fixture_task(state, project, id)
        .map(|task| model::text(task, "state").to_owned())
        .unwrap_or_default();
    if task_state != "QUEUED" {
        return fail("Task is not QUEUED");
    }
    if fixture_task(state, project, id)
        .map(|task| model::text(task, "approvalDigest").is_empty())
        .unwrap_or(true)
    {
        return fail("Approve the task before running");
    }
    let run_id = format!("{id}-fixture-run-{seq}");
    let revision = fixture_digest("run-revision", &format!("{project}:{id}:{run_id}"));
    let branch = preview.branch.clone().unwrap_or_else(|| format!("opencode-{id}"));
    let worktree = preview
        .worktree
        .clone()
        .unwrap_or_else(|| format!("fixture/repo/{project}/.worktrees/{branch}"));
    let harness = "opencode";
    let model = "strata/qwen4-35b-a3b-ud-q4_k_xl";
    if let Some(task) = fixture_task_mut(state, project, id) {
        task.insert("state".into(), json!("RUNNING"));
        task.insert("runId".into(), json!(run_id));
        task.insert("harness".into(), json!(harness));
        task.insert("pool".into(), json!("qwen-local"));
        task.insert("model".into(), json!(model));
        task.insert("effortApplied".into(), json!("default"));
        task.insert("branch".into(), json!(branch));
        task.insert("worktree".into(), json!(worktree));
        task.insert("lastEvent".into(), json!("Running opencode"));
        task.insert("revision".into(), json!(revision));
    }
    let events = json!([
        {
            "kind": "init", "harness": harness, "stream": "system",
            "summary": "session started", "redacted": true
        },
        {
            "kind": "progress", "harness": harness, "stream": "stdout",
            "summary": "Synthetic reply", "detail": "Synthetic reply", "redacted": true
        }
    ]);
    let record = json!({
        "runId": run_id, "project": project, "taskId": id, "harness": harness,
        "model": model, "effort": "default", "kind": "native", "pool": "qwen-local",
        "status": "running", "host": "fixture", "branch": branch, "worktree": worktree,
        "base": "fixture-base", "startedAt": "2026-12-24T00:00:00Z",
        "lastEvent": "Synthetic reply", "redacted": true, "events": events
    });
    if let Some(records) = state
        .snapshot
        .as_mut()
        .and_then(|snapshot| snapshot.get_mut("runRecords"))
        .and_then(Value::as_array_mut)
    {
        records.push(record);
    }
    bump_snapshot_revision(state, "fixture-run");
    ControlOutcome {
        request_id: seq,
        kind: ControlKind::Run,
        result: Ok(ControlSuccess::Ack {
            message: format!("Run started ({run_id})"),
        }),
    }
}

pub(super) fn fixture_cancel(state: &mut State, project: &str, id: &str, run_id: &str, seq: u64) -> ControlOutcome {
    let active_run = fixture_task(state, project, id)
        .map(|task| model::text(task, "runId") == run_id && model::text(task, "state") == "RUNNING")
        .unwrap_or(false);
    if !active_run {
        return ControlOutcome {
            request_id: seq,
            kind: ControlKind::Cancel,
            result: Err(failure("The fixture run is no longer active", false)),
        };
    }
    let revision = fixture_digest("cancel-revision", &format!("{project}:{id}:{run_id}"));
    if let Some(task) = fixture_task_mut(state, project, id) {
        task.insert("state".into(), json!("CANCELLED"));
        task.insert("lastEvent".into(), json!("Cancelled"));
        task.insert("revision".into(), json!(revision));
    }
    if let Some(records) = state
        .snapshot
        .as_mut()
        .and_then(|snapshot| snapshot.get_mut("runRecords"))
        .and_then(Value::as_array_mut)
    {
        for record in records {
            if record.get("runId").and_then(Value::as_str) == Some(run_id) {
                record["status"] = json!("cancelled");
                record["outcome"] = json!("cancelled");
                record["lastEvent"] = json!("Cancelled");
                record["finishedAt"] = json!("2026-12-24T00:00:00Z");
                if let Some(events) = record.get_mut("events").and_then(Value::as_array_mut) {
                    events.push(json!({
                        "kind": "cancelled", "harness": "opencode", "stream": "system",
                        "summary": "Cancelled", "redacted": true
                    }));
                }
            }
        }
    }
    bump_snapshot_revision(state, "fixture-cancel");
    ControlOutcome {
        request_id: seq,
        kind: ControlKind::Cancel,
        result: Ok(ControlSuccess::Ack {
            message: "Run cancelled".into(),
        }),
    }
}

pub(super) fn fixture_requeue(state: &mut State, project: &str, id: &str, revision: &str, seq: u64) -> ControlOutcome {
    let allowed = fixture_task(state, project, id)
        .map(|task| {
            model::text(task, "revision") == revision
                && matches!(
                    model::text(task, "state"),
                    "FAILED" | "BLOCKED" | "REVIEW" | "QUEUED" | "PAUSED" | "SUBMITTED"
                )
        })
        .unwrap_or(false);
    if !allowed {
        return ControlOutcome {
            request_id: seq,
            kind: ControlKind::Requeue,
            result: Err(failure("The fixture task cannot be requeued from its current state", false)),
        };
    }
    let next = fixture_digest("requeue-revision", &format!("{project}:{id}:{revision}"));
    if let Some(task) = fixture_task_mut(state, project, id) {
        task.insert("state".into(), json!("QUEUED"));
        task.insert("queuePaused".into(), json!(false));
        task.insert("revision".into(), json!(next));
        task.remove("approvalDigest");
        task.remove("taskApprovedAt");
        task.remove("approvalBase");
        task.remove("approvalHead");
    }
    bump_snapshot_revision(state, "fixture-requeue");
    ControlOutcome {
        request_id: seq,
        kind: ControlKind::Requeue,
        result: Ok(ControlSuccess::Ack {
            message: "Task returned to QUEUED — approve the new revision before running".into(),
        }),
    }
}

pub(super) fn fixture_complete(state: &mut State, project: &str, id: &str, revision: &str, seq: u64) -> ControlOutcome {
    let allowed = fixture_task(state, project, id)
        .map(|task| model::text(task, "state") == "REVIEW" && model::text(task, "revision") == revision)
        .unwrap_or(false);
    if !allowed {
        return ControlOutcome {
            request_id: seq,
            kind: ControlKind::Complete,
            result: Err(failure("The fixture task is not in REVIEW", false)),
        };
    }
    let next = fixture_digest("complete-revision", &format!("{project}:{id}:{revision}"));
    if let Some(task) = fixture_task_mut(state, project, id) {
        task.insert("state".into(), json!("DONE"));
        task.insert("revision".into(), json!(next));
        task.insert("completedAt".into(), json!("[2026-12-24 Thu 00:00]"));
    }
    bump_snapshot_revision(state, "fixture-complete");
    ControlOutcome {
        request_id: seq,
        kind: ControlKind::Complete,
        result: Ok(ControlSuccess::Ack {
            message: "Task completed".into(),
        }),
    }
}

fn ensure_fixture_auto(state: &mut State) {
    if let Some(snapshot) = state.snapshot.as_mut()
        && !snapshot.get("auto").is_some_and(Value::is_object)
    {
        snapshot["auto"] = json!({"projects": [], "grants": []});
    }
}

pub(super) fn fixture_set_auto(state: &mut State, project: &str, enabled: bool, seq: u64) -> ControlOutcome {
    ensure_fixture_auto(state);
    let grants: Vec<String> = if enabled {
        state
            .snapshot
            .as_ref()
            .map(|snapshot| {
                model::array(snapshot, "tasks")
                    .iter()
                    .filter(|task| {
                        model::text(task, "project") == project
                            && model::text(task, "state") == "QUEUED"
                            && !model::text(task, "approvalDigest").is_empty()
                    })
                    .map(|task| format!("{project}/{}", model::text(task, "id")))
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    if let Some(auto) = state
        .snapshot
        .as_mut()
        .and_then(|snapshot| snapshot.get_mut("auto"))
        .and_then(Value::as_object_mut)
    {
        let mut projects: Vec<String> = auto
            .get("projects")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|item| *item != project)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        if enabled {
            projects.push(project.to_owned());
            projects.sort();
        }
        let mut existing: Vec<String> = auto
            .get("grants")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|item| !item.starts_with(&format!("{project}/")))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        if enabled {
            existing.extend(grants);
            existing.sort();
        }
        auto.insert("projects".into(), json!(projects));
        auto.insert("grants".into(), json!(existing));
    }
    bump_snapshot_revision(state, "fixture-auto");
    ControlOutcome {
        request_id: seq,
        kind: ControlKind::SetAuto,
        result: Ok(ControlSuccess::Ack {
            message: if enabled {
                format!("Auto dispatch enabled for {project}")
            } else {
                format!("Auto dispatch disabled for {project}")
            },
        }),
    }
}

pub(super) fn fixture_pause_auto(state: &mut State, project: Option<&str>, seq: u64) -> ControlOutcome {
    ensure_fixture_auto(state);
    let mut cleared_projects = 0u64;
    let mut cleared_grants = 0u64;
    if let Some(auto) = state
        .snapshot
        .as_mut()
        .and_then(|snapshot| snapshot.get_mut("auto"))
        .and_then(Value::as_object_mut)
    {
        let projects: Vec<String> = auto
            .get("projects")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|item| match project {
                        Some(chosen) => {
                            if *item == chosen {
                                cleared_projects += 1;
                                false
                            } else {
                                true
                            }
                        }
                        None => {
                            cleared_projects += 1;
                            false
                        }
                    })
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let grants: Vec<String> = auto
            .get("grants")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|item| {
                        let drop = match project {
                            Some(chosen) => item.starts_with(&format!("{chosen}/")),
                            None => true,
                        };
                        if drop {
                            cleared_grants += 1;
                        }
                        !drop
                    })
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        auto.insert("projects".into(), json!(projects));
        auto.insert("grants".into(), json!(grants));
    }
    bump_snapshot_revision(state, "fixture-pause");
    let _ = cleared_projects;
    ControlOutcome {
        request_id: seq,
        kind: ControlKind::PauseAuto,
        result: Ok(ControlSuccess::Ack {
            message: format!("Paused · cleared {cleared_grants} pending grants"),
        }),
    }
}

pub(super) fn fixture_recover(state: &mut State, seq: u64) -> ControlOutcome {
    let mut recovered = 0u64;
    let mut recovered_runs: Vec<String> = Vec::new();
    if let Some(snapshot) = state.snapshot.as_mut() {
        if let Some(tasks) = snapshot.get_mut("tasks").and_then(Value::as_array_mut) {
            for task in tasks {
                if task.get("state").and_then(Value::as_str) == Some("RUNNING") {
                    let id = task.get("id").and_then(Value::as_str).unwrap_or("task").to_owned();
                    let run_id = task.get("runId").and_then(Value::as_str).unwrap_or("").to_owned();
                    if !run_id.is_empty() {
                        recovered_runs.push(run_id);
                    }
                    let revision = fixture_digest("recover-revision", &format!("{id}:{seq}"));
                    task["state"] = json!("FAILED");
                    task["lastEvent"] = json!("Runner stopped before reporting. Inspect worktree.");
                    task["revision"] = json!(revision);
                    recovered += 1;
                }
            }
        }
        if let Some(records) = snapshot.get_mut("runRecords").and_then(Value::as_array_mut) {
            for record in records {
                if record.get("status").and_then(Value::as_str) == Some("running")
                    && recovered_runs
                        .iter()
                        .any(|run_id| record.get("runId").and_then(Value::as_str) == Some(run_id.as_str()))
                {
                    record["status"] = json!("completed");
                    record["outcome"] = json!("failed");
                    record["lastEvent"] = json!("Runner stopped before reporting. Inspect worktree.");
                    record["finishedAt"] = json!("2026-12-24T00:00:00Z");
                }
            }
        }
    }
    if recovered > 0 {
        bump_snapshot_revision(state, "fixture-recover");
    }
    ControlOutcome {
        request_id: seq,
        kind: ControlKind::Recover,
        result: Ok(ControlSuccess::Ack {
            message: if recovered > 0 {
                "Recovered interrupted runs without relaunching".into()
            } else {
                "No interrupted runs found".into()
            },
        }),
    }
}

