use super::*;

fn task_revision(host: &dyn AgentDashboardHost, project: &str, id: &str) -> String {
    host.dashboard()
        .snapshot
        .as_ref()
        .and_then(|snapshot| model::task_by_id(snapshot, project, id))
        .map(|task| model::text(task, "revision").to_owned())
        .unwrap_or_default()
}

pub fn preview_submission<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    id: &str,
) {
    let revision = task_revision(host, project, id);
    spawn(
        host,
        tx,
        R5Kind::PreviewSubmission,
        "preview",
        json!({
            "kind": "submission",
            "project": project,
            "type": "task",
            "id": id,
            "expectedRevision": revision,
        }),
        format!("task:{project}:{id}"),
    );
}

pub fn confirm_submission<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    id: &str,
    preview: &Value,
    run_id: &str,
) {
    let revision = task_revision(host, project, id);
    let key = format!("task:{project}:{id}");
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::ConfirmSubmission,
        "confirmSubmission",
        json!({
            "command": "confirmSubmission",
            "requestId": format!("rune-dash-{}-r5-confirm-{seq}", host.dashboard_cell_id()),
            "project": project,
            "type": "task",
            "id": id,
            "expectedRevision": revision,
            "runId": run_id,
            "previewKey": model::text(preview, "previewKey"),
            "title": model::text(preview, "title"),
            "body": model::text(preview, "body"),
            "confirmed": true,
        }),
        key,
    );
}

pub fn reconcile_submission<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx, project: &str, id: &str) {
    let revision = task_revision(host, project, id);
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::ReconcileSubmission,
        "reconcile",
        json!({
            "command": "reconcile", "target": "submission",
            "requestId": format!("rune-dash-{}-r5-reconcile-sub-{seq}", host.dashboard_cell_id()),
            "project": project, "type": "task", "id": id,
            "expectedRevision": revision,
        }),
        format!("task:{project}:{id}"),
    );
}

pub fn rework_submission<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx, project: &str, id: &str) {
    let revision = task_revision(host, project, id);
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::Rework,
        "rework",
        json!({
            "command": "rework",
            "requestId": format!("rune-dash-{}-r5-rework-{seq}", host.dashboard_cell_id()),
            "project": project, "type": "task", "id": id,
            "expectedRevision": revision, "confirmed": true,
        }),
        format!("task:{project}:{id}"),
    );
}

pub fn restore_submission<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx, project: &str, id: &str) {
    let revision = task_revision(host, project, id);
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::RestoreSubmission,
        "restoreSubmission",
        json!({
            "command": "restoreSubmission",
            "requestId": format!("rune-dash-{}-r5-restore-{seq}", host.dashboard_cell_id()),
            "project": project, "type": "task", "id": id,
            "expectedRevision": revision, "confirmed": true,
        }),
        format!("task:{project}:{id}"),
    );
}

pub fn abandon_submission<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    id: &str,
    attempt_id: &str,
) {
    let revision = task_revision(host, project, id);
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::AbandonSubmission,
        "abandonSubmission",
        json!({
            "command": "abandonSubmission",
            "requestId": format!("rune-dash-{}-r5-abandon-{seq}", host.dashboard_cell_id()),
            "project": project, "type": "task", "id": id,
            "expectedRevision": revision, "attemptId": attempt_id, "confirmed": true,
        }),
        format!("task:{project}:{id}"),
    );
}

pub fn archive_task<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx, project: &str, id: &str) {
    let revision = task_revision(host, project, id);
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::Archive,
        "archive",
        json!({
            "command": "archive",
            "requestId": format!("rune-dash-{}-r5-archive-{seq}", host.dashboard_cell_id()),
            "project": project, "type": "task", "id": id,
            "expectedRevision": revision, "confirmed": true,
        }),
        format!("task:{project}:{id}"),
    );
}

pub fn approve_phase<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    phase: &str,
    revision: &str,
) {
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::ApprovePhase,
        "approvePhase",
        json!({
            "command": "approvePhase",
            "requestId": format!("rune-dash-{}-r5-approve-phase-{seq}", host.dashboard_cell_id()),
            "project": project, "type": "phase", "id": phase,
            "expectedRevision": revision, "confirmed": true,
        }),
        format!("phase:{project}:{phase}"),
    );
}

pub fn request_phase_changes<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    phase: &str,
    revision: &str,
) {
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::RequestPhaseChanges,
        "requestPhaseChanges",
        json!({
            "command": "requestPhaseChanges",
            "requestId": format!("rune-dash-{}-r5-phase-changes-{seq}", host.dashboard_cell_id()),
            "project": project, "type": "phase", "id": phase,
            "expectedRevision": revision,
            "note": "Changes requested from the Agent Dashboard.",
            "confirmed": true,
        }),
        format!("phase:{project}:{phase}"),
    );
}

pub fn create_task<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    phase: &str,
    id: &str,
    title: &str,
) {
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::NewTask,
        "save",
        json!({
            "command": "save",
            "requestId": format!("rune-dash-{}-r5-new-task-{seq}", host.dashboard_cell_id()),
            "project": project, "type": "task", "id": id,
            "expectedRevision": Value::Null,
            "phaseId": phase, "kind": "phase",
            "title": title, "instruction": "",
        }),
        format!("phase:{project}:{phase}"),
    );
}

pub fn preview_planning<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    id: &str,
) {
    let revision = host
        .dashboard()
        .snapshot
        .as_ref()
        .and_then(|snapshot| {
            model::array(snapshot, "planningPackets")
                .iter()
                .find(|packet| {
                    model::text(packet, "project") == project && model::text(packet, "packetId") == id
                })
                .map(planning_revision)
        })
        .unwrap_or_default();
    spawn(
        host,
        tx,
        R5Kind::PreviewPlanning,
        "preview",
        json!({
            "kind": "planning-review",
            "project": project, "type": "planning", "id": id,
            "expectedRevision": revision,
        }),
        format!("planning:{project}:{id}"),
    );
}

pub fn review_planning<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    id: &str,
    preview: &Value,
    outcome: &str,
) {
    let revision = model::text(preview, "revision").to_owned();
    let attempt = model::text(preview, "attemptId").to_owned();
    let status = if outcome == "approved" { "resolved" } else { "changes-requested" };
    let dispositions: Vec<Value> = model::array(preview, "findings")
        .iter()
        .filter_map(|finding| {
            let id = model::text(finding, "id");
            (!id.is_empty()).then(|| json!({"id": id, "status": status}))
        })
        .collect();
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::ReviewPlanning,
        "reviewPlanning",
        json!({
            "command": "reviewPlanning",
            "requestId": format!("rune-dash-{}-r5-review-planning-{seq}", host.dashboard_cell_id()),
            "project": project, "type": "planning", "id": id,
            "expectedRevision": revision,
            "expectedAttemptId": attempt,
            "outcome": outcome,
            "dispositions": dispositions,
            "confirmed": true,
        }),
        format!("planning:{project}:{id}"),
    );
}

pub fn reconcile_planning<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    id: &str,
) {
    let revision = host
        .dashboard()
        .snapshot
        .as_ref()
        .and_then(|snapshot| {
            model::array(snapshot, "planningPackets")
                .iter()
                .find(|packet| {
                    model::text(packet, "project") == project && model::text(packet, "packetId") == id
                })
                .map(planning_revision)
        })
        .unwrap_or_default();
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::ReconcilePlanning,
        "reconcile",
        json!({
            "command": "reconcile", "target": "planning",
            "requestId": format!("rune-dash-{}-r5-reconcile-plan-{seq}", host.dashboard_cell_id()),
            "project": project, "type": "planning", "id": id,
            "expectedRevision": revision,
        }),
        format!("planning:{project}:{id}"),
    );
}

pub fn qualify_planning_route<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
) {
    let revision = host
        .dashboard()
        .snapshot
        .as_ref()
        .map(|snapshot| model::text(snapshot, "revision").to_owned())
        .unwrap_or_default();
    spawn(
        host,
        tx,
        R5Kind::QualifyPlanning,
        "qualifyPlanningRoute",
        json!({
            "project": project,
            "expectedSnapshotRevision": revision,
            "confirmed": true,
        }),
        format!("planning:{project}:route"),
    );
}

pub fn draft_planning<H: AgentDashboardHost + 'static>(host: &mut H, tx: &mut Tx, project: &str) {
    let revision = host
        .dashboard()
        .snapshot
        .as_ref()
        .map(|snapshot| model::text(snapshot, "revision").to_owned())
        .unwrap_or_default();
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::DraftPlanning,
        "runPlanningDraft",
        json!({
            "requestId": format!("rune-dash-{}-r5-plan-draft-{seq}", host.dashboard_cell_id()),
            "project": project,
            "expectedSnapshotRevision": revision,
        }),
        format!("planning:{project}:draft"),
    );
}

pub fn run_planning_critic<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    packet_id: &str,
) {
    let revision = host
        .dashboard()
        .snapshot
        .as_ref()
        .map(|snapshot| model::text(snapshot, "revision").to_owned())
        .unwrap_or_default();
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::CriticPlanning,
        "runPlanningCritic",
        json!({
            "requestId": format!("rune-dash-{}-r5-plan-critic-{seq}", host.dashboard_cell_id()),
            "project": project,
            "packetId": packet_id,
            "expectedSnapshotRevision": revision,
        }),
        format!("planning:{project}:{packet_id}"),
    );
}

pub fn create_issue<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    title: &str,
    body: &str,
) {
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::CreateIssue,
        "createIssue",
        json!({
            "project": project,
            "title": title,
            "body": body,
            "requestId": format!("rune-dash-{}-r5-issue-{seq}", host.dashboard_cell_id()),
            "confirmed": true,
        }),
        format!("project:{project}:issue"),
    );
}

pub fn merge_pr<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    project: &str,
    id: &str,
    pr_id: &str,
    expected_head: &str,
) {
    let revision = task_revision(host, project, id);
    let seq = next_seq(host);
    spawn(
        host,
        tx,
        R5Kind::MergePr,
        "mergePr",
        json!({
            "project": project,
            "id": id,
            "expectedRevision": revision,
            "prId": pr_id,
            "expectedHead": expected_head,
            "requestId": format!("rune-dash-{}-r5-merge-{seq}", host.dashboard_cell_id()),
            "confirmed": true,
        }),
        format!("task:{project}:{id}"),
    );
}
