//! Explicit dashboard state machine: load lifecycle, lens selection, Miller depth, and reveal.

use std::sync::{Arc, Mutex};

use rune::TextEdit;
use serde_json::Value;

use crate::controls::{self, ControlOutcome, ControlState};
use crate::editor::{self, ActionOutcome, ActionPhase, ApprovalPreviewState, EditorTarget};
use crate::model::{
    DetailTarget, Lens, array, lens_rows, notice_target, phase_ids, project_names, task_ids, text,
};
use crate::stream::LogState;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadPhase {
    #[default]
    Idle,
    Loading,
    Ready,
    Unavailable,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnapshotFailure {
    Unavailable,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchOutcome {
    pub request: u64,
    pub result: Result<Value, SnapshotFailure>,
}

#[derive(Debug)]
pub struct State {
    pub load: LoadPhase,
    pub fixture: bool,
    pub snapshot: Option<Value>,
    pub error: Option<String>,
    pub lens: Lens,
    pub column: usize,
    pub browse_column: usize,
    pub project: Option<String>,
    pub phase: Option<String>,
    pub task: Option<String>,
    pub detail: Option<DetailTarget>,
    pub lens_row: usize,
    pub dirty_editor: bool,
    pub editor: TextEdit,
    pub editor_target: Option<EditorTarget>,
    pub editor_base: String,
    pub action: ActionPhase,
    pub approval_preview: Option<ApprovalPreviewState>,
    pub action_seq: u64,
    pub editor_results: Arc<Mutex<Vec<ActionOutcome>>>,
    pub control: ControlState,
    pub r5: crate::r5::R5State,
    pub remote: crate::remote::RemoteState,
    pub log: LogState,
    pub workspace: crate::layout::WorkspaceState,
    pub next_refresh: Option<rune::time::Instant>,
    pub request_id: u64,
    pub in_flight: bool,
    pub focus_requested: bool,
    pub results: Arc<Mutex<Vec<FetchOutcome>>>,
    /// Set after the first startup routing decision in an interactive window so Home stays reachable.
    pub startup_done: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            load: LoadPhase::Idle,
            fixture: false,
            snapshot: None,
            error: None,
            lens: Lens::Browse,
            column: 0,
            browse_column: 0,
            project: None,
            phase: None,
            task: None,
            detail: None,
            lens_row: 0,
            dirty_editor: false,
            editor: editor::editor_text(""),
            editor_target: None,
            editor_base: String::new(),
            action: ActionPhase::Idle,
            approval_preview: None,
            action_seq: 0,
            editor_results: Arc::new(Mutex::new(Vec::new())),
            control: ControlState::default(),
            r5: crate::r5::R5State::default(),
            remote: crate::remote::RemoteState::default(),
            log: LogState::default(),
            workspace: crate::layout::WorkspaceState::default(),
            next_refresh: None,
            request_id: 0,
            in_flight: false,
            focus_requested: true,
            results: Arc::new(Mutex::new(Vec::new())),
            startup_done: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Start,
    Retry,
    FetchStarted { request: u64 },
    FetchDone(FetchOutcome),
    SelectProject(String),
    SelectPhase(String),
    SelectTask(String),
    SetLens(Lens),
    NextLens,
    PrevLens,
    SelectLensRow(usize),
    Activate,
    MoveRow(i32),
    MoveColumn(i32),
    CloseDetail,
    BackToBrowse,
    OpenNoticeTarget(DetailTarget),
    EditorChanged,
    DiscardEdits,
    SaveStarted { request_id: u64 },
    PreviewStarted { request_id: u64 },
    ApproveStarted { request_id: u64, digest: String },
    ActionDone(ActionOutcome),
    ClearPreview,
    ControlDone(ControlOutcome),
    FocusTask { project: String, id: String },
    ToggleSplit,
    SetSplitTab(crate::layout::SplitPaneTab),
    ToggleSplitExpanded,
    SetColumnWidthMode(crate::layout::ColumnWidthMode),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Redraw,
    Reveal { column: usize, row: Option<String> },
}

fn project_list(state: &State) -> Vec<String> {
    state
        .snapshot
        .as_ref()
        .map(project_names)
        .unwrap_or_default()
}

fn phase_list(state: &State, project: &str) -> Vec<String> {
    state
        .snapshot
        .as_ref()
        .map(|s| phase_ids(s, project))
        .unwrap_or_default()
}

fn task_list(state: &State, project: &str, phase: &str) -> Vec<String> {
    state
        .snapshot
        .as_ref()
        .map(|s| task_ids(s, project, phase))
        .unwrap_or_default()
}

fn lens_len(state: &State) -> usize {
    crate::remote::rows_or_local(state, state.lens).len()
}

fn project_row_key(name: &str) -> String {
    format!("dashboard-project-{name}")
}
fn phase_row_key(project: &str, id: &str) -> String {
    format!("dashboard-phase-{project}-{id}")
}
fn task_row_key(project: &str, id: &str) -> String {
    format!("dashboard-task-{project}-{id}")
}

fn reveal_current(state: &State) -> Effect {
    if state.lens == Lens::Browse {
        let row = match state.column {
            0 => state.project.as_deref().map(project_row_key),
            1 => state
                .phase
                .as_deref()
                .map(|p| phase_row_key(state.project.as_deref().unwrap_or(""), p)),
            2 => state
                .task
                .as_deref()
                .map(|t| task_row_key(state.project.as_deref().unwrap_or(""), t)),
            _ => state.detail.as_ref().map(DetailTarget::key),
        };
        Effect::Reveal {
            column: state.column.min(3),
            row,
        }
    } else {
        let row = crate::remote::rows_or_local(state, state.lens)
            .get(state.lens_row)
            .map(|r| r.target.key());
        Effect::Reveal { column: 0, row }
    }
}

pub(crate) fn normalize_selection(state: &mut State) {
    let Some(snapshot) = state.snapshot.clone() else {
        return;
    };
    let names = project_names(&snapshot);
    if state
        .project
        .as_deref()
        .is_some_and(|p| !names.iter().any(|n| n == p))
    {
        state.project = None;
    }
    if state.project.is_none() {
        state.project = names.first().cloned();
    }
    if let Some(project) = state.project.clone() {
        let phases = phase_ids(&snapshot, &project);
        if state
            .phase
            .as_deref()
            .is_some_and(|p| !phases.iter().any(|n| n == p))
        {
            state.phase = None;
        }
        if state.phase.is_none() {
            state.phase = phases.first().cloned();
        }
        if let (Some(phase), Some(task)) = (state.phase.as_deref(), state.task.as_deref())
            && !task_ids(&snapshot, &project, phase)
                .iter()
                .any(|t| t == task)
        {
            state.task = None;
            state.detail = None;
        }
    } else {
        state.phase = None;
        state.task = None;
        state.detail = None;
    }
    if state.lens.is_secondary() {
        let len = crate::remote::rows_or_local(state, state.lens).len();
        state.lens_row = state.lens_row.min(len.saturating_sub(1));
    }
}

fn select_project(state: &mut State, project: String) -> Effect {
    if state.lens != Lens::Browse {
        state.lens = Lens::Browse;
        state.column = state.browse_column;
    }
    state.project = Some(project);
    state.phase = None;
    state.task = None;
    state.column = 1;
    state.browse_column = 1;
    normalize_selection(state);
    state.detail = state.project.clone().map(|project| DetailTarget::Project { project });
    reveal_current(state)
}

fn select_phase(state: &mut State, phase: String) -> Effect {
    state.phase = Some(phase);
    state.task = None;
    state.column = 2;
    state.browse_column = 2;
    normalize_selection(state);
    state.detail = state.project.clone().zip(state.phase.clone()).map(|(project, phase)| DetailTarget::Phase { project, phase });
    reveal_current(state)
}

fn select_task(state: &mut State, task: String) -> Effect {
    let Some(project) = state.project.clone() else {
        return Effect::None;
    };
    state.task = Some(task.clone());
    state.detail = Some(DetailTarget::Task { project, id: task });
    state.column = 3;
    state.browse_column = 3;
    reveal_current(state)
}

fn select_lens(state: &mut State, lens: Lens) -> Effect {
    if state.lens == Lens::Browse {
        state.browse_column = state.column;
    }
    state.lens = lens;
    state.column = if lens.is_secondary() {
        0
    } else {
        state.browse_column
    };
    state.lens_row = 0;
    state.focus_requested = true;
    normalize_selection(state);
    if lens.is_secondary() {
        if let Some(row) = crate::remote::rows_or_local(state, lens).first() {
            state.detail = Some(row.target.clone());
        }
    } else if let Some(project) = state.project.clone()
        && let Some(phase) = state.phase.clone()
    {
        if let Some(task) = state.task.clone() {
            state.detail = Some(DetailTarget::Task { project, id: task });
        } else if state
            .detail
            .as_ref()
            .is_some_and(|d| matches!(d, DetailTarget::Task { .. } | DetailTarget::Notice { .. }))
        {
            state.detail = None;
        }
        let _ = phase;
    }
    reveal_current(state)
}

fn move_lens_row(state: &mut State, delta: i32) -> Effect {
    let len = lens_len(state);
    if len == 0 {
        state.detail = None;
        return Effect::Redraw;
    }
    let current = state.lens_row.min(len - 1) as i32;
    let next = (current + delta).clamp(0, (len - 1) as i32) as usize;
    state.lens_row = next;
    if let Some(row) = crate::remote::rows_or_local(state, state.lens).get(next) {
        state.detail = Some(row.target.clone());
    }
    reveal_current(state)
}

fn move_browse_row(state: &mut State, delta: i32) -> Effect {
    match state.column {
        0 => {
            let names = project_list(state);
            if names.is_empty() {
                return Effect::None;
            }
            let current = state
                .project
                .as_deref()
                .and_then(|p| names.iter().position(|n| n == p))
                .unwrap_or(0) as i32;
            let next = (current + delta).clamp(0, (names.len() - 1) as i32) as usize;
            if let Some(name) = names.get(next).cloned() {
                state.project = Some(name);
                state.phase = None;
                state.task = None;
                normalize_selection(state);
                state.detail = state.project.clone().map(|project| DetailTarget::Project { project });
            }
            reveal_current(state)
        }
        1 => {
            let Some(project) = state.project.clone() else {
                return Effect::None;
            };
            let phases = phase_list(state, &project);
            if phases.is_empty() {
                state.phase = None;
                state.task = None;
                state.detail = None;
                return Effect::Redraw;
            }
            let current = state
                .phase
                .as_deref()
                .and_then(|p| phases.iter().position(|n| n == p))
                .unwrap_or(0) as i32;
            let next = (current + delta).clamp(0, (phases.len() - 1) as i32) as usize;
            if let Some(phase) = phases.get(next).cloned() {
                state.phase = Some(phase.clone());
                state.task = None;
                state.detail = Some(DetailTarget::Phase { project, phase });
            }
            reveal_current(state)
        }
        2 => {
            let (Some(project), Some(phase)) = (state.project.clone(), state.phase.clone()) else {
                return Effect::None;
            };
            let tasks = task_list(state, &project, &phase);
            if tasks.is_empty() {
                state.task = None;
                state.detail = None;
                return Effect::Redraw;
            }
            let current = state
                .task
                .as_deref()
                .and_then(|t| tasks.iter().position(|n| n == t));
            let current = match current {
                Some(i) => i as i32,
                None if delta > 0 => -1,
                None => tasks.len() as i32,
            };
            let next = (current + delta).clamp(0, (tasks.len() - 1) as i32) as usize;
            if let Some(task) = tasks.get(next).cloned() {
                state.task = Some(task.clone());
                state.detail = Some(DetailTarget::Task { project, id: task });
            }
            reveal_current(state)
        }
        _ => Effect::None,
    }
}

fn move_column(state: &mut State, delta: i32) -> Effect {
    if state.lens != Lens::Browse {
        if delta < 0 && state.column == 0 {
            return select_lens(state, Lens::Browse);
        }
        state.column = ((state.column as i32 + delta).clamp(0, 1)) as usize;
        return reveal_current(state);
    }
    let next = (state.column.min(3) as i32 + delta).clamp(0, 3) as usize;
    state.column = next;
    state.browse_column = next;
    if next >= 1 && state.project.is_none() {
        state.project = project_list(state).first().cloned();
    }
    if next >= 2
        && state.phase.is_none()
        && let Some(project) = state.project.clone()
    {
        state.phase = phase_list(state, &project).first().cloned();
    }
    if next >= 3
        && state.task.is_none()
        && let (Some(project), Some(phase)) = (state.project.clone(), state.phase.clone())
        && let Some(task) = task_list(state, &project, &phase).first().cloned()
    {
        state.task = Some(task.clone());
        state.detail = Some(DetailTarget::Task { project, id: task });
    }
    if next <= 2 {
        state.detail = match (
            state.project.clone(),
            state.phase.clone(),
            state.task.clone(),
        ) {
            (Some(project), Some(phase), None) if next == 2 => {
                Some(DetailTarget::Phase { project, phase })
            }
            (Some(project), _, None) => Some(DetailTarget::Project { project }),
            (_, _, Some(task)) if next == 2 => Some(DetailTarget::Task {
                project: state.project.clone().unwrap_or_default(),
                id: task,
            }),
            _ => state.detail.clone(),
        };
    }
    reveal_current(state)
}

fn activate(state: &mut State) -> Effect {
    if state.lens.is_secondary() {
        let snapshot = state.snapshot.clone();
        if let Some(snapshot) = snapshot
            && let Some(row) = crate::remote::rows_or_local(state, state.lens)
                .get(state.lens_row)
                .cloned()
        {
            if let DetailTarget::Notice { key } = &row.target {
                let resolved = array(&snapshot, "notices")
                    .iter()
                    .find(|notice| text(notice, "keyId") == key)
                    .and_then(notice_target);
                if let Some(target) = resolved {
                    return open_target_from_notice(state, &target);
                }
            }
            state.detail = Some(row.target);
            state.column = 1;
            return reveal_current(state);
        }
        return Effect::Redraw;
    }
    match state.column {
        0 => {
            if let Some(project) = state.project.clone() {
                select_project(state, project)
            } else {
                Effect::None
            }
        }
        1 => {
            if let Some(phase) = state.phase.clone() {
                select_phase(state, phase)
            } else if let Some(project) = state.project.clone() {
                if let Some(phase) = phase_list(state, &project).first().cloned() {
                    select_phase(state, phase)
                } else {
                    Effect::None
                }
            } else {
                Effect::None
            }
        }
        2 => {
            if let Some(task) = state.task.clone() {
                select_task(state, task)
            } else if let (Some(project), Some(phase)) =
                (state.project.clone(), state.phase.clone())
            {
                if let Some(task) = task_list(state, &project, &phase).first().cloned() {
                    select_task(state, task)
                } else {
                    Effect::None
                }
            } else {
                Effect::None
            }
        }
        _ => Effect::Redraw,
    }
}

fn open_target_from_notice(state: &mut State, target: &DetailTarget) -> Effect {
    match target {
        DetailTarget::Task { project, id } => {
            state.lens = Lens::Browse;
            state.project = Some(project.clone());
            normalize_selection(state);
            state.phase = state.phase.clone().or_else(|| {
                state.snapshot.as_ref().and_then(|s| {
                    array(s, "tasks")
                        .iter()
                        .find(|t| text(t, "project") == project && text(t, "id") == id)
                        .map(|t| text(t, "phaseId").to_owned())
                })
            });
            state.task = Some(id.clone());
            state.detail = Some(target.clone());
            state.column = 3;
            state.browse_column = 3;
            reveal_current(state)
        }
        DetailTarget::Phase { project, phase } => {
            state.lens = Lens::Browse;
            state.project = Some(project.clone());
            state.phase = Some(phase.clone());
            state.task = None;
            state.detail = Some(target.clone());
            state.column = 3;
            state.browse_column = 3;
            reveal_current(state)
        }
        DetailTarget::Planning { project, id } => {
            state.lens = Lens::Plans;
            state.column = 0;
            state.detail = Some(target.clone());
            state.lens_row = state
                .snapshot
                .as_ref()
                .map(|s| {
                    lens_rows(s, Lens::Plans)
                        .iter()
                        .position(|r| r.project == *project && r.id == *id)
                        .unwrap_or(0)
                })
                .unwrap_or(0);
            let _ = project;
            reveal_current(state)
        }
        DetailTarget::Feature { id } => {
            state.lens = Lens::Features;
            state.column = 0;
            state.detail = Some(target.clone());
            state.lens_row = state
                .snapshot
                .as_ref()
                .map(|s| {
                    lens_rows(s, Lens::Features)
                        .iter()
                        .position(|r| r.id == *id)
                        .unwrap_or(0)
                })
                .unwrap_or(0);
            reveal_current(state)
        }
        other => {
            state.detail = Some(other.clone());
            state.column = 1;
            reveal_current(state)
        }
    }
}

pub fn step(state: &mut State, event: Event) -> Effect {
    let mut sync_editor = true;
    let effect = match event {
        Event::Start | Event::Retry => {
            if !(state.fixture && state.snapshot.is_some()) {
                state.load = LoadPhase::Loading;
                state.in_flight = false;
                state.error = None;
            }
            Effect::Redraw
        }
        Event::FetchStarted { request } => {
            if request == state.request_id {
                state.in_flight = true;
            }
            Effect::None
        }
        Event::FetchDone(outcome) => {
            if outcome.request != state.request_id {
                return Effect::None;
            }
            state.in_flight = false;
            match outcome.result {
                Ok(snapshot) => {
                    state.workspace.capabilities =
                        crate::layout::WorkspaceCapabilities::from_snapshot(&snapshot);
                    state.snapshot = Some(snapshot);
                    state.load = LoadPhase::Ready;
                    state.error = None;
                    normalize_selection(state);
                    reveal_current(state)
                }
                Err(SnapshotFailure::Unavailable) => {
                    state.load = if state.snapshot.is_some() {
                        LoadPhase::Ready
                    } else {
                        LoadPhase::Unavailable
                    };
                    state.error =
                        Some("Agent Dashboard plugin is not installed on this server".into());
                    Effect::Redraw
                }
                Err(SnapshotFailure::Other(message)) => {
                    state.load = if state.snapshot.is_some() {
                        LoadPhase::Ready
                    } else {
                        LoadPhase::Failed
                    };
                    state.error = Some(message);
                    Effect::Redraw
                }
            }
        }
        Event::SelectProject(project) => select_project(state, project),
        Event::SelectPhase(phase) => select_phase(state, phase),
        Event::SelectTask(task) => select_task(state, task),
        Event::SetLens(lens) => select_lens(state, lens),
        Event::NextLens => {
            let lens = state.lens.next();
            select_lens(state, lens)
        }
        Event::PrevLens => {
            let lens = state.lens.previous();
            select_lens(state, lens)
        }
        Event::SelectLensRow(index) => {
            state.lens_row = index;
            if let Some(row) = crate::remote::rows_or_local(state, state.lens).get(index) {
                state.detail = Some(row.target.clone());
                if let DetailTarget::Notice { .. } = row.target {
                    // selecting previews the notice; Activate opens its guarded target
                }
            }
            reveal_current(state)
        }
        Event::Activate => activate(state),
        Event::MoveRow(delta) => {
            if state.lens.is_secondary() {
                move_lens_row(state, delta)
            } else if state.column == 3 {
                Effect::None
            } else {
                move_browse_row(state, delta)
            }
        }
        Event::MoveColumn(delta) => move_column(state, delta),
        Event::CloseDetail => {
            state.detail = None;
            if state.lens == Lens::Browse {
                state.column = state.column.min(2);
                state.browse_column = state.column;
            } else {
                state.column = 0;
            }
            reveal_current(state)
        }
        Event::BackToBrowse => select_lens(state, Lens::Browse),
        Event::OpenNoticeTarget(target) => open_target_from_notice(state, &target),
        Event::EditorChanged => {
            sync_editor = false;
            editor::after_edit(state);
            Effect::Redraw
        }
        Event::DiscardEdits => {
            sync_editor = false;
            editor::discard_state(state);
            Effect::Redraw
        }
        Event::SaveStarted { request_id } => {
            sync_editor = false;
            if !state.action.busy() && state.dirty_editor && state.editor_target.is_some() {
                state.approval_preview = None;
                state.action = ActionPhase::Saving {
                    request_id,
                    snapshot: state.editor.text.clone(),
                };
                Effect::Redraw
            } else {
                Effect::None
            }
        }
        Event::PreviewStarted { request_id } => {
            sync_editor = false;
            if !state.action.busy()
                && !state.dirty_editor
                && state.editor_target.is_some()
                && state.approval_preview.is_none()
            {
                state.action = ActionPhase::Previewing { request_id };
                Effect::Redraw
            } else {
                Effect::None
            }
        }
        Event::ApproveStarted { request_id, digest } => {
            sync_editor = false;
            let matches = state
                .approval_preview
                .as_ref()
                .is_some_and(|preview| preview.digest == digest);
            if !state.action.busy() && !state.dirty_editor && matches {
                state.action = ActionPhase::Approving { request_id, digest };
                Effect::Redraw
            } else {
                Effect::None
            }
        }
        Event::ActionDone(outcome) => {
            sync_editor = false;
            editor::apply_outcome(state, outcome)
        }
        Event::ClearPreview => {
            sync_editor = false;
            state.approval_preview = None;
            if matches!(
                &state.action,
                ActionPhase::PreviewReady { .. }
                    | ActionPhase::Previewing { .. }
                    | ActionPhase::Error { .. }
                    | ActionPhase::Notice { .. }
            ) {
                state.action = ActionPhase::Idle;
            }
            Effect::Redraw
        }
        Event::ControlDone(outcome) => {
            sync_editor = false;
            controls::apply_outcome(state, outcome)
        }
        Event::FocusTask { project, id } => {
            open_target_from_notice(state, &DetailTarget::Task { project, id })
        }
        Event::ToggleSplit
        | Event::SetSplitTab(_)
        | Event::ToggleSplitExpanded
        | Event::SetColumnWidthMode(_) => {
            sync_editor = false;
            crate::layout::step_event(&mut state.workspace, &event)
        }
    };
    if sync_editor {
        editor::sync(state);
    }
    effect
}

pub use crate::lifecycle::{apply_effect, open, retry, seed_fixture, select_lens_from_ui};
