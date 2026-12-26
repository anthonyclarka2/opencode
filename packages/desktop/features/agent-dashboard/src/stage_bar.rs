//! Lower full-width stage bar with lifecycle progression and dependency/branch pills (`UI8-T3`).
//!
//! Renders `DRAFT -> QUEUED -> RUNNING -> REVIEW -> SUBMITTED -> DONE` (plus `PAUSED`, `BLOCKED`,
//! `FAILED`, and `MERGED` status badges) directly below `dashboard-strip`'s shared horizontal
//! scrollbar and above `Agent Fleet`. Clickable blocker and sibling/branch pills navigate to
//! `Lens::Dag` or `SplitPaneTab::ProjectLog` while preserving any dirty task editor buffer.

use opencode_ui::palette::Pal;
use rune::{El, Tx, el, row, text};
use serde_json::Value;

use crate::host::AgentDashboardHost;
use crate::layout::{self, SplitPaneTab};
use crate::model::{DetailTarget, Lens, array, flag, task_by_id, text as field};
use crate::state::{Event, State, apply_effect, step};
use crate::ui;

const STAGES: [&str; 6] = ["DRAFT", "QUEUED", "RUNNING", "REVIEW", "SUBMITTED", "DONE"];

/// Returns sorted unresolved prerequisite task IDs blocking `task_id` in `project`.
pub fn unresolved_blockers(snapshot: &Value, project: &str, task_id: &str) -> Vec<String> {
    let mut blockers = Vec::new();
    if let Some(task) = task_by_id(snapshot, project, task_id) {
        for item in array(task, "blockedBy") {
            if let Some(dep) = item.as_str().filter(|s| !s.is_empty()) {
                let done =
                    task_by_id(snapshot, project, dep).is_some_and(|t| field(t, "state") == "DONE");
                if !done {
                    blockers.push(dep.to_owned());
                }
            }
        }
    }
    for graph in array(snapshot, "dags")
        .iter()
        .filter(|g| field(g, "project") == project)
    {
        for edge in array(graph, "edges") {
            let kind = field(edge, "kind");
            if !matches!(kind, "task" | "DEPENDS" | "depends") || field(edge, "to") != task_id {
                continue;
            }
            let from = field(edge, "from");
            if from.is_empty() {
                continue;
            }
            let source_done = array(graph, "nodes")
                .iter()
                .find(|node| field(node, "id") == from)
                .is_some_and(|node| field(node, "state") == "DONE")
                || task_by_id(snapshot, project, from).is_some_and(|t| field(t, "state") == "DONE");
            if !source_done {
                blockers.push(from.to_owned());
            }
        }
    }
    blockers.sort();
    blockers.dedup();
    blockers
}

/// Switches to `Lens::Dag` focused on `(project, node_id)` under the dirty-editor guard.
pub fn jump_to_dag_node(
    host: &mut dyn AgentDashboardHost,
    project: &str,
    node_id: &str,
    tx: &mut Tx,
) {
    let _ = step(host.dashboard_mut(), Event::SetLens(Lens::Dag));
    let row_index = crate::remote::rows_or_local(host.dashboard(), Lens::Dag)
        .iter()
        .position(|r| r.project == project && r.id == node_id);
    let effect = if let Some(idx) = row_index {
        step(host.dashboard_mut(), Event::SelectLensRow(idx))
    } else {
        host.dashboard_mut().detail = Some(DetailTarget::DagNode {
            project: project.to_owned(),
            id: node_id.to_owned(),
        });
        crate::state::Effect::Redraw
    };
    apply_effect(host, effect, tx);
}

fn selected_task_context(state: &State) -> Option<(&Value, String, String, &Value)> {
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

fn stage_index(raw_state: &str, has_run: bool) -> (usize, bool) {
    match raw_state {
        "DRAFT" | "" => (0, false),
        "QUEUED" => (1, false),
        "PAUSED" => (if has_run { 2 } else { 1 }, false),
        "RUNNING" | "BLOCKED" | "FAILED" => (2, false),
        "REVIEW" => (3, false),
        "SUBMITTED" => (4, false),
        "DONE" => (5, true),
        _ => (0, false),
    }
}

fn stage_pill(
    p: &Pal,
    index: usize,
    label: &str,
    current: usize,
    all_done: bool,
    has_task: bool,
) -> El {
    let completed = has_task && (all_done || index < current);
    let active = has_task && !all_done && index == current;
    let fill = if active {
        p.accent
    } else if completed {
        p.row_active
    } else {
        p.layer1
    };
    let border = if active || completed {
        p.accent
    } else {
        p.border
    };
    let ink = if active {
        p.bg_base
    } else if completed {
        p.text
    } else {
        p.faint
    };
    let text_label = if completed {
        format!("✓ {label}")
    } else {
        label.to_owned()
    };
    row()
        .key(format!(
            "dashboard-stage-step-{}",
            label.to_ascii_lowercase()
        ))
        .px(6.0)
        .py(1.0)
        .radius(4.0)
        .fill(fill)
        .border(0.5, border)
        .shrink()
        .child(text(text_label).font(ui::META).color(ink).truncate())
}

fn nav_pill<H: AgentDashboardHost + 'static>(
    p: &Pal,
    key: String,
    label: String,
    tip: String,
    warning: bool,
    on: impl Fn(&mut H, &mut Tx) + 'static,
) -> El {
    let a11y = label.clone();
    row()
        .key(key)
        .role("button")
        .label(a11y)
        .px(7.0)
        .py(1.5)
        .radius(4.0)
        .fill(p.layer1)
        .border(0.5, if warning { p.warning } else { p.accent })
        .shrink()
        .focusable(true)
        .hover(p.hover)
        .press(p.pressed)
        .help(tip)
        .on_press(move |s: &mut H, tx: &mut Tx| on(s, tx))
        .child(
            text(label)
                .font(ui::META)
                .color(if warning { p.warning } else { p.text })
                .truncate(),
        )
}

/// Renders the compact full-width stage bar directly below the workspace row and above `Agent Fleet`.
pub fn bar<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, panel_sz: [f32; 2]) -> El {
    let state = s.dashboard();
    let compact = panel_sz[0] < 760.0;
    let ctx = selected_task_context(state);

    let (has_task, current_idx, all_done, raw_state, paused, merged, item_tag) =
        if let Some((_, ref project, ref id, task)) = ctx {
            let raw = field(task, "state");
            let state_str = if raw.is_empty() { "DRAFT" } else { raw };
            let has_run = !field(task, "runId").is_empty();
            let (idx, done) = stage_index(state_str, has_run);
            let is_paused = state_str == "PAUSED" || flag(task, "queuePaused");
            let is_merged = state_str == "DONE"
                && field(task, "prState").eq_ignore_ascii_case("merged")
                && !field(task, "mergeCommit").is_empty();
            (
                true,
                idx,
                done,
                state_str.to_owned(),
                is_paused,
                is_merged,
                Some(format!("{project}/{id}")),
            )
        } else {
            (false, 0, false, String::new(), false, false, None)
        };

    let mut track = row().key("dashboard-stage-track").gap(4.0).center_y();
    if let Some(tag) = item_tag {
        track = track.child(
            text(tag)
                .key("dashboard-stage-target")
                .font(ui::META)
                .color(p.muted)
                .max_w(if compact { 96.0 } else { 150.0 })
                .truncate(),
        );
    } else {
        track = track.child(
            text("Stage".to_owned())
                .font(ui::META)
                .color(p.faint)
                .shrink(),
        );
    }

    for (idx, stage) in STAGES.iter().enumerate() {
        if idx > 0 {
            track = track.child(text("->".to_owned()).font(ui::META).color(p.faint).shrink());
        }
        track = track.child(stage_pill(p, idx, stage, current_idx, all_done, has_task));
    }

    if paused {
        track = track.child(
            el().key("dashboard-stage-paused")
                .shrink()
                .child(ui::badge(p, "PAUSED", true)),
        );
    }
    if raw_state == "BLOCKED" || raw_state == "FAILED" {
        track = track.child(el().key("dashboard-stage-alert").shrink().child(ui::badge(
            p,
            raw_state.clone(),
            true,
        )));
    }
    if merged {
        track = track.child(
            el().key("dashboard-stage-merged")
                .shrink()
                .child(ui::badge(p, "MERGED", true)),
        );
    }

    let mut pills = row().key("dashboard-stage-pills").gap(6.0).center_y();
    if let Some((snapshot, project, id, task)) = ctx {
        let blockers = unresolved_blockers(snapshot, &project, &id);
        for blocker in blockers.iter().take(if compact { 1 } else { 3 }) {
            let b_proj = project.clone();
            let b_id = blocker.clone();
            let label = if blockers.len() > 1 && compact {
                format!("Blocked by {blocker} (+{})", blockers.len() - 1)
            } else {
                format!("Blocked by {blocker}")
            };
            pills = pills.child(nav_pill::<H>(
                p,
                format!("dashboard-stage-blocker-{blocker}"),
                label,
                format!("Open prerequisite {project}/{blocker} in DAG view (preserves unsaved editor draft)"),
                true,
                move |s, tx| jump_to_dag_node(s, &b_proj, &b_id, tx),
            ));
        }

        let phase_id = field(task, "phaseId");
        let sibling_count = if phase_id.is_empty() {
            0
        } else {
            array(snapshot, "tasks")
                .iter()
                .filter(|t| {
                    field(t, "project") == project
                        && field(t, "phaseId") == phase_id
                        && field(t, "id") != id
                })
                .count()
        };
        let branch = field(task, "branch");
        if !branch.is_empty() && !compact {
            let tip = format!("Branch {branch} · open Project Log split pane");
            pills = pills.child(nav_pill::<H>(
                p,
                "dashboard-stage-branch".to_owned(),
                format!("branch {branch}"),
                tip,
                false,
                |s, tx| layout::open_split_tab(s, SplitPaneTab::ProjectLog, tx),
            ));
        }
        if sibling_count > 0 {
            let label = if compact {
                format!("{sibling_count} siblings")
            } else {
                format!("{sibling_count} sibling tasks")
            };
            pills = pills.child(nav_pill::<H>(
                p,
                "dashboard-stage-siblings".to_owned(),
                label,
                format!("Inspect {sibling_count} parallel sibling tasks in Project Log (preserves unsaved editor draft)"),
                false,
                |s, tx| layout::open_split_tab(s, SplitPaneTab::ProjectLog, tx),
            ));
        }
    }

    el().key("dashboard-stage-bar")
        .w_full()
        .h(28.0)
        .px(10.0)
        .center_y()
        .fill(p.bg_deep)
        .scroll_x()
        .scroll_x_wheel(true)
        .scroll_mouse_drag(true)
        .child(row().gap(10.0).center_y().child(track).child(pills))
}
