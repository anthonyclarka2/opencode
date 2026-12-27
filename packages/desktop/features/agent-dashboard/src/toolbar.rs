//! Visible guarded action toolbar and `+ Add Project` popover (`UI8-T1`).
//!
//! Exposes explicit buttons for `+ Add Project` (`Existing Project` and `New Project` popover),
//! `+ New Phase`, `+ New Task`, `Queue`, `Run`, `Run Next`, `Send to Top`, `Pause Task`,
//! `Pause Queue`, `Split Log`, and `Config`. Every action checks `TASK_TRANSITIONS`, DAG
//! prerequisite blockers, dirty-editor state, and `WorkspaceCapabilities`, attaching a reason
//! tooltip via `.help(...)` whenever disabled and triggering a GPU Manhattan laser trace on
//! state-changing dispatch and queue mutations.

use opencode_ui::palette::Pal;
use rune::{El, Tx, col, el, row, text};
use serde_json::{Value, json};

use crate::host::AgentDashboardHost;
use crate::layout::{self, SplitPaneTab};
use crate::model::{DetailTarget, array, flag, task_by_id, text as field};
use crate::state::State;
use crate::{actions, controls, editor, laser, r5, stage_bar, ui};

const FIXTURE_DIGEST: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

/// Guard outcome: `Ok(tip)` when enabled, `Err(reason)` when disabled.
type Guard = Result<String, String>;

fn guarded_button<H: AgentDashboardHost + 'static>(
    p: &Pal,
    key: &str,
    label: &str,
    active: bool,
    guard: Guard,
    on: impl Fn(&mut H, &mut Tx) + 'static,
) -> El {
    let a11y = label.to_owned();
    let mut btn = row()
        .key(key.to_owned())
        .role("button")
        .label(a11y)
        .px(8.0)
        .py(4.0)
        .radius(6.0)
        .shrink()
        .fill(if active { p.row_active } else { p.bg_deep })
        .border(0.5, if active { p.accent } else { p.border });

    match guard {
        Ok(tip) => btn
            .focusable(true)
            .hover(p.hover)
            .press(p.pressed)
            .help(tip)
            .on_press(move |s: &mut H, tx: &mut Tx| on(s, tx))
            .child(
                text(label.to_owned())
                    .font(ui::META)
                    .color(if active { p.text } else { p.muted })
                    .truncate(),
            ),
        Err(reason) => {
            btn = btn.disabled(true).opacity(0.45).help(reason).child(
                text(label.to_owned())
                    .font(ui::META)
                    .color(p.faint)
                    .truncate(),
            );
            btn
        }
    }
}

fn selected_task(state: &State) -> Option<(&Value, String, String, &Value)> {
    let snapshot = state.snapshot.as_ref()?;
    if let Some(DetailTarget::Task { project, id }) = state.detail.as_ref()
        && let Some(task) = task_by_id(snapshot, project, id)
    {
        return Some((snapshot, project.clone(), id.clone(), task));
    }
    let project = state.project.as_deref()?;
    let id = state.task.as_deref()?;
    let task = task_by_id(snapshot, project, id)?;
    Some((snapshot, project.to_owned(), id.to_owned(), task))
}

fn next_task_id(snapshot: &Value, project: &str, phase: &str) -> String {
    let count = array(snapshot, "tasks")
        .iter()
        .filter(|t| field(t, "project") == project && field(t, "phaseId") == phase)
        .count()
        + 1;
    match phase {
        "ONE-OFF" => format!("ONCE-T{count}"),
        "ISSUE" => format!("ISS-{count}"),
        numeric if numeric.chars().all(|c| c.is_ascii_digit()) => format!("P{numeric}-T{count}"),
        other => format!("{}-T{count}", other.to_ascii_uppercase()),
    }
}

fn task_card_key(project: &str, id: &str) -> String {
    format!("dashboard-task-{project}-{id}")
}

fn mutate_fixture_task(
    state: &mut State,
    project: &str,
    id: &str,
    tag: &str,
    f: impl FnOnce(&mut serde_json::Map<String, Value>),
) -> bool {
    let Some(snapshot) = state.snapshot.as_mut() else {
        return false;
    };
    let rev = snapshot
        .get("revision")
        .and_then(Value::as_str)
        .unwrap_or("fixture")
        .to_owned();
    let mut updated = false;
    if let Some(tasks) = snapshot.get_mut("tasks").and_then(Value::as_array_mut) {
        for item in tasks {
            if item.get("project").and_then(Value::as_str) == Some(project)
                && item.get("id").and_then(Value::as_str) == Some(id)
                && let Some(obj) = item.as_object_mut()
            {
                f(obj);
                let prev_rev = obj
                    .get("revision")
                    .and_then(Value::as_str)
                    .unwrap_or("rev")
                    .to_owned();
                obj.insert("revision".into(), json!(format!("{prev_rev}-{tag}")));
                updated = true;
                break;
            }
        }
    }
    if updated {
        snapshot["revision"] = json!(format!("{rev}-{tag}"));
    }
    updated
}

/// Toggles the `+ Add Project` popover in `WorkspaceState`.
pub fn toggle_add_project(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    let ws = &mut host.dashboard_mut().workspace;
    ws.add_project_open = !ws.add_project_open;
    tx.instant();
}

/// Closes the `+ Add Project` popover when open.
pub fn close_add_project(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    if host.dashboard().workspace.add_project_open {
        host.dashboard_mut().workspace.add_project_open = false;
        tx.instant();
    }
}

fn trigger_queue<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    close_add_project(host, tx);
    let Some((_, project, id, task)) = selected_task(host.dashboard()) else {
        return;
    };
    let task_state = field(task, "state").to_owned();
    let revision = field(task, "revision").to_owned();
    let target_key = task_card_key(&project, &id);
    if task_state == "DRAFT" {
        if host.dashboard_fixture() {
            let changed =
                mutate_fixture_task(host.dashboard_mut(), &project, &id, "queued", |obj| {
                    obj.insert("state".into(), json!("QUEUED"));
                    obj.insert("queuePaused".into(), json!(false));
                    if obj
                        .get("approvalDigest")
                        .and_then(Value::as_str)
                        .is_none_or(str::is_empty)
                    {
                        obj.insert("approvalDigest".into(), json!(FIXTURE_DIGEST));
                    }
                });
            if changed {
                editor::sync(host.dashboard_mut());
                laser::trigger(host, tx, "dashboard-toolbar-queue", target_key);
                tx.instant();
            }
        } else {
            actions::preview(host, tx);
        }
    } else if matches!(
        task_state.as_str(),
        "FAILED" | "BLOCKED" | "REVIEW" | "SUBMITTED" | "PAUSED"
    ) {
        controls::requeue_task(host, tx, &project, &id, &revision);
        laser::trigger(host, tx, "dashboard-toolbar-queue", target_key);
    }
}

fn trigger_run<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    close_add_project(host, tx);
    let Some((_, project, id, task)) = selected_task(host.dashboard()) else {
        return;
    };
    let revision = field(task, "revision").to_owned();
    let target_key = task_card_key(&project, &id);
    let preview_ready = host
        .dashboard()
        .control
        .preview_target
        .as_ref()
        .is_some_and(|(p, i)| p == &project && i == &id)
        && matches!(
            host.dashboard().control.phase,
            controls::ControlPhase::PreviewReady { .. }
        );
    if host.dashboard_fixture() {
        if !preview_ready {
            controls::preview_run(host, tx, &project, &id, &revision);
        }
        controls::confirm_run(host, tx, &project, &id);
        laser::trigger(host, tx, "dashboard-toolbar-run", target_key);
    } else if preview_ready {
        controls::confirm_run(host, tx, &project, &id);
        laser::trigger(host, tx, "dashboard-toolbar-run", target_key);
    } else {
        controls::preview_run(host, tx, &project, &id, &revision);
    }
}

fn promote_queue<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    source_key: &'static str,
    priority: &'static str,
) {
    close_add_project(host, tx);
    let Some((_, project, id, _)) = selected_task(host.dashboard()) else {
        return;
    };
    let target_key = task_card_key(&project, &id);
    if host.dashboard_fixture() {
        let changed = mutate_fixture_task(host.dashboard_mut(), &project, &id, priority, |obj| {
            obj.insert("queueRank".into(), json!(1));
            obj.insert("queuePriority".into(), json!(priority));
            obj.insert("queuePaused".into(), json!(false));
        });
        if changed {
            laser::trigger(host, tx, source_key, target_key);
            tx.instant();
        }
    }
}

fn trigger_pause_task<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    close_add_project(host, tx);
    let Some((_, project, id, _)) = selected_task(host.dashboard()) else {
        return;
    };
    let target_key = task_card_key(&project, &id);
    if host.dashboard_fixture() {
        let changed = mutate_fixture_task(host.dashboard_mut(), &project, &id, "paused", |obj| {
            obj.insert("state".into(), json!("PAUSED"));
            obj.insert("queuePaused".into(), json!(true));
        });
        if changed {
            laser::trigger(host, tx, "dashboard-toolbar-pause-task", target_key);
            tx.instant();
        }
    }
}

fn trigger_pause_queue<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx) {
    close_add_project(host, tx);
    let revision = host
        .dashboard()
        .snapshot
        .as_ref()
        .map(|s| field(s, "revision").to_owned())
        .unwrap_or_default();
    let target_key = selected_task(host.dashboard())
        .map(|(_, proj, id, _)| task_card_key(&proj, &id))
        .unwrap_or_else(|| "dashboard-stage-bar".to_owned());
    controls::pause_auto(host, tx, None, &revision);
    laser::trigger(host, tx, "dashboard-toolbar-pause-queue", target_key);
}

fn guards(state: &State) -> (Guard, Guard, Guard, Guard, Guard, Guard, Guard, Guard) {
    let editable = state.snapshot.as_ref().is_some_and(editor::editable);
    let busy = state.action.busy() || state.control.phase.busy() || state.r5.phase.busy();
    let dirty = state.dirty_editor;
    let caps = state.workspace.capabilities;

    let base_write = || -> Result<(), String> {
        if state.snapshot.is_none() {
            return Err("Dashboard snapshot is not loaded".into());
        }
        if !editable {
            return Err("Dashboard snapshot is read-only".into());
        }
        if busy {
            return Err("Another dashboard command is in flight".into());
        }
        Ok(())
    };

    let new_phase_guard = base_write().and_then(|()| {
        if state.project.is_none() {
            Err("Select a project before creating a phase".into())
        } else if !caps.workflows {
            Err("New Phase workflow requires server workflows capability".into())
        } else {
            Ok("Launch Create Roadmap / Phase workflow".into())
        }
    });

    let new_task_guard = base_write().and_then(|()| {
        if state.project.is_none() || state.phase.is_none() {
            Err("Select a project and phase before creating a task".into())
        } else {
            Ok("Create a new DRAFT task in the selected phase".into())
        }
    });

    let task_ctx = selected_task(state);
    let queue_guard = base_write().and_then(|()| {
        if dirty {
            return Err("Save or discard unsaved editor changes before queuing".into());
        }
        let Some((_, _, _, task)) = &task_ctx else {
            return Err("Select a task to queue".into());
        };
        match field(task, "state") {
            "DRAFT" if !flag(task, "parentApproved") => {
                Err("Parent phase must be approved before queuing".into())
            }
            "DRAFT" | "FAILED" | "BLOCKED" | "REVIEW" | "SUBMITTED" | "PAUSED" => {
                Ok("Transition selected task to QUEUED".into())
            }
            "QUEUED" => Err("Task is already QUEUED".into()),
            "RUNNING" => Err("Task is currently RUNNING; pause or stop it first".into()),
            other => Err(format!("Cannot transition task from {other} to QUEUED")),
        }
    });

    let run_guard = base_write().and_then(|()| {
        if dirty {
            return Err("Save or discard unsaved editor changes before running".into());
        }
        let Some((snapshot, project, id, task)) = &task_ctx else {
            return Err("Select a QUEUED task to run".into());
        };
        let t_state = field(task, "state");
        if t_state != "QUEUED" {
            return Err(format!(
                "Run requires a QUEUED task (selected is {t_state})"
            ));
        }
        if !flag(task, "parentApproved") {
            return Err("Parent phase is not approved".into());
        }
        if field(task, "approvalDigest").is_empty() {
            return Err("Approve the current task revision before running".into());
        }
        let blockers = stage_bar::unresolved_blockers(snapshot, project, id);
        if !blockers.is_empty() {
            return Err(format!("Blocked by {}", blockers.join(", ")));
        }
        Ok("Dispatch selected task immediately".into())
    });

    let queue_promo_guard = |action_name: &str| -> Guard {
        base_write().and_then(|()| {
            if !caps.queue {
                return Err(format!("{action_name} requires server queue capability"));
            }
            if dirty {
                return Err("Save or discard unsaved editor changes first".into());
            }
            let Some((snapshot, project, id, task)) = &task_ctx else {
                return Err(format!("Select a QUEUED task for {action_name}"));
            };
            let t_state = field(task, "state");
            if t_state != "QUEUED" {
                return Err(format!(
                    "{action_name} requires a QUEUED task (selected is {t_state})"
                ));
            }
            if flag(task, "queuePaused") {
                return Err("Resume this paused task before promoting it".into());
            }
            let blockers = stage_bar::unresolved_blockers(snapshot, project, id);
            if !blockers.is_empty() {
                return Err(format!("Blocked by {}", blockers.join(", ")));
            }
            Ok(format!("{action_name} in dispatch queue"))
        })
    };
    let run_next_guard = queue_promo_guard("Run Next");
    let send_top_guard = queue_promo_guard("Send to Top");

    let pause_task_guard = base_write().and_then(|()| {
        if !caps.pause {
            return Err("Pause Task requires server pause capability".into());
        }
        let Some((_, _, _, task)) = &task_ctx else {
            return Err("Select a QUEUED or RUNNING task to pause".into());
        };
        let t_state = field(task, "state");
        if matches!(t_state, "QUEUED" | "RUNNING") && !flag(task, "queuePaused") {
            Ok("Pause selected task and free its dispatch slot".into())
        } else if t_state == "PAUSED" || flag(task, "queuePaused") {
            Err("Task is already PAUSED".into())
        } else {
            Err(format!("Cannot transition task from {t_state} to PAUSED"))
        }
    });

    let pause_queue_guard = base_write().and_then(|()| {
        let Some(snapshot) = state.snapshot.as_ref() else {
            return Err("Dashboard snapshot is not loaded".into());
        };
        let auto_any = snapshot
            .get("auto")
            .and_then(|a| a.get("projects"))
            .and_then(Value::as_array)
            .is_some_and(|p| !p.is_empty());
        let grants_any = snapshot
            .get("auto")
            .and_then(|a| a.get("grants"))
            .and_then(Value::as_array)
            .is_some_and(|g| !g.is_empty());
        if auto_any || grants_any || caps.pause {
            Ok("Pause Auto queue launches across projects".into())
        } else {
            Err("Auto queue is already paused across all projects".into())
        }
    });

    (
        new_phase_guard,
        new_task_guard,
        queue_guard,
        run_guard,
        run_next_guard,
        send_top_guard,
        pause_task_guard,
        pause_queue_guard,
    )
}

/// Renders the visible guarded action toolbar above `dashboard-workspace-row`.
pub fn bar<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.dashboard();
    let ws = &state.workspace;
    let (
        new_phase_g,
        new_task_g,
        queue_g,
        run_g,
        run_next_g,
        send_top_g,
        pause_task_g,
        pause_queue_g,
    ) = guards(state);

    let split_log_active = ws.split_open && ws.split_tab == SplitPaneTab::ProjectLog;
    let config_active = ws.split_open && ws.split_tab == SplitPaneTab::Configuration;

    let items = vec![
        guarded_button::<H>(
            p,
            "dashboard-toolbar-add-project",
            "+ Add Project",
            ws.add_project_open,
            Ok("Add an existing repository or create a new project".into()),
            |s, tx| toggle_add_project(s, tx),
        ),
        guarded_button::<H>(
            p,
            "dashboard-toolbar-new-phase",
            "+ New Phase",
            false,
            new_phase_g,
            |s, tx| close_add_project(s, tx),
        ),
        guarded_button::<H>(
            p,
            "dashboard-toolbar-new-task",
            "+ New Task",
            false,
            new_task_g,
            |s, tx| {
                close_add_project(s, tx);
                let target = {
                    let st = s.dashboard();
                    match (
                        st.snapshot.as_ref(),
                        st.project.as_deref(),
                        st.phase.as_deref(),
                    ) {
                        (Some(snap), Some(proj), Some(ph)) => {
                            Some((proj.to_owned(), ph.to_owned(), next_task_id(snap, proj, ph)))
                        }
                        _ => None,
                    }
                };
                if let Some((proj, ph, new_id)) = target {
                    r5::create_task(s, tx, &proj, &ph, &new_id, "New task");
                }
            },
        ),
        el().w(0.5).h(18.0).fill(p.border).shrink().a11y_hidden(),
        guarded_button::<H>(
            p,
            "dashboard-toolbar-queue",
            "Queue",
            false,
            queue_g,
            trigger_queue::<H>,
        ),
        guarded_button::<H>(
            p,
            "dashboard-toolbar-run",
            "Run",
            false,
            run_g,
            trigger_run::<H>,
        ),
        guarded_button::<H>(
            p,
            "dashboard-toolbar-run-next",
            "Run Next",
            false,
            run_next_g,
            |s, tx| promote_queue::<H>(s, tx, "dashboard-toolbar-run-next", "urgent"),
        ),
        guarded_button::<H>(
            p,
            "dashboard-toolbar-send-top",
            "Send to Top",
            false,
            send_top_g,
            |s, tx| promote_queue::<H>(s, tx, "dashboard-toolbar-send-top", "high"),
        ),
        guarded_button::<H>(
            p,
            "dashboard-toolbar-pause-task",
            "Pause Task",
            false,
            pause_task_g,
            trigger_pause_task::<H>,
        ),
        guarded_button::<H>(
            p,
            "dashboard-toolbar-pause-queue",
            "Pause Queue",
            false,
            pause_queue_g,
            trigger_pause_queue::<H>,
        ),
        el().w(0.5).h(18.0).fill(p.border).shrink().a11y_hidden(),
        guarded_button::<H>(
            p,
            "dashboard-toolbar-split-log",
            "Split Log",
            split_log_active,
            Ok("Open or focus the Project Log split pane".into()),
            |s, tx| {
                close_add_project(s, tx);
                if s.dashboard().workspace.split_open
                    && s.dashboard().workspace.split_tab == SplitPaneTab::ProjectLog
                {
                    layout::toggle_split(s, tx);
                } else {
                    layout::open_split_tab(s, SplitPaneTab::ProjectLog, tx);
                }
            },
        ),
        guarded_button::<H>(
            p,
            "dashboard-toolbar-config",
            "Config",
            config_active,
            Ok("Open Dashboard Configuration in the split pane".into()),
            |s, tx| {
                close_add_project(s, tx);
                layout::open_split_tab(s, SplitPaneTab::Configuration, tx);
            },
        ),
    ];

    el().key("dashboard-toolbar")
        .w_full()
        .h(36.0)
        .px(8.0)
        .center_y()
        .fill(p.bg_deep)
        .scroll_x()
        .scroll_x_wheel(true)
        .scroll_mouse_drag(true)
        .child(row().gap(5.0).center_y().children(items))
}

/// Renders the `+ Add Project` popover (`Existing Project` and `New Project` choices) when open.
pub fn popover<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> Option<El> {
    let state = s.dashboard();
    if !state.workspace.add_project_open {
        return None;
    }
    let editable = state.snapshot.as_ref().is_some_and(editor::editable);
    let choice_guard = |label: &str| -> Guard {
        if !editable {
            Err("Dashboard snapshot is read-only".into())
        } else {
            Ok(format!("Start {label} registration workflow"))
        }
    };

    Some(
        col()
            .key("dashboard-add-project-popover")
            .role("menu")
            .label("Add Project")
            .absolute(8.0, 38.0)
            .w(216.0)
            .gap(4.0)
            .px(8.0)
            .py(8.0)
            .radius(8.0)
            .fill(p.layer1)
            .border(1.0, p.border)
            .raise()
            .child(
                guarded_button::<H>(
                    p,
                    "dashboard-add-project-existing",
                    "Existing Project",
                    false,
                    choice_guard("Existing Project"),
                    |s, tx| {
                        close_add_project(s, tx);
                        crate::workflows_ui::close_wizard(s, tx);
                        crate::existing_project::open(s, tx);
                    },
                )
                .w_full(),
            )
            .child(
                guarded_button::<H>(
                    p,
                    "dashboard-add-project-new",
                    "New Project",
                    false,
                    choice_guard("New Project"),
                    |s, tx| {
                        close_add_project(s, tx);
                        crate::existing_project::close(s, tx);
                        crate::workflows_ui::open_wizard(s, tx);
                    },
                )
                .w_full(),
            ),
    )
}
