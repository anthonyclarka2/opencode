//! Dedicated dialog for registering an existing local repository (`agent-dashboard.addExistingProject`).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use opencode_kit::client::DashboardCommandError;
use opencode_ui::palette::Pal;
use rune::{El, Key, TextEdit, Tx, col, el, row, text};
use serde_json::{Value, json};

use crate::host::AgentDashboardHost;
use crate::{editor, model, ui};

const PATH_INPUT_KEY: &str = "dashboard-existing-path-input";
const NAME_INPUT_KEY: &str = "dashboard-existing-name-input";
const BASE_INPUT_KEY: &str = "dashboard-existing-base-input";

/// Explicit dialog lifecycle state stored in `WorkspaceState`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ExistingProjectPhase {
    #[default]
    Closed,
    Editing {
        error: Option<String>,
    },
    Submitting {
        request_id: u64,
        name: String,
    },
}

/// Asynchronous result pushed from the `addExistingProject` RPC task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExistingProjectOutcome {
    pub request_id: u64,
    pub name: String,
    pub result: Result<Value, String>,
}

/// Per-window state for the Add Existing Project dialog.
#[derive(Clone, Debug)]
pub struct ExistingProjectState {
    pub phase: ExistingProjectPhase,
    pub path: TextEdit,
    pub name: TextEdit,
    pub name_auto: bool,
    pub base: TextEdit,
    pub forge: Option<&'static str>,
    pub seq: u64,
    pub results: Arc<Mutex<Vec<ExistingProjectOutcome>>>,
}

impl Default for ExistingProjectState {
    fn default() -> Self {
        Self {
            phase: ExistingProjectPhase::Closed,
            path: single_line(""),
            name: single_line(""),
            name_auto: true,
            base: single_line("main"),
            forge: None,
            seq: 0,
            results: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

/// Events accepted by [`step`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExistingProjectEvent {
    Open,
    Close,
    PathPicked(String),
    PathEdited,
    NameEdited,
    BaseEdited,
    SetForge(Option<&'static str>),
    PickerError(String),
    SubmitStarted {
        request_id: u64,
        name: String,
    },
    SubmitDone {
        request_id: u64,
        result: Result<Value, String>,
    },
}

/// Effects returned by [`step`] for the caller to execute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExistingProjectEffect {
    None,
    Redraw,
    FocusPath,
    Added { name: String },
}

fn single_line(value: &str) -> TextEdit {
    TextEdit::new(value).with_return_inserts_newline(false)
}

/// Extracts a default project name from a repository path string.
pub fn derive_project_name(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches(['/', '\\']);
    let Some(segment) = trimmed.rsplit(['/', '\\']).find(|part| !part.is_empty()) else {
        return String::new();
    };
    if matches!(segment, "." | ".." | "~") {
        String::new()
    } else {
        segment.to_owned()
    }
}

fn clear_error(phase: &mut ExistingProjectPhase) {
    if let ExistingProjectPhase::Editing { error } = phase {
        *error = None;
    }
}

fn reset_form(state: &mut ExistingProjectState) {
    state.path = single_line("");
    state.name = single_line("");
    state.name_auto = true;
    state.base = single_line("main");
    state.forge = None;
}

/// Pure state transition function for the Add Existing Project dialog.
pub fn step(
    state: &mut ExistingProjectState,
    event: ExistingProjectEvent,
) -> ExistingProjectEffect {
    match event {
        ExistingProjectEvent::Open => {
            reset_form(state);
            state.phase = ExistingProjectPhase::Editing { error: None };
            ExistingProjectEffect::FocusPath
        }
        ExistingProjectEvent::Close => {
            state.phase = ExistingProjectPhase::Closed;
            ExistingProjectEffect::Redraw
        }
        ExistingProjectEvent::PathPicked(picked) => {
            state.path = single_line(&picked);
            if state.name_auto {
                state.name = single_line(&derive_project_name(&picked));
            }
            clear_error(&mut state.phase);
            ExistingProjectEffect::Redraw
        }
        ExistingProjectEvent::PathEdited => {
            if state.name_auto {
                let derived = derive_project_name(&state.path.text);
                state.name = single_line(&derived);
            }
            clear_error(&mut state.phase);
            ExistingProjectEffect::Redraw
        }
        ExistingProjectEvent::NameEdited => {
            state.name_auto = state.name.text.trim().is_empty();
            clear_error(&mut state.phase);
            ExistingProjectEffect::Redraw
        }
        ExistingProjectEvent::BaseEdited => {
            clear_error(&mut state.phase);
            ExistingProjectEffect::Redraw
        }
        ExistingProjectEvent::SetForge(forge) => {
            state.forge = forge;
            clear_error(&mut state.phase);
            ExistingProjectEffect::Redraw
        }
        ExistingProjectEvent::PickerError(message) => {
            if let ExistingProjectPhase::Editing { error } = &mut state.phase {
                *error = Some(message);
                ExistingProjectEffect::Redraw
            } else {
                ExistingProjectEffect::None
            }
        }
        ExistingProjectEvent::SubmitStarted { request_id, name } => {
            state.phase = ExistingProjectPhase::Submitting { request_id, name };
            ExistingProjectEffect::Redraw
        }
        ExistingProjectEvent::SubmitDone { request_id, result } => {
            let name = match &state.phase {
                ExistingProjectPhase::Submitting {
                    request_id: active,
                    name,
                } if *active == request_id => name.clone(),
                _ => return ExistingProjectEffect::None,
            };
            match result {
                Ok(_) => {
                    reset_form(state);
                    state.phase = ExistingProjectPhase::Closed;
                    ExistingProjectEffect::Added { name }
                }
                Err(message) => {
                    state.phase = ExistingProjectPhase::Editing {
                        error: Some(message),
                    };
                    ExistingProjectEffect::Redraw
                }
            }
        }
    }
}

/// Returns `true` when the Add Existing Project dialog is currently open.
pub fn is_open(state: &crate::State) -> bool {
    !matches!(
        state.workspace.existing_project.phase,
        ExistingProjectPhase::Closed
    )
}

fn is_busy(state: &ExistingProjectState) -> bool {
    matches!(state.phase, ExistingProjectPhase::Submitting { .. })
}

fn apply_effect(host: &mut dyn AgentDashboardHost, effect: ExistingProjectEffect, tx: &mut Tx) {
    match effect {
        ExistingProjectEffect::None => {}
        ExistingProjectEffect::Redraw => tx.instant(),
        ExistingProjectEffect::FocusPath => {
            tx.focus(PATH_INPUT_KEY, true);
            tx.instant();
        }
        ExistingProjectEffect::Added { name } => {
            let state = host.dashboard_mut();
            state.project = Some(name.clone());
            state.phase = None;
            state.task = None;
            state.detail = None;
            crate::state::normalize_selection(state);
            editor::request_reload(state);
            host.toast_succeed(
                "Project added".into(),
                format!("Registered '{name}' in projects.org"),
            );
            tx.instant();
        }
    }
}

/// Opens the Add Existing Project dialog and closes the New Project wizard.
pub fn open(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    host.dashboard_mut().workspace.workflows_ui.open = false;
    let effect = step(
        &mut host.dashboard_mut().workspace.existing_project,
        ExistingProjectEvent::Open,
    );
    apply_effect(host, effect, tx);
}

/// Closes the Add Existing Project dialog.
pub fn close(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    let effect = step(
        &mut host.dashboard_mut().workspace.existing_project,
        ExistingProjectEvent::Close,
    );
    apply_effect(host, effect, tx);
}

fn picker_start_dir(host: &dyn AgentDashboardHost) -> Option<PathBuf> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let typed = host.dashboard().workspace.existing_project.path.text.trim();
        if !typed.is_empty() {
            let candidate = PathBuf::from(typed);
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
        if let Some(dir) = host.dashboard_directory() {
            let candidate = PathBuf::from(dir);
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    let _ = host;
    None
}

/// Opens the native folder picker and fills the repository path on selection.
pub fn browse<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    if is_busy(&host.dashboard().workspace.existing_project) {
        return;
    }
    let options = rune::FileDialogOptions {
        title: "Choose existing project folder".into(),
        directory: picker_start_dir(host),
        ..Default::default()
    };
    tx.open_folder(options, move |s: &mut H, result, tx| {
        let event = match result {
            Ok(Some(path)) => ExistingProjectEvent::PathPicked(path.to_string_lossy().into_owned()),
            Ok(None) => return,
            Err(error) => ExistingProjectEvent::PickerError(error.to_string()),
        };
        let effect = step(&mut s.dashboard_mut().workspace.existing_project, event);
        apply_effect(s, effect, tx);
    });
}

fn command_failure(error: DashboardCommandError) -> String {
    match error {
        DashboardCommandError::Unavailable => {
            "The Agent Dashboard server plugin is unavailable or read-only.".into()
        }
        DashboardCommandError::Rejected(message) | DashboardCommandError::Other(message) => message,
    }
}

fn name_exists(snapshot: Option<&Value>, candidate: &str) -> bool {
    snapshot.is_some_and(|snap| model::project_names(snap).iter().any(|p| p == candidate))
}

fn fail_editing(host: &mut dyn AgentDashboardHost, message: impl Into<String>, tx: &mut Tx) {
    let ep = &mut host.dashboard_mut().workspace.existing_project;
    if matches!(ep.phase, ExistingProjectPhase::Editing { .. }) {
        ep.phase = ExistingProjectPhase::Editing {
            error: Some(message.into()),
        };
        tx.instant();
    }
}

/// Validates input and calls `agent-dashboard.addExistingProject` (or updates the fixture snapshot).
pub fn submit<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    let (repo_path, name, base, forge, snapshot_editable, duplicate, seq, cell_id) = {
        let state = host.dashboard();
        let ep = &state.workspace.existing_project;
        if !matches!(ep.phase, ExistingProjectPhase::Editing { .. }) {
            return;
        }
        let repo_path = ep.path.text.trim().to_owned();
        let name = ep.name.text.trim().to_owned();
        let base = ep.base.text.trim().to_owned();
        let editable = state.snapshot.as_ref().is_some_and(editor::editable);
        let duplicate = !name.is_empty() && name_exists(state.snapshot.as_ref(), &name);
        (
            repo_path,
            name,
            base,
            ep.forge,
            editable,
            duplicate,
            ep.seq.wrapping_add(1),
            host.dashboard_cell_id(),
        )
    };
    if !snapshot_editable {
        fail_editing(host, "Dashboard snapshot is read-only.", tx);
        return;
    }
    if repo_path.is_empty() || repo_path.contains(['\r', '\n']) {
        fail_editing(host, "Enter a valid repository directory path.", tx);
        return;
    }
    if name.is_empty() || name.contains(['\r', '\n']) {
        fail_editing(host, "Enter a valid project name.", tx);
        return;
    }
    if base.contains(['\r', '\n']) {
        fail_editing(host, "Base branch must be a single line.", tx);
        return;
    }
    if duplicate {
        fail_editing(host, format!("Project '{name}' already exists."), tx);
        return;
    }

    host.dashboard_mut().workspace.existing_project.seq = seq;
    let start_effect = step(
        &mut host.dashboard_mut().workspace.existing_project,
        ExistingProjectEvent::SubmitStarted {
            request_id: seq,
            name: name.clone(),
        },
    );
    apply_effect(host, start_effect, tx);

    if host.dashboard_fixture() {
        let base_value = if base.is_empty() { "main" } else { base.as_str() };
        let mut entry = json!({
            "name": name,
            "path": repo_path,
            "base": base_value,
            "available": true,
        });
        if let (Some(map), Some(f)) = (entry.as_object_mut(), forge) {
            map.insert("forge".into(), json!(f));
        }
        let state = host.dashboard_mut();
        if let Some(snapshot) = state.snapshot.as_mut() {
            let rev = model::text(snapshot, "revision").to_owned();
            if let Some(projects) = snapshot.get_mut("projects").and_then(Value::as_array_mut) {
                projects.push(entry);
            }
            snapshot["revision"] = json!(format!("{rev}-add-existing-{seq}"));
        }
        let done = step(
            &mut state.workspace.existing_project,
            ExistingProjectEvent::SubmitDone {
                request_id: seq,
                result: Ok(json!({ "requestId": format!("fixture-add-existing-{seq}") })),
            },
        );
        apply_effect(host, done, tx);
        return;
    }

    let (Some(server), Some(directory)) = (host.dashboard_server(), host.dashboard_directory())
    else {
        let done = step(
            &mut host.dashboard_mut().workspace.existing_project,
            ExistingProjectEvent::SubmitDone {
                request_id: seq,
                result: Err("The Agent Dashboard server plugin is unavailable.".into()),
            },
        );
        apply_effect(host, done, tx);
        return;
    };

    // Match `AddExistingProjectInput` strictly (`onExcessProperty: "error"` on the server).
    let mut payload = json!({
        "requestId": format!("rune-dash-{cell_id}-add-existing-{seq}"),
        "name": name,
        "path": repo_path,
        "confirmed": true,
    });
    if let Some(map) = payload.as_object_mut() {
        if !base.is_empty() {
            map.insert("base".into(), json!(base));
        }
        if let Some(f) = forge {
            map.insert("forge".into(), json!(f));
        }
    }

    let waker = host.dashboard_waker();
    let results = Arc::clone(&host.dashboard_untracked().workspace.existing_project.results);
    let spawned = opencode_kit::async_task::spawn_async(
        "agent-dashboard-add-existing",
        async move {
            let result = server
                .agent_dashboard_add_existing_project(&directory, payload)
                .await
                .map_err(command_failure);
            let guard = results.lock();
            if let Ok(mut queue) = guard {
                queue.push(ExistingProjectOutcome {
                    request_id: seq,
                    name,
                    result,
                });
            }
            if let Some(wake) = waker {
                wake();
            }
        },
    );
    if spawned.is_err() {
        let done = step(
            &mut host.dashboard_mut().workspace.existing_project,
            ExistingProjectEvent::SubmitDone {
                request_id: seq,
                result: Err("Could not start the addExistingProject task.".into()),
            },
        );
        apply_effect(host, done, tx);
    }
}

/// Drains background `addExistingProject` outcomes.
pub fn poll(host: &mut dyn AgentDashboardHost, tx: &mut Tx) -> bool {
    let results = Arc::clone(&host.dashboard_untracked().workspace.existing_project.results);
    let mut outcomes = Vec::new();
    {
        let guard = results.lock();
        if let Ok(mut queue) = guard {
            outcomes.append(&mut *queue);
        }
    }

    let mut changed = false;
    for outcome in outcomes {
        let effect = step(
            &mut host.dashboard_mut().workspace.existing_project,
            ExistingProjectEvent::SubmitDone {
                request_id: outcome.request_id,
                result: outcome.result,
            },
        );
        if effect != ExistingProjectEffect::None {
            apply_effect(host, effect, tx);
            changed = true;
        }
    }
    changed
}

struct FieldSpec {
    key: &'static str,
    label: &'static str,
    placeholder: &'static str,
}

fn input_box<H: AgentDashboardHost + 'static>(
    p: &Pal,
    spec: FieldSpec,
    edit: &TextEdit,
    read_only: bool,
    on_edit: impl for<'a> Fn(&'a mut H) -> &'a mut TextEdit + 'static,
    on_change: impl Fn(&mut H, &mut Tx) + 'static,
) -> El {
    let input = rune::text_input(edit, ui::BODY)
        .key(spec.key)
        .w_full()
        .min_w(0.0)
        .color(p.text)
        .placeholder(spec.placeholder, p.faint)
        .caret(p.text, p.selection)
        .selection_style(p.field_selection)
        .label_static(spec.label)
        .spellcheck(false)
        .read_only(read_only)
        .on_edit(on_edit)
        .on_input_change(on_change)
        .on_submit(|s: &mut H, tx: &mut Tx| submit(s, tx))
        .on_input_key(|s: &mut H, ev, tx: &mut Tx| {
            if matches!(&ev.key, Key::Escape) {
                close(s, tx);
                true
            } else {
                false
            }
        });
    el().w_full()
        .grow(1.0)
        .min_w(0.0)
        .px(8.0)
        .py(6.0)
        .radius(6.0)
        .fill(p.bg_deep)
        .border(0.5, p.border)
        .child(input)
}

/// Renders the Add Existing Project modal overlay when open.
pub fn overlay<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, panel_sz: [f32; 2]) -> Option<El> {
    let state = s.dashboard();
    let ep = &state.workspace.existing_project;
    if matches!(ep.phase, ExistingProjectPhase::Closed) {
        return None;
    }
    let busy = is_busy(ep);
    let editable = state.snapshot.as_ref().is_some_and(editor::editable);
    let trimmed_path = ep.path.text.trim();
    let trimmed_name = ep.name.text.trim();
    let duplicate = !trimmed_name.is_empty() && name_exists(state.snapshot.as_ref(), trimmed_name);
    let can_submit = !busy && editable && !trimmed_path.is_empty() && !trimmed_name.is_empty() && !duplicate;
    let error_msg = match &ep.phase {
        ExistingProjectPhase::Editing { error } => error.as_deref(),
        _ => None,
    };

    let modal_w = (panel_sz[0] - 48.0).clamp(320.0, 520.0);
    let left = ((panel_sz[0] - modal_w) * 0.5).max(12.0);

    let forge_buttons = [(None, "Auto"), (Some("gh"), "GitHub (gh)"), (Some("tg"), "Tangled (tg)")]
        .into_iter()
        .map(|(value, label)| {
            let slug = value.unwrap_or("auto");
            ui::action_button::<H>(
                p,
                format!("dashboard-existing-forge-{slug}"),
                label,
                ep.forge == value,
                !busy,
                move |s, tx| {
                    let effect = step(
                        &mut s.dashboard_mut().workspace.existing_project,
                        ExistingProjectEvent::SetForge(value),
                    );
                    apply_effect(s, effect, tx);
                },
            )
        });

    let mut card = col()
        .key("dashboard-existing-project-dialog")
        .role("dialog")
        .label("Add Existing Project")
        .absolute(left, 44.0)
        .w(modal_w)
        .max_h((panel_sz[1] - 80.0).max(260.0))
        .gap(10.0)
        .px(14.0)
        .py(12.0)
        .radius(10.0)
        .fill(p.layer1)
        .border(1.0, p.accent)
        .raise()
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    text("Add Existing Project".to_owned())
                        .font(ui::TITLE)
                        .color(p.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(ui::button::<H>(
                    p,
                    "dashboard-existing-close",
                    "Close",
                    false,
                    |s, tx| close(s, tx),
                )),
        )
        .child(
            text("Register an existing local repository in projects.org.".to_owned())
                .font(ui::META)
                .color(p.muted)
                .wrap_anywhere(),
        )
        .child(ui::divider(p))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(text("Repository path".to_owned()).font(ui::META).color(p.muted))
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .center_y()
                        .child(input_box::<H>(
                            p,
                            FieldSpec {
                                key: PATH_INPUT_KEY,
                                label: "Repository path",
                                placeholder: "/path/to/repo or ~/Projects/my-repo",
                            },
                            &ep.path,
                            busy,
                            |s| &mut s.dashboard_mut().workspace.existing_project.path,
                            |s, tx| {
                                let effect = step(
                                    &mut s.dashboard_mut().workspace.existing_project,
                                    ExistingProjectEvent::PathEdited,
                                );
                                apply_effect(s, effect, tx);
                            },
                        ))
                        .child(ui::action_button::<H>(
                            p,
                            "dashboard-existing-browse",
                            "Browse...",
                            false,
                            !busy,
                            |s, tx| browse(s, tx),
                        )),
                ),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(text("Project name".to_owned()).font(ui::META).color(p.muted))
                .child(input_box::<H>(
                    p,
                    FieldSpec {
                        key: NAME_INPUT_KEY,
                        label: "Project name",
                        placeholder: "my-project",
                    },
                    &ep.name,
                    busy,
                    |s| &mut s.dashboard_mut().workspace.existing_project.name,
                    |s, tx| {
                        let effect = step(
                            &mut s.dashboard_mut().workspace.existing_project,
                            ExistingProjectEvent::NameEdited,
                        );
                        apply_effect(s, effect, tx);
                    },
                )),
        );

    if duplicate {
        card = card.child(
            text(format!("Project '{trimmed_name}' already exists in projects.org."))
                .font(ui::META)
                .color(p.warning)
                .wrap_anywhere(),
        );
    }

    card = card
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(text("Base branch".to_owned()).font(ui::META).color(p.muted))
                .child(input_box::<H>(
                    p,
                    FieldSpec {
                        key: BASE_INPUT_KEY,
                        label: "Base branch",
                        placeholder: "main",
                    },
                    &ep.base,
                    busy,
                    |s| &mut s.dashboard_mut().workspace.existing_project.base,
                    |s, tx| {
                        let effect = step(
                            &mut s.dashboard_mut().workspace.existing_project,
                            ExistingProjectEvent::BaseEdited,
                        );
                        apply_effect(s, effect, tx);
                    },
                )),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(text("Forge (optional)".to_owned()).font(ui::META).color(p.muted))
                .child(row().w_full().gap(4.0).center_y().children(forge_buttons)),
        );

    if let Some(message) = error_msg {
        card = card.child(
            text(message.to_owned())
                .font(ui::META)
                .color(p.danger)
                .wrap_anywhere(),
        );
    } else if !editable {
        card = card.child(
            text("Dashboard snapshot is read-only. Enable server-plugin writes to add a project.".to_owned())
                .font(ui::META)
                .color(p.warning)
                .wrap_anywhere(),
        );
    }

    card.child(ui::divider(p))
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(el().grow(1.0).min_w(0.0))
                .child(ui::button::<H>(
                    p,
                    "dashboard-existing-cancel",
                    "Cancel",
                    false,
                    |s, tx| close(s, tx),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-existing-submit",
                    if busy { "Adding..." } else { "Add Project" },
                    true,
                    can_submit,
                    |s, tx| submit(s, tx),
                )),
        )
        .into()
}
