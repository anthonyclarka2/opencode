//! R4 run-control panels rendered inside Task Detail.

use opencode_ui::palette::Pal;
use rune::{El, col, row, text};
use serde_json::Value;

use crate::host::AgentDashboardHost;
use crate::model;
use crate::r5::{self, R5Phase};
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
    let submission_attempt = model::text(task, "submissionAttemptId");
    let pending_submission = matches!(
        model::text(task, "submissionState"),
        "reserved" | "pushed" | "opening" | "uncertain"
    );
    let pr_id = model::text(task, "prId");
    let pr_head = {
        let head = model::text(task, "prHeadSha");
        if head.is_empty() {
            model::text(task, "verifiedHead").to_owned()
        } else {
            head.to_owned()
        }
    };
    let mut r5_actions = row().key("dashboard-r5-task-actions").gap(6.0);
    if contributor && task_state == "REVIEW" {
        let (p1, i1) = (project.to_owned(), id.to_owned());
        r5_actions = r5_actions.child(ui::action_button::<H>(
            p,
            "dashboard-submission-preview",
            "Preview submission…",
            true,
            !busy && !dirty,
            move |s, tx| r5::preview_submission(s, tx, &p1, &i1),
        ));
    }
    if task_state == "SUBMITTED" {
        let (p1, i1) = (project.to_owned(), id.to_owned());
        let (p2, i2) = (project.to_owned(), id.to_owned());
        r5_actions = r5_actions
            .child(ui::action_button::<H>(
                p,
                "dashboard-reconcile-submission",
                "Reconcile PR",
                false,
                !busy,
                move |s, tx| r5::reconcile_submission(s, tx, &p1, &i1),
            ))
            .child(ui::action_button::<H>(
                p,
                "dashboard-rework",
                "Request rework",
                false,
                !busy,
                move |s, tx| r5::rework_submission(s, tx, &p2, &i2),
            ));
    }
    if pending_submission && !submission_attempt.is_empty() {
        let (p1, i1) = (project.to_owned(), id.to_owned());
        let (p2, i2, attempt) = (
            project.to_owned(),
            id.to_owned(),
            submission_attempt.to_owned(),
        );
        r5_actions = r5_actions
            .child(ui::action_button::<H>(
                p,
                "dashboard-reconcile-submission",
                "Reconcile attempt",
                false,
                !busy,
                move |s, tx| r5::reconcile_submission(s, tx, &p1, &i1),
            ))
            .child(ui::action_button::<H>(
                p,
                "dashboard-abandon-submission",
                "Abandon attempt…",
                false,
                !busy,
                move |s, tx| r5::abandon_submission(s, tx, &p2, &i2, &attempt),
            ));
    }
    if model::flag(task, "rework") && !model::text(task, "submissionPrId").is_empty() {
        let (p1, i1) = (project.to_owned(), id.to_owned());
        r5_actions = r5_actions.child(ui::action_button::<H>(
            p,
            "dashboard-restore-submission",
            "Restore submission",
            false,
            !busy,
            move |s, tx| r5::restore_submission(s, tx, &p1, &i1),
        ));
    }
    if matches!(task_state, "DONE" | "CANCELLED") {
        let (p1, i1) = (project.to_owned(), id.to_owned());
        r5_actions = r5_actions.child(ui::action_button::<H>(
            p,
            "dashboard-archive",
            "Archive…",
            false,
            !busy,
            move |s, tx| r5::archive_task(s, tx, &p1, &i1),
        ));
    }
    {
        let phase = model::text(task, "phaseId");
        if !phase.is_empty() {
            let (p1, ph1, new_id) = (
                project.to_owned(),
                phase.to_owned(),
                next_task_id(s, project, phase),
            );
            r5_actions = r5_actions.child(ui::action_button::<H>(
                p,
                "dashboard-new-task",
                "New draft task",
                false,
                !busy,
                move |s, tx| r5::create_task(s, tx, &p1, &ph1, &new_id, "New task"),
            ));
        }
    }
    if !contributor && !pr_id.is_empty() && pr_head.len() == 40 {
        let (p1, i1, pr, head) = (
            project.to_owned(),
            id.to_owned(),
            pr_id.to_owned(),
            pr_head.to_owned(),
        );
        r5_actions = r5_actions.child(ui::action_button::<H>(
            p,
            "dashboard-merge-pr",
            "Merge PR…",
            false,
            !busy,
            move |s, tx| r5::merge_pr(s, tx, &p1, &i1, &pr, &head),
        ));
    }
    let r5_key = format!("task:{project}:{id}");
    if let R5Phase::SubmissionPreview { key, preview, .. } = &state.r5.phase
        && key == &r5_key
    {
        section = section.child(submission_preview_panel::<H>(
            s,
            p,
            project,
            id,
            preview,
            &run_id,
        ));
    }
    section = section.child(r5_actions);
    if let Some(status) = r5_status::<H>(s, p) {
        section = section.child(status);
    }
    if let Some(status) = control_status::<H>(s, p) {
        section = section.child(status);
    }
    Some(section)
}

fn r5_status<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> Option<El> {
    let (message, color) = match &s.dashboard().r5.phase {
        R5Phase::Idle | R5Phase::SubmissionPreview { .. } | R5Phase::PlanningPreview { .. } => return None,
        R5Phase::Working { kind, .. } => (format!("Running {kind:?} through the server plugin…"), p.muted),
        R5Phase::Notice { message } => (message.clone(), p.success),
        R5Phase::Error { message } => (format!("Error: {message}"), p.danger),
    };
    Some(
        text(message)
            .key("dashboard-r5-status")
            .role("status")
            .font(ui::META)
            .color(color)
            .w_full()
            .min_w(0.0)
            .wrap_anywhere(),
    )
}

fn submission_preview_panel<H: AgentDashboardHost + 'static>(
    s: &H,
    p: &Pal,
    project: &str,
    id: &str,
    preview: &Value,
    run_id: &str,
) -> El {
    let busy = s.dashboard().r5.phase.busy();
    let blockers: Vec<String> = model::array(preview, "blockers")
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let ok = model::flag(preview, "ok") && blockers.is_empty();
    let (p1, i1, preview1, run1) = (
        project.to_owned(),
        id.to_owned(),
        preview.clone(),
        run_id.to_owned(),
    );
    let mut panel = col()
        .key("dashboard-submission-preview-panel")
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .px(10.0)
        .py(8.0)
        .radius(6.0)
        .fill(p.layer1)
        .border(0.5, p.border)
        .child(ui::section_title(p, "Submission preview"))
        .child(
            row()
                .gap(6.0)
                .pb(4.0)
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-confirm-submission",
                    "Confirm submission",
                    true,
                    !busy && ok && !run_id.is_empty(),
                    move |s, tx| {
                        r5::confirm_submission(s, tx, &p1, &i1, &preview1, &run1);
                    },
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-cancel-r5",
                    "Cancel",
                    false,
                    !busy,
                    |s, tx| r5::dismiss(s, tx),
                )),
        )
        .child(ui::field_row(p, "Head", short(model::text(preview, "head"), 16)))
        .child(ui::field_row(p, "Branch", model::text(preview, "branch")))
        .child(ui::field_row(p, "Title", model::text(preview, "title")));
    for blocker in &blockers {
        panel = panel.child(ui::field_row(p, "Blocker", blocker.clone()));
    }
    if !ok && blockers.is_empty() {
        panel = panel.child(ui::field_row(p, "Blocker", "Preview is not ready to submit"));
    }
    panel
}

fn editable<H: AgentDashboardHost + 'static>(s: &H) -> bool {
    s.dashboard()
        .snapshot
        .as_ref()
        .is_some_and(crate::editor::editable)
}

/// Phase R5 planning controls rendered in the Planning detail pane.
pub fn planning_controls<H: AgentDashboardHost + 'static>(
    s: &H,
    p: &Pal,
    project: &str,
    id: &str,
    packet: &Value,
) -> Option<El> {
    if !editable(s) {
        return None;
    }
    let state = s.dashboard();
    let busy = state.r5.phase.busy();
    let (p1, p2, p5) = (project.to_owned(), project.to_owned(), project.to_owned());
    let (p3, i3) = (project.to_owned(), id.to_owned());
    let (p4, i4, i5) = (project.to_owned(), id.to_owned(), id.to_owned());
    let draft_ready = !model::text(packet, "draftHash").is_empty();
    let decided = packet.get("decision").filter(|v| !v.is_null()).is_some();
    let mut section = col()
        .key("dashboard-planning-controls")
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .pt(8.0)
        .child(ui::section_title(p, "Planning controls"))
        .child(
            row()
                .gap(6.0)
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-planning-qualify",
                    "Qualify route",
                    false,
                    !busy,
                    move |s, tx| r5::qualify_planning_route(s, tx, &p1),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-planning-draft",
                    "Run draft",
                    false,
                    !busy,
                    move |s, tx| r5::draft_planning(s, tx, &p2),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-planning-critic",
                    "Run critic",
                    false,
                    !busy && draft_ready && !decided,
                    move |s, tx| r5::run_planning_critic(s, tx, &p3, &i3),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-planning-preview",
                    "Preview review…",
                    true,
                    !busy && draft_ready,
                    move |s, tx| r5::preview_planning(s, tx, &p4, &i4),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-reconcile-planning",
                    "Reconcile",
                    false,
                    !busy,
                    move |s, tx| r5::reconcile_planning(s, tx, &p5, &i5),
                )),
        );
    let key = format!("planning:{project}:{id}");
    if let R5Phase::PlanningPreview { key: preview_key, preview, .. } = &state.r5.phase
        && preview_key == &key
    {
        let findings = model::array(preview, "findings");
        let mut panel = col()
            .key("dashboard-planning-preview-panel")
            .w_full()
            .min_w(0.0)
            .gap(4.0)
            .px(10.0)
            .py(8.0)
            .radius(6.0)
            .fill(p.layer1)
            .border(0.5, p.border)
            .child(ui::section_title(p, "Planning review preview"))
            .child(ui::field_row(p, "Revision", model::text(preview, "revision")))
            .child(ui::field_row(p, "Findings", findings.len().to_string()));
        for finding in findings {
            panel = panel.child(ui::field_row(
                p,
                model::text(finding, "id"),
                model::text(finding, "evidence"),
            ));
        }
        let (ap, ai, aprev) = (project.to_owned(), id.to_owned(), preview.clone());
        let (cp, ci, cprev) = (project.to_owned(), id.to_owned(), preview.clone());
        panel = panel.child(
            row()
                .gap(6.0)
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-planning-approve",
                    "Approve decision",
                    true,
                    !busy,
                    move |s, tx| r5::review_planning(s, tx, &ap, &ai, &aprev, "approved"),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-planning-request-changes",
                    "Request changes",
                    false,
                    !busy,
                    move |s, tx| r5::review_planning(s, tx, &cp, &ci, &cprev, "request-changes"),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-cancel-r5",
                    "Cancel",
                    false,
                    !busy,
                    |s, tx| r5::dismiss(s, tx),
                )),
        );
        section = section.child(panel);
    }
    if let Some(status) = r5_status::<H>(s, p) {
        section = section.child(status);
    }
    Some(section)
}

/// Phase R5 controls rendered in the Phase detail pane.
pub fn phase_controls<H: AgentDashboardHost + 'static>(
    s: &H,
    p: &Pal,
    project: &str,
    phase: &str,
    value: &Value,
) -> Option<El> {
    if !editable(s) {
        return None;
    }
    let busy = s.dashboard().r5.phase.busy();
    let revision = model::text(value, "revision").to_owned();
    let approved = model::text(value, "phaseStatus") == "APPROVED";
    let (p1, ph1, r1) = (project.to_owned(), phase.to_owned(), revision.clone());
    let (p2, ph2, r2) = (project.to_owned(), phase.to_owned(), revision);
    let task_id = next_task_id(s, project, phase);
    let (p3, ph3, id3) = (project.to_owned(), phase.to_owned(), task_id);
    let mut section = col()
        .key("dashboard-phase-controls")
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .pt(8.0)
        .child(ui::section_title(p, "Phase controls"))
        .child(
            row()
                .gap(6.0)
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-approve-phase",
                    "Approve phase…",
                    true,
                    !busy && !approved,
                    move |s, tx| r5::approve_phase(s, tx, &p1, &ph1, &r1),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-request-phase-changes",
                    "Request changes…",
                    false,
                    !busy,
                    move |s, tx| r5::request_phase_changes(s, tx, &p2, &ph2, &r2),
                ))
                .child(ui::action_button::<H>(
                    p,
                    "dashboard-new-task",
                    "New draft task",
                    false,
                    !busy,
                    move |s, tx| r5::create_task(s, tx, &p3, &ph3, &id3, "New task"),
                )),
        );
    if let Some(status) = r5_status::<H>(s, p) {
        section = section.child(status);
    }
    Some(section)
}

/// Phase R5 project controls (owned issue creation).
pub fn project_controls<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, project: &str) -> Option<El> {
    if !editable(s) {
        return None;
    }
    let state = s.dashboard();
    let snapshot = state.snapshot.as_ref()?;
    let contributor = model::project_by_name(snapshot, project)
        .is_some_and(|value| model::text(value, "accessMode") == "contributor");
    let busy = state.r5.phase.busy();
    let p1 = project.to_owned();
    let mut section = col()
        .key("dashboard-project-controls")
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .pt(8.0)
        .child(ui::section_title(p, "Project controls"))
        .child(
            row().gap(6.0).child(ui::action_button::<H>(
                p,
                "dashboard-create-issue",
                "Create issue…",
                false,
                !busy && !contributor,
                move |s, tx| {
                    r5::create_issue(
                        s,
                        tx,
                        &p1,
                        "Follow up from Agent Dashboard",
                        "Created from the Agent Dashboard Rune view.",
                    );
                },
            )),
        );
    if let Some(status) = r5_status::<H>(s, p) {
        section = section.child(status);
    }
    Some(section)
}

fn next_task_id<H: AgentDashboardHost + 'static>(s: &H, project: &str, phase: &str) -> String {
    let count = s
        .dashboard()
        .snapshot
        .as_ref()
        .map(|snapshot| {
            model::array(snapshot, "tasks")
                .iter()
                .filter(|task| {
                    model::text(task, "project") == project && model::text(task, "phaseId") == phase
                })
                .count()
                + 1
        })
        .unwrap_or(1);
    match phase {
        "ONE-OFF" => format!("ONCE-T{count}"),
        "ISSUE" => format!("ISS-{count}"),
        numeric if numeric.chars().all(|c| c.is_ascii_digit()) => format!("P{numeric}-T{count}"),
        other => format!("{}-T{count}", other.to_ascii_uppercase()),
    }
}
