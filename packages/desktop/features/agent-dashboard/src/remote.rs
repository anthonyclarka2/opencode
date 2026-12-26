//! Server-projected list/detail cache and idle/event refresh driver.

use std::sync::{Arc, Mutex};

use rune::Tx;
use serde_json::{Value, json};

use crate::host::AgentDashboardHost;
use crate::model::{self, DetailTarget, Lens, LensRow};
use crate::state::State;

#[derive(Clone, Debug)]
pub enum RemoteOutcome {
    List { key: String, result: Result<Value, String> },
    Detail { key: String, result: Result<Value, String> },
}

#[derive(Clone, Debug, Default)]
pub struct RemoteState {
    pub list_rows: Vec<Value>,
    pub list_key: String,
    pub detail: Option<Value>,
    pub detail_key: String,
    pub pending_list: Option<String>,
    pub pending_detail: Option<String>,
    pub results: Arc<Mutex<Vec<RemoteOutcome>>>,
}

pub fn view_for(lens: Lens) -> Option<&'static str> {
    match lens {
        Lens::NeedsMe => Some("needs-me"),
        Lens::Ready => Some("ready"),
        Lens::Running => Some("running"),
        Lens::Waiting => Some("waiting"),
        Lens::Backlog => Some("backlog"),
        Lens::Completed => Some("completed"),
        Lens::Portfolio => Some("tasks"),
        Lens::Features => Some("features"),
        Lens::Browse | Lens::Queue | Lens::Dag | Lens::Plans | Lens::Notices => None,
    }
}

fn target_from_row(row: &Value, kind: &'static str, project: &str, id: &str) -> DetailTarget {
    let target = row.get("target").filter(|value| value.is_object());
    if let Some(target) = target {
        let target_kind = model::text(target, "kind");
        let target_project = {
            let value = model::text(target, "project");
            if value.is_empty() { project } else { value }
        };
        match target_kind {
            "task-detail" | "task-editor" | "submission-preview" | "pr-evidence" => {
                let task_id = {
                    let value = model::text(target, "id");
                    if value.is_empty() { id } else { value }
                };
                return DetailTarget::Task {
                    project: target_project.to_owned(),
                    id: task_id.to_owned(),
                };
            }
            "phase" => {
                let phase = {
                    let value = model::text(target, "phaseId");
                    if value.is_empty() { id } else { value }
                };
                return DetailTarget::Phase {
                    project: target_project.to_owned(),
                    phase: phase.to_owned(),
                };
            }
            "planning-review" => {
                let packet = {
                    let value = model::text(target, "packetId");
                    if value.is_empty() { id } else { value }
                };
                return DetailTarget::Planning {
                    project: target_project.to_owned(),
                    id: packet.to_owned(),
                };
            }
            "feature" => {
                let feature = {
                    let value = model::text(target, "featureId");
                    if value.is_empty() { id } else { value }
                };
                return DetailTarget::Feature {
                    id: feature.to_owned(),
                };
            }
            _ => {}
        }
    }
    match kind {
        "phase" => DetailTarget::Phase {
            project: project.to_owned(),
            phase: id.to_owned(),
        },
        "planning" => DetailTarget::Planning {
            project: project.to_owned(),
            id: id.to_owned(),
        },
        "feature" => DetailTarget::Feature { id: id.to_owned() },
        "notice" => DetailTarget::Notice { key: id.to_owned() },
        _ => DetailTarget::Task {
            project: project.to_owned(),
            id: id.to_owned(),
        },
    }
}

fn row_to_lens(row: &Value) -> LensRow {
    let project = model::text(row, "project").to_owned();
    let id = model::text(row, "id").to_owned();
    let raw_type = model::text(row, "type");
    let kind: &'static str = match raw_type {
        "task" => "task",
        "phase" | "roadmap" => "phase",
        "planning" => "planning",
        "feature" => "feature",
        "issue" => "issue",
        _ => "task",
    };
    let state = {
        let state = model::text(row, "state");
        if state.is_empty() {
            model::text(row, "rawState").to_owned()
        } else {
            state.to_owned()
        }
    };
    let title = model::text(row, "title").to_owned();
    let target = target_from_row(row, kind, &project, &id);
    LensRow {
        project: project.clone(),
        kind,
        id: id.clone(),
        title,
        state,
        revision: model::text(row, "revision").to_owned(),
        blocker: model::text(row, "blocker").to_owned(),
        target,
    }
}

pub fn rows_or_local(state: &State, lens: Lens) -> Vec<LensRow> {
    if let Some(view) = view_for(lens)
        && state.remote.list_key == view
    {
        return state.remote.list_rows.iter().map(row_to_lens).collect();
    }
    state
        .snapshot
        .as_ref()
        .map(|snapshot| model::lens_rows(snapshot, lens))
        .unwrap_or_default()
}

pub fn rows_for_snapshot(state: &State, lens: Lens) -> Option<Vec<LensRow>> {
    let view = view_for(lens)?;
    (state.remote.list_key == view).then(|| state.remote.list_rows.iter().map(row_to_lens).collect())
}

impl RemoteState {
    pub fn detail_for(&self, key: &str) -> Option<&Value> {
        (self.detail_key == key).then_some(self.detail.as_ref()).flatten()
    }
}

pub fn poll(host: &mut dyn AgentDashboardHost, tx: &mut Tx) -> bool {
    let results = Arc::clone(&host.dashboard_untracked().remote.results);
    let mut outcomes = Vec::new();
    if let Ok(mut queue) = results.lock() {
        outcomes.append(&mut *queue);
    }
    let mut changed = false;
    for outcome in outcomes {
        let state = host.dashboard_mut();
        match outcome {
            RemoteOutcome::List { key, result } => {
                if state.remote.pending_list.as_deref() == Some(key.as_str()) {
                    state.remote.pending_list = None;
                }
                if let Ok(value) = result {
                    state.remote.list_key = key;
                    state.remote.list_rows = model::array(&value, "rows").to_vec();
                    changed = true;
                }
            }
            RemoteOutcome::Detail { key, result } => {
                if state.remote.pending_detail.as_deref() == Some(key.as_str()) {
                    state.remote.pending_detail = None;
                }
                if let Ok(value) = result {
                    state.remote.detail_key = key;
                    state.remote.detail = Some(value);
                    changed = true;
                }
            }
        }
    }
    if changed {
        tx.instant();
    }
    changed
}

fn detail_query(state: &State, key: &str) -> Option<Value> {
    let snapshot = state.snapshot.as_ref()?;
    let target = state.detail.as_ref()?;
    let project = match target {
        DetailTarget::Task { project, .. }
        | DetailTarget::Phase { project, .. }
        | DetailTarget::Planning { project, .. }
        | DetailTarget::Run { project, .. } => project.clone(),
        DetailTarget::Feature { .. } | DetailTarget::Notice { .. } | DetailTarget::Project { .. }
        | DetailTarget::DagNode { .. } => state
            .project
            .clone()
            .or_else(|| model::project_names(snapshot).into_iter().next())
            .unwrap_or_else(|| "project".into()),
    };
    let _ = key;
    let query = match target {
        DetailTarget::Task { id, .. } => json!({"project": project, "type": "task", "id": id}),
        DetailTarget::Phase { phase, .. } => json!({"project": project, "type": "phase", "id": phase}),
        DetailTarget::Planning { id, .. } => json!({"project": project, "type": "planning", "id": id}),
        DetailTarget::Feature { id } => json!({"project": project, "type": "feature", "id": id}),
        DetailTarget::Notice { key } => {
            let project = model::array(snapshot, "notices")
                .iter()
                .find(|notice| model::text(notice, "keyId") == key)
                .map(|notice| model::text(notice, "project").to_owned())
                .unwrap_or(project);
            json!({"project": project, "type": "notice", "id": key})
        }
        DetailTarget::Run { run_id, .. } => json!({"project": project, "type": "run", "id": run_id}),
        DetailTarget::Project { .. } | DetailTarget::DagNode { .. } => return None,
    };
    Some(query)
}

pub fn drive(host: &mut dyn AgentDashboardHost, tx: &mut Tx) -> bool {
    if !host.is_dashboard_route() || host.dashboard_fixture() {
        return false;
    }
    let (snapshot_ready, list_view, detail_request) = {
        let state = host.dashboard_untracked();
        let ready = state.snapshot.is_some();
        let list_view = view_for(state.lens).map(str::to_owned);
        let key = state.detail.as_ref().map(DetailTarget::key);
        let detail = key.as_deref().and_then(|key| {
            let query = detail_query(state, key)?;
            Some((key.to_owned(), query))
        });
        (ready, list_view, detail)
    };
    if !snapshot_ready {
        return false;
    }
    let (Some(server), Some(directory)) = (host.dashboard_server(), host.dashboard_directory()) else {
        return false;
    };
    let waker = host.dashboard_waker();
    let mut spawned = false;
    if let Some(view) = list_view {
        let need = {
            let state = host.dashboard_untracked();
            state.remote.list_key != view && state.remote.pending_list.as_deref() != Some(view.as_str())
        };
        if need {
            host.dashboard_mut().remote.pending_list = Some(view.clone());
            let server = server.clone();
            let directory = directory.clone();
            let waker = waker.clone();
            let results = Arc::clone(&host.dashboard_untracked().remote.results);
            let _spawned = opencode_kit::async_task::spawn_async("agent-dashboard-list", async move {
                let result = server
                    .agent_dashboard_list(&directory, json!({"view": view}))
                    .await
                    .map_err(|error| error.to_string());
                if let Ok(mut queue) = results.lock() {
                    queue.push(RemoteOutcome::List { key: view, result });
                }
                if let Some(wake) = waker {
                    wake();
                }
            });
            spawned = true;
        }
    }
    if let Some((key, query)) = detail_request {
        let need = {
            let state = host.dashboard_untracked();
            state.remote.detail_key != key && state.remote.pending_detail.as_deref() != Some(key.as_str())
        };
        if need {
            host.dashboard_mut().remote.pending_detail = Some(key.clone());
            let server = server.clone();
            let directory = directory.clone();
            let waker = waker.clone();
            let results = Arc::clone(&host.dashboard_untracked().remote.results);
            let _spawned = opencode_kit::async_task::spawn_async("agent-dashboard-detail", async move {
                let result = server
                    .agent_dashboard_detail(&directory, query)
                    .await
                    .map_err(|error| error.to_string());
                if let Ok(mut queue) = results.lock() {
                    queue.push(RemoteOutcome::Detail { key, result });
                }
                if let Some(wake) = waker {
                    wake();
                }
            });
            spawned = true;
        }
    }
    if spawned {
        tx.instant();
    }
    spawned
}
