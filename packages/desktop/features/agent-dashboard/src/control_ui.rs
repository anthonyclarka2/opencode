//! R4 run-control panels rendered inside Task Detail.

use opencode_ui::palette::Pal;
use rune::{El, col, row, text};
use serde_json::Value;

use crate::host::AgentDashboardHost;
use crate::model;
use crate::ui;

use super::{
    ControlPhase, RunPreviewState, arm_cancel, clear_preview, complete_task, confirm_cancel, confirm_run,
    dismiss_confirm, preview_run, requeue_task, short,
};

fn control_status<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> Option<El> {
    let phase = &s.dashboard().control.phase;
    let (message, color) = match phase {
        ControlPhase::Idle => return None,
        ControlPhase::Previewing { .. } => ("Loading run preview…".to_owned(), p.muted),
        ControlPhase::PreviewReady { .. } => ("Review the run preview before confirming.".to_owned(), p.muted),
        ControlPhase::Starting { .. } => ("Starting run through the server plugin…".to_owned(), p.muted),
        ControlPhase::Cancelling { .. } => ("Stopping the owning run…".to_owned(), p.muted),
        ControlPhase::Requeueing { .. } => ("Reopening the task…".to_owned(), p.muted),
        ControlPhase::Completing { .. } => ("Completing the task…".to_owned(), p.muted),
        ControlPhase::SettingAuto { .. } => ("Updating Auto dispatch…".to_owned(), p.muted),
        ControlPhase::Pausing { .. } => ("Pausing Auto dispatch…".to_owned(), p.muted),
        ControlPhase::Recovering { .. } => ("Recovering interrupted runs…".to_owned(), p.muted),
        ControlPhase::ConfirmCancel { .. } => ("Confirm stopping this run.".to_owned(), p.warning),
        ControlPhase::Notice { message } => (message.clone(), p.success),
        ControlPhase::Error { message } => (format!("Error: {message}"), p.danger),
    };
    Some(
        text(message)
            .key("dashboard-task-control-status")
            .role("status")
            .font(ui::META)
            .color(color)
            .w_full()
            .min_w(0.0)
            .wrap_anywhere(),
    )
}

fn preview_panel<H: AgentDashboardHost + 'static>(
    s: &H,
    p: &Pal,
    preview: &RunPreviewState,
    project: &str,
    id: &str,
) -> El {
    let busy = s.dashboard().control.phase.busy();
    let all_ok = preview.checks.iter().all(|check| check.ok);
    let (confirm_project, confirm_id) = (project.to_owned(), id.to_owned());
    let mut panel = col()
        .key("dashboard-run-preview-panel")
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .px(10.0)
        .py(8.0)
        .radius(6.0)
        .fill(p.layer1)
        .border(0.5, p.border)
        .child(ui::section_title(p, "Run preview"))
        .child(
            row()
                .gap(6.0)
                .pb(4.0)
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-run-confirm",
                    "Confirm run",
                    true,
                    !busy && all_ok,
                    move |s, tx| confirm_run(s, tx, &confirm_project, &confirm_id),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-run-cancel-preview",
                    "Cancel",
                    false,
                    !busy,
                    |s, tx| clear_preview(s, tx),
                )),
        )
        .child(ui::field_row(p, "Runner", preview.runner.clone()));
    if let Some(digest) = &preview.digest {
        panel = panel.child(ui::field_row(p, "Digest", short(digest, 24)));
    }
    if let Some(branch) = &preview.branch {
        panel = panel.child(ui::field_row(p, "Branch", branch.clone()));
    }
    if let Some(worktree) = &preview.worktree {
        panel = panel.child(ui::field_row(p, "Worktree", worktree.clone()));
    }
    for check in &preview.checks {
        panel = panel.child(ui::field_row(
            p,
            &format!("{} {}", if check.ok { "✓" } else { "✗" }, check.key),
            check.detail.clone(),
        ));
    }
    panel
}

fn confirm_cancel_panel<H: AgentDashboardHost + 'static>(
    s: &H,
    p: &Pal,
    project: &str,
    id: &str,
) -> El {
    let busy = s.dashboard().control.phase.busy();
    let (p2, i2) = (project.to_owned(), id.to_owned());
    col()
        .key("dashboard-stop-confirm-panel")
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .px(10.0)
        .py(8.0)
        .radius(6.0)
        .fill(p.layer1)
        .border(0.5, p.warning)
        .child(
            text("Stop this run? The server plugin will cancel the owning session or process.".to_owned())
                .font(ui::BODY)
                .color(p.text)
                .w_full()
                .wrap_anywhere(),
        )
        .child(
            row()
                .gap(6.0)
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-stop-confirm",
                    "Confirm stop",
                    true,
                    !busy,
                    move |s, tx| confirm_cancel(s, tx, &p2, &i2),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-stop-cancel",
                    "Keep running",
                    false,
                    !busy,
                    |s, tx| dismiss_confirm(s, tx),
                )),
        )
}

/// Run controls rendered in Task Detail when the server plugin is the writer.
pub fn task_controls<H: AgentDashboardHost + 'static>(
    s: &H,
    p: &Pal,
    project: &str,
    id: &str,
    task: &Value,
) -> Option<El> {
    let editable = s
        .dashboard()
        .snapshot
        .as_ref()
        .is_some_and(crate::editor::editable);
    if !editable {
        return None;
    }
    let state = s.dashboard();
    let busy = state.control.phase.busy();
    let dirty = state.dirty_editor;
    let task_state = model::text(task, "state");
    let revision = model::text(task, "revision").to_owned();
    let run_id = model::text(task, "runId").to_owned();
    let approved = !model::text(task, "approvalDigest").is_empty();
    let contributor = model::text(task, "accessMode") == "contributor";
    let (p1, i1) = (project.to_owned(), id.to_owned());
    let (p2, i2, r2) = (project.to_owned(), id.to_owned(), revision.clone());
    let (p3, i3, r3) = (project.to_owned(), id.to_owned(), revision.clone());
    let (p4, i4, r4) = (project.to_owned(), id.to_owned(), revision.clone());
    let (r5, run5) = (revision.clone(), run_id.clone());

    let mut section = col()
        .key("dashboard-task-controls")
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .pt(8.0)
        .child(
            rune::el()
                .key("dashboard-run-controls-title")
                .w_full()
                .child(ui::section_title(p, "Run controls")),
        );

    let preview_matches = state
        .control
        .preview_target
        .as_ref()
        .is_some_and(|(target_project, target_id)| target_project == project && target_id == id);
    if preview_matches
        && let ControlPhase::PreviewReady { preview, .. } = &state.control.phase
    {
        section = section.child(preview_panel::<H>(s, p, preview, project, id));
    }
    if let ControlPhase::ConfirmCancel { run_id: armed, .. } = &state.control.phase
        && armed == &run_id
    {
        section = section.child(confirm_cancel_panel::<H>(s, p, project, id));
    }
    let mut actions = row().key("dashboard-task-actions").gap(6.0);
    match task_state {
        "QUEUED" => {
            let can_run = !busy && !dirty && approved;
            actions = actions.child(ui::action_button::<H>(
                p,
                "dashboard-run-preview",
                "Run…",
                true,
                can_run,
                move |s, tx| preview_run(s, tx, &p1, &i1, &r2),
            ));
        }
        "RUNNING" => {
            actions = actions.child(ui::action_button::<H>(
                p,
                "dashboard-stop-run",
                "Stop run…",
                false,
                !busy && !run_id.is_empty(),
                move |s, tx| arm_cancel(s, tx, &r5, &run5),
            ));
        }
        "FAILED" | "BLOCKED" => {
            actions = actions.child(ui::action_button::<H>(
                p,
                "dashboard-requeue",
                "Resume",
                false,
                !busy,
                move |s, tx| requeue_task(s, tx, &p2, &i2, &r2),
            ));
        }
        "REVIEW" => {
            actions = actions.child(ui::action_button::<H>(
                p,
                "dashboard-requeue",
                "Requeue",
                false,
                !busy,
                move |s, tx| requeue_task(s, tx, &p3, &i3, &r3),
            ));
            if !contributor {
                actions = actions.child(ui::action_button::<H>(
                    p,
                    "dashboard-complete",
                    "Complete",
                    true,
                    !busy,
                    move |s, tx| complete_task(s, tx, &p4, &i4, &r4),
                ));
            }
        }
        _ => {}
    }
    if task_state == "QUEUED" && !approved {
        section = section.child(
            text("Approve the current revision before running.".to_owned())
                .key("dashboard-run-hint")
                .font(ui::META)
                .color(p.faint)
                .w_full(),
        );
    }
    section = section.child(actions);
    if let Some(status) = control_status::<H>(s, p) {
        section = section.child(status);
    }
    Some(section)
}
