//! Phase R5 guarded action panels: submission, planning, forge, archive, phase, and task creation.

use std::sync::{Arc, Mutex};

use opencode_kit::client::DashboardCommandError;
use rune::Tx;
use serde_json::{Value, json};

use crate::host::AgentDashboardHost;
use crate::model;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum R5Kind {
    PreviewSubmission,
    ConfirmSubmission,
    ReconcileSubmission,
    Rework,
    RestoreSubmission,
    AbandonSubmission,
    Archive,
    ApprovePhase,
    RequestPhaseChanges,
    NewTask,
    PreviewPlanning,
    ReviewPlanning,
    ReconcilePlanning,
    QualifyPlanning,
    DraftPlanning,
    CriticPlanning,
    CreateIssue,
    MergePr,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum R5Phase {
    #[default]
    Idle,
    Working {
        request_id: u64,
        kind: R5Kind,
    },
    SubmissionPreview {
        request_id: u64,
        key: String,
        preview: Value,
    },
    PlanningPreview {
        request_id: u64,
        key: String,
        preview: Value,
    },
    Notice {
        message: String,
    },
    Error {
        message: String,
    },
}

impl R5Phase {
    pub fn busy(&self) -> bool {
        matches!(self, Self::Working { .. })
    }

    pub fn request_id(&self) -> Option<u64> {
        match self {
            Self::Working { request_id, .. }
            | Self::SubmissionPreview { request_id, .. }
            | Self::PlanningPreview { request_id, .. } => Some(*request_id),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct R5Outcome {
    pub request_id: u64,
    pub key: String,
    pub result: Result<(Option<Value>, String), String>,
}

#[derive(Debug, Default)]
pub struct R5State {
    pub phase: R5Phase,
    pub seq: u64,
    pub results: Arc<Mutex<Vec<R5Outcome>>>,
}

pub(crate) fn planning_revision(packet: &Value) -> String {
    let state = match model::text(packet, "reviewState") {
        "" => "pending",
        other => other,
    };
    format!(
        "{state}|{}|{}",
        model::text(packet, "attemptId"),
        model::text(packet, "draftHash")
    )
}

fn bump_revision(state: &mut crate::State, seed: &str, seq: u64) {
    let next = {
        let Some(snapshot) = state.snapshot.as_ref() else {
            return;
        };
        let rev = model::text(snapshot, "revision");
        format!("{rev}-{seed}-{seq}")
    };
    if let Some(snapshot) = state.snapshot.as_mut() {
        snapshot["revision"] = json!(next);
    }
}

fn task_mut<'a>(
    state: &'a mut crate::State,
    project: &str,
    id: &str,
) -> Option<&'a mut serde_json::Map<String, Value>> {
    let snapshot = state.snapshot.as_mut()?;
    for task in snapshot.get_mut("tasks")?.as_array_mut()? {
        if task.get("project").and_then(Value::as_str) == Some(project)
            && task.get("id").and_then(Value::as_str) == Some(id)
        {
            return task.as_object_mut();
        }
    }
    None
}

fn phase_mut<'a>(
    state: &'a mut crate::State,
    project: &str,
    phase: &str,
) -> Option<&'a mut serde_json::Map<String, Value>> {
    let snapshot = state.snapshot.as_mut()?;
    for item in snapshot.get_mut("phases")?.as_array_mut()? {
        if item.get("project").and_then(Value::as_str) == Some(project)
            && item.get("phaseId").and_then(Value::as_str) == Some(phase)
        {
            return item.as_object_mut();
        }
    }
    None
}

fn packet_mut<'a>(
    state: &'a mut crate::State,
    project: &str,
    id: &str,
) -> Option<&'a mut serde_json::Map<String, Value>> {
    let snapshot = state.snapshot.as_mut()?;
    for item in snapshot.get_mut("planningPackets")?.as_array_mut()? {
        if item.get("project").and_then(Value::as_str) == Some(project)
            && item.get("packetId").and_then(Value::as_str) == Some(id)
        {
            return item.as_object_mut();
        }
    }
    None
}

fn command_failure(error: DashboardCommandError) -> String {
    match error {
        DashboardCommandError::Unavailable => {
            "The Agent Dashboard server plugin is unavailable or read-only.".into()
        }
        DashboardCommandError::Rejected(message) | DashboardCommandError::Other(message) => message,
    }
}

fn next_seq(host: &mut dyn AgentDashboardHost) -> u64 {
    let state = host.dashboard_mut();
    state.r5.seq = state.r5.seq.wrapping_add(1);
    state.r5.seq
}

fn fixture_result(state: &mut crate::State, kind: R5Kind, input: &Value, seq: u64) -> Result<(Option<Value>, String), String> {
    let project = model::text(input, "project").to_owned();
    let id = model::text(input, "id").to_owned();
    match kind {
        R5Kind::PreviewSubmission => {
            let task = task_mut(state, &project, &id).ok_or_else(|| "Task is no longer in the snapshot".to_owned())?;
            let head = task.get("verifiedHead").and_then(Value::as_str).unwrap_or("").to_owned();
            let preview = json!({
                "ok": true,
                "blockers": [],
                "previewKey": format!("fixture-preview-{project}-{id}-{seq}"),
                "project": project,
                "id": id,
                "head": head,
                "baseBranch": "main",
                "branch": task.get("branch").and_then(Value::as_str).unwrap_or(""),
                "title": task.get("title").and_then(Value::as_str).unwrap_or("Contribution"),
                "body": "Fixture contributor submission.",
                "taskRevision": task.get("revision").and_then(Value::as_str).unwrap_or(""),
            });
            Ok((Some(preview), "Submission preview ready".into()))
        }
        R5Kind::PreviewPlanning => {
            let packet = packet_mut(state, &project, &id).ok_or_else(|| "Planning packet is missing".to_owned())?;
            let revision = planning_revision(&Value::Object(packet.clone()));
            let preview = json!({
                "project": project,
                "packetId": id,
                "revision": revision,
                "draftHash": packet.get("draftHash").cloned().unwrap_or(Value::Null),
                "attemptId": packet.get("attemptId").cloned().unwrap_or(Value::Null),
                "findings": [],
            });
            Ok((Some(preview), "Planning review preview ready".into()))
        }
        R5Kind::ConfirmSubmission => {
            let snapshot = state.snapshot.as_ref().ok_or_else(|| "No snapshot".to_owned())?;
            let revision = model::text(model::task_by_id(snapshot, &project, &id).unwrap_or(&Value::Null), "revision").to_owned();
            let next = format!("{revision}-submitted-{seq}");
            let task = task_mut(state, &project, &id).ok_or_else(|| "Task is missing".to_owned())?;
            task.insert("state".into(), json!("SUBMITTED"));
            task.insert("revision".into(), json!(next));
            task.insert("submissionPrId".into(), json!("42"));
            task.insert("submissionPrUrl".into(), json!("https://github.com/org/upstream/pull/42"));
            bump_revision(state, "submission", seq);
            Ok((None, "Contribution submitted (PR #42)".into()))
        }
        R5Kind::ReconcileSubmission | R5Kind::ReconcilePlanning => {
            Ok((None, "Reconciled without relaunching".into()))
        }
        R5Kind::Rework => {
            let task = task_mut(state, &project, &id).ok_or_else(|| "Task is missing".to_owned())?;
            task.insert("state".into(), json!("DRAFT"));
            task.insert("rework".into(), json!(true));
            task.remove("approvalDigest");
            bump_revision(state, "rework", seq);
            Ok((None, "Rework requested".into()))
        }
        R5Kind::RestoreSubmission => {
            let task = task_mut(state, &project, &id).ok_or_else(|| "Task is missing".to_owned())?;
            task.insert("state".into(), json!("SUBMITTED"));
            task.remove("rework");
            bump_revision(state, "restore", seq);
            Ok((None, "Submission restored".into()))
        }
        R5Kind::AbandonSubmission => {
            let task = task_mut(state, &project, &id).ok_or_else(|| "Task is missing".to_owned())?;
            task.insert("submissionState".into(), json!("abandoned"));
            bump_revision(state, "abandon", seq);
            Ok((None, "Submission attempt abandoned".into()))
        }
        R5Kind::Archive => {
            let next = {
                let snapshot = state.snapshot.as_ref().ok_or_else(|| "No snapshot".to_owned())?;
                let task = model::task_by_id(snapshot, &project, &id).ok_or_else(|| "Task is missing".to_owned())?;
                format!("{}-archived-{seq}", model::text(task, "revision"))
            };
            let _ = task_mut(state, &project, &id).map(|task| task.insert("revision".into(), json!(next)));
            bump_revision(state, "archive", seq);
            Ok((None, "Task archived".into()))
        }
        R5Kind::ApprovePhase => {
            let phase_id = model::text(input, "id").to_owned();
            let stamp = "[2026-12-27 Sun]";
            let phase =
                phase_mut(state, &project, &phase_id).ok_or_else(|| "Phase is missing".to_owned())?;
            phase.insert("phaseStatus".into(), json!("APPROVED"));
            phase.insert("parentApproved".into(), json!(true));
            phase.insert("approvedStamp".into(), json!(stamp));
            if let Some(tasks) = state
                .snapshot
                .as_mut()
                .and_then(|snap| snap.get_mut("tasks"))
                .and_then(Value::as_array_mut)
            {
                for task in tasks {
                    if task.get("project").and_then(Value::as_str) == Some(project.as_str())
                        && task.get("phaseId").and_then(Value::as_str) == Some(phase_id.as_str())
                        && let Some(obj) = task.as_object_mut()
                    {
                        obj.insert("parentApproved".into(), json!(true));
                        obj.insert("parentApprovedStamp".into(), json!(stamp));
                    }
                }
            }
            bump_revision(state, "approve-phase", seq);
            Ok((None, "Phase approved".into()))
        }
        R5Kind::RequestPhaseChanges => {
            let phase_id = model::text(input, "id");
            let phase = phase_mut(state, &project, phase_id).ok_or_else(|| "Phase is missing".to_owned())?;
            phase.insert("phaseStatus".into(), json!("CHANGES_REQUESTED"));
            phase.insert("phaseReviewState".into(), json!("changes-requested"));
            phase.insert("phaseReviewNote".into(), input.get("note").cloned().unwrap_or(json!("Requested changes")));
            bump_revision(state, "phase-changes", seq);
            Ok((None, "Phase changes requested".into()))
        }
        R5Kind::NewTask => {
            let phase_id = model::text(input, "phaseId").to_owned();
            let task_id = model::text(input, "id").to_owned();
            let title = model::text(input, "title").to_owned();
            let snapshot = state.snapshot.as_mut().ok_or_else(|| "No snapshot".to_owned())?;
            if let Some(tasks) = snapshot.get_mut("tasks").and_then(Value::as_array_mut) {
                tasks.push(json!({
                    "id": task_id, "project": project, "phaseId": phase_id, "title": title,
                    "state": "DRAFT", "revision": format!("fixture-{task_id}-{seq}"),
                    "instruction": "", "kind": "phase", "parentApproved": true,
                }));
            }
            bump_revision(state, "new-task", seq);
            Ok((None, "Draft task created".into()))
        }
        R5Kind::ReviewPlanning => {
            let packet = packet_mut(state, &project, &id).ok_or_else(|| "Planning packet is missing".to_owned())?;
            let outcome = model::text(input, "outcome").to_owned();
            packet.insert("decision".into(), json!({
                "outcome": outcome,
                "draftHash": packet.get("draftHash").cloned().unwrap_or(Value::Null),
                "reportHash": packet.get("reviewReportHash").cloned().unwrap_or(Value::Null),
            }));
            bump_revision(state, "planning-decision", seq);
            Ok((None, "Planning decision recorded".into()))
        }
        R5Kind::QualifyPlanning => Ok((None, "Planning route qualified".into())),
        R5Kind::DraftPlanning => Ok((None, "Planning draft recorded".into())),
        R5Kind::CriticPlanning => Ok((None, "Planning critic report saved".into())),
        R5Kind::CreateIssue => {
            let issue_id = format!("{}", 100 + seq);
            Ok((Some(json!({"id": issue_id, "url": format!("https://github.com/org/upstream/issues/{issue_id}")})), "Issue created".into()))
        }
        R5Kind::MergePr => {
            let task = task_mut(state, &project, &id).ok_or_else(|| "Task is missing".to_owned())?;
            task.insert("prObservation".into(), json!("merge requested"));
            bump_revision(state, "merge", seq);
            Ok((None, "Pull request merge requested".into()))
        }
    }
}

fn spawn<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    kind: R5Kind,
    method: &'static str,
    input: Value,
    key: String,
) {
    if host.dashboard().r5.phase.busy() {
        return;
    }
    let seq = next_seq(host);
    if host.dashboard_fixture() {
        let outcome = {
            let state = host.dashboard_mut();
            match fixture_result(state, kind, &input, seq) {
                Ok((payload, message)) => R5Outcome {
                    request_id: seq,
                    key,
                    result: Ok((payload, message)),
                },
                Err(message) => R5Outcome {
                    request_id: seq,
                    key,
                    result: Err(message),
                },
            }
        };
        apply_outcome(host.dashboard_mut(), outcome);
        tx.instant();
        return;
    }
    host.dashboard_mut().r5.phase = R5Phase::Working { request_id: seq, kind };
    let server = host.dashboard_server();
    let directory = host.dashboard_directory();
    let waker = host.dashboard_waker();
    let results = Arc::clone(&host.dashboard_untracked().r5.results);
    let (Some(server), Some(directory)) = (server, directory) else {
        apply_outcome(
            host.dashboard_mut(),
            R5Outcome {
                request_id: seq,
                key,
                result: Err("The Agent Dashboard server plugin is unavailable.".into()),
            },
        );
        tx.instant();
        return;
    };
    let task_key = key.clone();
    let spawned = opencode_kit::async_task::spawn_async("agent-dashboard-r5", async move {
        let result = match server.agent_dashboard_command(method, &directory, input).await {
            Ok(output) => {
                if kind == R5Kind::PreviewSubmission {
                    let preview = output.get("preview").cloned().unwrap_or(output);
                    Ok((Some(preview), "Submission preview ready".into()))
                } else if kind == R5Kind::PreviewPlanning {
                    let preview = output.get("preview").cloned().unwrap_or(output);
                    Ok((Some(preview), "Planning review preview ready".into()))
                } else {
                    let message = output
                        .get("message")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .unwrap_or_else(|| {
                            if kind == R5Kind::ApprovePhase {
                                "Phase approved".to_owned()
                            } else {
                                format!("{kind:?} completed")
                            }
                        });
                    Ok((Some(output), message))
                }
            }
            Err(error) => Err(command_failure(error)),
        };
        if let Ok(mut queue) = results.lock() {
            queue.push(R5Outcome {
                request_id: seq,
                key: task_key,
                result,
            });
        }
        if let Some(wake) = waker {
            wake();
        }
    });
    if spawned.is_err() {
        apply_outcome(
            host.dashboard_mut(),
            R5Outcome {
                request_id: seq,
                key,
                result: Err("Could not start the dashboard action task".into()),
            },
        );
        tx.instant();
    }
}

fn apply_outcome(state: &mut crate::State, outcome: R5Outcome) {
    if state.r5.phase.request_id() != Some(outcome.request_id)
        && !matches!(state.r5.phase, R5Phase::Idle)
    {
        return;
    }
    match outcome.result {
        Ok((Some(payload), message)) => {
            if let Some(preview) = payload.get("previewKey") {
                let _ = preview;
                state.r5.phase = R5Phase::SubmissionPreview {
                    request_id: outcome.request_id,
                    key: outcome.key,
                    preview: payload,
                };
            } else if payload.get("packetId").is_some() && payload.get("findings").is_some() {
                state.r5.phase = R5Phase::PlanningPreview {
                    request_id: outcome.request_id,
                    key: outcome.key,
                    preview: payload,
                };
            } else {
                state.r5.phase = R5Phase::Notice { message };
                crate::editor::request_reload(state);
            }
        }
        Ok((None, message)) => {
            state.r5.phase = R5Phase::Notice { message };
            crate::editor::request_reload(state);
        }
        Err(message) => {
            state.r5.phase = R5Phase::Error { message };
        }
    }
}

/// Drain asynchronous R5 action results.
pub fn poll(host: &mut dyn AgentDashboardHost, tx: &mut Tx) -> bool {
    let results = Arc::clone(&host.dashboard_untracked().r5.results);
    let mut outcomes = Vec::new();
    if let Ok(mut queue) = results.lock() {
        outcomes.append(&mut *queue);
    }
    let mut changed = false;
    for outcome in outcomes {
        apply_outcome(host.dashboard_mut(), outcome);
        changed = true;
    }
    if changed {
        tx.instant();
    }
    changed
}

pub fn dismiss(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    let phase = &mut host.dashboard_mut().r5.phase;
    if !phase.busy() {
        *phase = R5Phase::Idle;
        tx.instant();
    }
}

#[path = "r5_actions.rs"]
mod actions;
pub use actions::*;
