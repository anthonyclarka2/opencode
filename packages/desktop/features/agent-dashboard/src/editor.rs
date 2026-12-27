//! Task instruction editor state, dirty guard, approval preview, and detail controls.

use opencode_ui::palette::Pal;
use rune::{El, TextEdit, Tx, col, row, text};
use serde_json::Value;

use crate::host::AgentDashboardHost;
use crate::model::{self, DetailTarget};
use crate::r5::{self, R5Kind, R5Phase};
use crate::state::{Effect, LoadPhase, State};
use crate::{actions, ui};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorTarget {
    pub project: String,
    pub id: String,
    pub title: String,
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalPreviewState {
    pub digest: String,
    pub base: String,
    pub base_ref: Option<String>,
    pub branch: Option<String>,
    pub worktree: Option<String>,
    pub expected_head: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum ActionPhase {
    #[default]
    Idle,
    Saving {
        request_id: u64,
        snapshot: String,
    },
    Previewing {
        request_id: u64,
    },
    PreviewReady {
        request_id: u64,
        digest: String,
    },
    Approving {
        request_id: u64,
        digest: String,
    },
    Notice {
        message: String,
    },
    Error {
        message: String,
    },
}

impl ActionPhase {
    pub fn busy(&self) -> bool {
        matches!(
            self,
            Self::Saving { .. } | Self::Previewing { .. } | Self::Approving { .. }
        )
    }

    pub fn request_id(&self) -> Option<u64> {
        match self {
            Self::Saving { request_id, .. }
            | Self::Previewing { request_id }
            | Self::PreviewReady { request_id, .. }
            | Self::Approving { request_id, .. } => Some(*request_id),
            _ => None,
        }
    }

    pub fn preview_digest(&self) -> Option<&str> {
        match self {
            Self::PreviewReady { digest, .. } => Some(digest.as_str()),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Save,
    Preview,
    Approve,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionSuccess {
    Saved {
        revision: Option<String>,
    },
    Preview(ApprovalPreviewState),
    Approved {
        revision: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionFailure {
    Unavailable,
    Rejected(String),
    Other(String),
}

impl ActionFailure {
    pub fn message(&self) -> String {
        match self {
            Self::Unavailable => {
                "The Agent Dashboard server plugin is unavailable or read-only.".into()
            }
            Self::Rejected(message) | Self::Other(message) => message.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionOutcome {
    pub request_id: u64,
    pub kind: ActionKind,
    pub result: Result<ActionSuccess, ActionFailure>,
}

pub fn editable(snapshot: &Value) -> bool {
    !model::flag(snapshot, "readOnly") && model::text(snapshot, "writer") == "server-plugin"
}

pub fn editor_text(text: &str) -> TextEdit {
    TextEdit::new(text).with_return_inserts_newline(true)
}

pub fn selected_task_key(state: &State) -> Option<(String, String)> {
    match state.detail.as_ref()? {
        DetailTarget::Task { project, id } => Some((project.clone(), id.clone())),
        _ => None,
    }
}

fn task_snapshot(state: &State, project: &str, id: &str) -> Option<(String, String, String)> {
    let snapshot = state.snapshot.as_ref()?;
    let task = model::task_by_id(snapshot, project, id)?;
    Some((
        model::text(task, "title").to_owned(),
        model::text(task, "instruction").to_owned(),
        model::text(task, "revision").to_owned(),
    ))
}

/// Synchronize the editor with the selected task when clean; keep dirty drafts untouched.
pub fn sync(state: &mut State) {
    let Some((project, id)) = selected_task_key(state) else {
        return;
    };
    let Some((title, instruction, revision)) = task_snapshot(state, &project, &id) else {
        return;
    };
    if state.dirty_editor {
        if state.editor_target.is_none() {
            state.editor_target = Some(EditorTarget {
                project,
                id,
                title,
                revision,
            });
            state.editor_base = instruction;
        }
        return;
    }
    if let Some(target) = state.editor_target.as_mut()
        && target.project == project
        && target.id == id
    {
        let same = state.editor.text == instruction;
        let revision_changed = target.revision != revision;
        target.title = title;
        target.revision = revision;
        state.editor_base = instruction.clone();
        if !same {
            state.editor = editor_text(&instruction);
            state.approval_preview = None;
            if matches!(
                state.action,
                ActionPhase::Previewing { .. }
                    | ActionPhase::PreviewReady { .. }
                    | ActionPhase::Error { .. }
            ) {
                state.action = ActionPhase::Idle;
            }
        } else if revision_changed {
            state.approval_preview = None;
            if matches!(state.action, ActionPhase::PreviewReady { .. }) {
                state.action = ActionPhase::Idle;
            }
        }
        state.dirty_editor = false;
        return;
    }
    state.editor_target = Some(EditorTarget {
        project,
        id,
        title,
        revision,
    });
    state.editor_base = instruction.clone();
    state.editor = editor_text(&instruction);
    state.dirty_editor = false;
    state.approval_preview = None;
    state.action = ActionPhase::Idle;
}

pub fn after_edit(state: &mut State) {
    state.dirty_editor = state.editor.text != state.editor_base;
    state.approval_preview = None;
    if matches!(
        state.action,
        ActionPhase::Idle
            | ActionPhase::Notice { .. }
            | ActionPhase::Error { .. }
            | ActionPhase::PreviewReady { .. }
            | ActionPhase::Previewing { .. }
    ) {
        state.action = ActionPhase::Idle;
    }
}

pub fn discard_state(state: &mut State) {
    let target = state
        .editor_target
        .as_ref()
        .map(|t| (t.project.clone(), t.id.clone()))
        .or_else(|| selected_task_key(state));
    let restored = target.and_then(|(project, id)| {
        task_snapshot(state, &project, &id).map(|(title, instruction, revision)| {
            (project, id, title, instruction, revision)
        })
    });
    if let Some((project, id, title, instruction, revision)) = restored {
        state.editor_target = Some(EditorTarget {
            project,
            id,
            title,
            revision,
        });
        state.editor_base = instruction.clone();
        state.editor = editor_text(&instruction);
    } else {
        state.editor_target = None;
        state.editor_base.clear();
        state.editor = editor_text("");
    }
    state.dirty_editor = false;
    state.approval_preview = None;
    state.action = ActionPhase::Idle;
    sync(state);
}

pub fn seed_dirty(state: &mut State) {
    sync(state);
    if state.editor_target.is_some() {
        state.editor.text.push_str("\n\nUnsaved local note.");
        state.dirty_editor = true;
        state.action = ActionPhase::Idle;
        state.approval_preview = None;
    } else {
        state.dirty_editor = true;
    }
}

pub(crate) fn request_reload(state: &mut State) {
    if state.snapshot.is_some() && !state.fixture {
        state.load = LoadPhase::Loading;
        state.in_flight = false;
        state.error = None;
        state.request_id = state.request_id.wrapping_add(1);
    }
}

pub fn apply_outcome(state: &mut State, outcome: ActionOutcome) -> Effect {
    if state.action.request_id() != Some(outcome.request_id) {
        return Effect::None;
    }
    match outcome.kind {
        ActionKind::Save => match outcome.result {
            Ok(ActionSuccess::Saved { revision }) => {
                let snapshot = match &state.action {
                    ActionPhase::Saving { snapshot, .. } => snapshot.clone(),
                    _ => state.editor.text.clone(),
                };
                state.editor_base = snapshot;
                state.dirty_editor = state.editor.text != state.editor_base;
                if let (Some(target), Some(revision)) = (state.editor_target.as_mut(), revision) {
                    target.revision = revision;
                }
                state.action = ActionPhase::Notice {
                    message: "Saved to Org through the server plugin".into(),
                };
                request_reload(state);
                if selected_task_key(state).is_some_and(|(project, id)| {
                    state
                        .editor_target
                        .as_ref()
                        .is_none_or(|target| target.project != project || target.id != id)
                }) {
                    sync(state);
                }
                Effect::Redraw
            }
            Err(failure) => {
                state.action = ActionPhase::Error {
                    message: failure.message(),
                };
                Effect::Redraw
            }
            Ok(_) => Effect::None,
        },
        ActionKind::Preview => match outcome.result {
            Ok(ActionSuccess::Preview(info)) => {
                let digest = info.digest.clone();
                state.approval_preview = Some(info);
                state.action = ActionPhase::PreviewReady {
                    request_id: outcome.request_id,
                    digest,
                };
                Effect::Redraw
            }
            Err(failure) => {
                state.approval_preview = None;
                state.action = ActionPhase::Error {
                    message: failure.message(),
                };
                Effect::Redraw
            }
            Ok(_) => {
                state.action = ActionPhase::Idle;
                Effect::None
            }
        },
        ActionKind::Approve => match outcome.result {
            Ok(ActionSuccess::Approved { revision }) => {
                state.editor_base = state.editor.text.clone();
                state.dirty_editor = false;
                if let (Some(target), Some(revision)) = (state.editor_target.as_mut(), revision) {
                    target.revision = revision;
                }
                state.approval_preview = None;
                state.action = ActionPhase::Notice {
                    message: "Approved and queued".into(),
                };
                request_reload(state);
                Effect::Redraw
            }
            Err(failure) => {
                state.approval_preview = None;
                state.action = ActionPhase::Error {
                    message: failure.message(),
                };
                Effect::Redraw
            }
            Ok(_) => {
                state.action = ActionPhase::Idle;
                Effect::None
            }
        },
    }
}

pub fn footer_note(state: &State) -> String {
    if state.dirty_editor {
        "Unsaved task edits preserved across navigation".into()
    } else if let ActionPhase::Notice { message } = &state.action {
        message.clone()
    } else {
        "Editor ready · saves go through guarded RPC".into()
    }
}

fn status_line<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.dashboard();
    let (label, color) = match &state.action {
        ActionPhase::Idle if state.dirty_editor => ("Unsaved changes".to_owned(), p.warning),
        ActionPhase::Idle => ("Saved task is clean".to_owned(), p.muted),
        ActionPhase::Saving { .. } => ("Saving through the server plugin…".to_owned(), p.muted),
        ActionPhase::Previewing { .. } => ("Loading approval preview…".to_owned(), p.muted),
        ActionPhase::PreviewReady { .. } => {
            ("Review the preview digest before approving.".to_owned(), p.muted)
        }
        ActionPhase::Approving { .. } => ("Approving and queuing task…".to_owned(), p.muted),
        ActionPhase::Notice { message } => (message.clone(), p.success),
        ActionPhase::Error { message } => (format!("Error: {message}"), p.danger),
    };
    text(label)
        .key("dashboard-editor-status")
        .role("status")
        .font(ui::META)
        .color(color)
        .w_full()
        .min_w(0.0)
        .wrap_anywhere()
        .selectable(true)
}

fn preview_panel<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> Option<El> {
    let state = s.dashboard();
    let preview = state.approval_preview.as_ref()?;
    let busy = state.action.busy();
    let mut col_el = col()
        .key("dashboard-approval-preview")
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .px(10.0)
        .py(8.0)
        .radius(6.0)
        .fill(p.layer1)
        .border(0.5, p.border)
        .child(ui::section_title(p, "Approval preview"))
        .child(ui::field_row(p, "Digest", preview.digest.clone()))
        .child(ui::field_row(
            p,
            "Base",
            if preview.base.is_empty() {
                "(not resolved)".to_owned()
            } else {
                preview.base.clone()
            },
        ));
    if let Some(branch) = &preview.branch {
        col_el = col_el.child(ui::field_row(p, "Branch", branch.clone()));
    }
    if let Some(worktree) = &preview.worktree {
        col_el = col_el.child(ui::field_row(p, "Worktree", worktree.clone()));
    }
    if let Some(head) = preview.expected_head.as_ref().filter(|head| !head.is_empty()) {
        col_el = col_el.child(ui::field_row(p, "Expected head", head.clone()));
    }
    let buttons = row()
        .gap(6.0)
        .pt(6.0)
        .child(ui::action_button::<H>(
            p,
            "dashboard-confirm-approve",
            "Confirm approve",
            true,
            !busy,
            |s, tx| actions::confirm_approve(s, tx),
        ))
        .child(ui::action_button::<H>(
            p,
            "dashboard-cancel-preview",
            "Cancel",
            false,
            !busy,
            |s, tx| actions::cancel_preview(s, tx),
        ));
    Some(col_el.child(buttons))
}

fn editor_field<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.dashboard();
    let busy = state.action.busy();
    let input = rune::text_input(&state.editor, ui::BODY)
        .key("dashboard-editor-input")
        .w_full()
        .min_w(0.0)
        .min_h(140.0)
        .color(p.text)
        .placeholder("Task instructions", p.faint)
        .caret(p.text, p.selection)
        .selection_style(p.field_selection)
        .label_static("Task instructions")
        .spellcheck(false)
        .read_only(busy)
        .on_edit(|s: &mut H| &mut s.dashboard_mut().editor)
        .on_input_change(|s: &mut H, tx: &mut Tx| actions::editor_changed(s, tx))
        .on_submit(|s: &mut H, tx: &mut Tx| actions::save(s, tx))
        .on_input_key(|s: &mut H, ev, tx: &mut Tx| actions::editor_key(s, ev, tx));
    col()
        .w_full()
        .min_w(0.0)
        .min_h(140.0)
        .px(10.0)
        .py(8.0)
        .radius(6.0)
        .fill(p.layer1)
        .border(0.5, p.border)
        .child(input)
}

fn dirty_elsewhere<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.dashboard();
    let Some(target) = state.editor_target.as_ref() else {
        return col().w_full();
    };
    let busy = state.action.busy();
    col()
        .key("dashboard-dirty-banner")
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .px(10.0)
        .py(8.0)
        .radius(6.0)
        .fill(p.layer1)
        .border(0.5, p.warning)
        .child(
            text(format!(
                "Unsaved edits for {}/{} are preserved.",
                target.project, target.id
            ))
            .font(ui::BODY)
            .color(p.text)
            .w_full()
            .min_w(0.0)
            .wrap_anywhere(),
        )
        .child(
            row()
                .gap(6.0)
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-return-draft",
                    "Return to draft",
                    true,
                    !busy,
                    |s, tx| actions::return_to_draft(s, tx),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-discard-draft",
                    "Discard draft",
                    false,
                    !busy,
                    |s, tx| actions::discard(s, tx),
                )),
        )
}

fn parent_phase_banner<H: AgentDashboardHost + 'static>(
    s: &H,
    p: &Pal,
    task: &Value,
) -> El {
    let state = s.dashboard();
    let project = model::text(task, "project");
    let phase_id = model::text(task, "phaseId");
    let snapshot = state.snapshot.as_ref();
    let managed = snapshot.is_some_and(|snap| {
        let project_managed = model::project_by_name(snap, project)
            .is_some_and(|proj| model::flag(proj, "managed"));
        project_managed
            || model::array(snap, "phases").iter().any(|ph| {
                model::text(ph, "project") == project
                    && (!model::text(ph, "phasePacketId").is_empty()
                        || !model::text(ph, "phaseDecision").is_empty())
            })
    });
    let phase_rev = snapshot
        .and_then(|snap| model::phase_by_id(snap, project, phase_id))
        .map(|ph| model::text(ph, "revision").to_owned());
    let message = if managed {
        format!("Parent phase {phase_id} requires reviewed adoption before approving tasks.")
    } else {
        format!(
            "Parent phase {phase_id} is not approved. Approve phase {phase_id} before approving this task."
        )
    };
    let r5_busy = state.r5.phase.busy();
    let mut buttons = row().gap(6.0);
    if !managed
        && let Some(rev) = phase_rev
    {
        let (p1, ph1) = (project.to_owned(), phase_id.to_owned());
        buttons = buttons.child(ui::action_button::<H>(
            p,
            "dashboard-approve-parent-phase",
            format!("Approve phase {phase_id}"),
            true,
            !r5_busy,
            move |s, tx| r5::approve_phase(s, tx, &p1, &ph1, &rev),
        ));
    }
    let ph2 = phase_id.to_owned();
    buttons = buttons.child(ui::action_button::<H>(
        p,
        "dashboard-open-parent-phase",
        format!("Open phase {phase_id}"),
        false,
        true,
        move |s, tx| crate::selection::click_phase(s, &ph2, tx),
    ));
    let mut banner = col()
        .key("dashboard-parent-phase-banner")
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .px(10.0)
        .py(8.0)
        .radius(6.0)
        .fill(p.layer1)
        .border(0.5, p.warning)
        .child(
            text(message)
                .font(ui::META)
                .color(p.text)
                .w_full()
                .min_w(0.0)
                .wrap_anywhere(),
        )
        .child(buttons);
    let r5_status = match &state.r5.phase {
        R5Phase::Working {
            kind: R5Kind::ApprovePhase,
            ..
        } => Some(("Approving phase…".to_owned(), p.muted)),
        R5Phase::Error { message } => Some((format!("Error: {message}"), p.danger)),
        _ => None,
    };
    if let Some((status_text, status_color)) = r5_status {
        banner = banner.child(
            text(status_text)
                .key("dashboard-parent-phase-status")
                .role("status")
                .font(ui::META)
                .color(status_color)
                .w_full()
                .min_w(0.0)
                .wrap_anywhere(),
        );
    }
    banner
}

fn editor_controls<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, task: &Value) -> El {
    let state = s.dashboard();
    let busy = state.action.busy();
    let dirty = state.dirty_editor;
    let clean = !dirty && state.editor_target.is_some();
    let task_state = model::text(task, "state");
    let can_approve_state = matches!(task_state, "DRAFT" | "QUEUED");
    let parent_approved = model::flag(task, "parentApproved");
    let preview_open = state.approval_preview.is_some();
    let can_approve = clean && can_approve_state && parent_approved && !busy && !preview_open;
    let mut controls = col()
        .key("dashboard-editor-controls")
        .w_full()
        .min_w(0.0)
        .gap(6.0)
        .pt(6.0);
    if can_approve_state && !parent_approved {
        controls = controls.child(parent_phase_banner::<H>(s, p, task));
    }
    controls
        .child(
            row()
                .gap(6.0)
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-save",
                    "Save",
                    dirty,
                    dirty && !busy,
                    |s, tx| actions::save(s, tx),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-discard",
                    "Discard",
                    false,
                    dirty && !busy,
                    |s, tx| actions::discard(s, tx),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-approve",
                    "Approve…",
                    preview_open,
                    can_approve,
                    |s, tx| actions::preview(s, tx),
                )),
        )
        .child(status_line::<H>(s, p))
}

/// Editor section for the Task Detail pane.
pub fn task_editor<H: AgentDashboardHost + 'static>(
    s: &H,
    p: &Pal,
    project: &str,
    id: &str,
    task: &Value,
) -> Option<El> {
    let state = s.dashboard();
    let snapshot = state.snapshot.as_ref()?;
    if !editable(snapshot) {
        return None;
    }
    let editing_this = state
        .editor_target
        .as_ref()
        .is_some_and(|target| target.project == project && target.id == id);
    if editing_this {
        let mut section = col()
            .key("dashboard-editor-section")
            .w_full()
            .min_w(0.0)
            .gap(4.0)
            .child(ui::section_title(p, "Edit instructions"));
        if let Some(panel) = preview_panel::<H>(s, p) {
            section = section.child(panel);
        }
        return Some(
            section
                .child(editor_field::<H>(s, p))
                .child(editor_controls::<H>(s, p, task)),
        );
    }
    if state.dirty_editor && state.editor_target.is_some() {
        return Some(
            col()
                .key("dashboard-editor-section")
                .w_full()
                .min_w(0.0)
                .gap(4.0)
                .child(ui::section_title(p, "Edit instructions"))
                .child(dirty_elsewhere::<H>(s, p)),
        );
    }
    None
}
