//! Detail pane for tasks, phases, planning packets, features, DAG nodes, notices, projects.

use opencode_ui::palette::Pal;
use rune::{El, col, row, text};
use serde_json::Value;

use crate::dag;
use crate::host::AgentDashboardHost;
use crate::model::{
    DetailTarget, Lens, array, flag, notice_target, phase_by_id, project_by_name, task_by_id,
    text as field,
};
use crate::notices::NoticeSummary;
use crate::selection;
use crate::ui;

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

fn preview<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get("dashboardPreview")
        .and_then(|p| p.get(key))
        .and_then(Value::as_str)
}

fn close_row<H: AgentDashboardHost + 'static>(
    p: &Pal,
    title: String,
    subtitle: String,
    state: String,
) -> El {
    row()
        .w_full()
        .px(10.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .fill(p.bg_deep)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(title).font(ui::TITLE).color(p.text).truncate())
                .child(text(subtitle).font(ui::META).color(p.muted).truncate()),
        )
        .child(ui::badge(p, state, true))
        .child(ui::button::<H>(
            p,
            "dashboard-close-detail",
            "Close",
            false,
            |s, tx| {
                selection::close_detail(s, tx);
            },
        ))
}

fn header<H: AgentDashboardHost + 'static>(
    p: &Pal,
    title: String,
    subtitle: String,
    state: String,
) -> El {
    close_row::<H>(p, title, subtitle, state)
}

fn body<H: AgentDashboardHost + 'static>(p: &Pal, children: Vec<El>) -> El {
    let mut content = col().w_full().min_w(0.0).gap(2.0).px(12.0).py(10.0);
    for (index, child) in children.into_iter().enumerate() {
        content = content.child(
            rune::el()
                .key(format!("dashboard-detail-child-{index}"))
                .w_full()
                .min_w(0.0)
                .child(child),
        );
    }
    opencode_ui::scroller::scroller("dashboard-detail-scroll")
        .always_visible()
        .build::<H>(p, col().w_full().h_full().grow(1.0).min_h(0.0), content)
}

pub fn render<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.dashboard();
    let Some(snapshot) = state.snapshot.as_ref() else {
        return ui::empty_state(p, "No snapshot loaded");
    };
    let Some(target) = state.detail.as_ref() else {
        let message = if state.lens == Lens::Browse {
            "Select a project, phase, or task to inspect detail."
        } else {
            "Select a row to inspect detail."
        };
        return col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(ui::empty_state(p, message));
    };

    match target {
        DetailTarget::Project { project } => {
            let Some(value) = project_by_name(snapshot, project) else {
                return ui::empty_state(p, "Project is not in the current snapshot");
            };
            let available = flag(value, "available");
            let mut fields = vec![
                ui::field_row(p, "Project", project.clone()),
                ui::field_row(p, "Path", field(value, "path")),
                ui::field_row(p, "Base", field(value, "base")),
                ui::field_row(p, "Available", if available { "yes" } else { "no" }),
            ];
            if !field(value, "remote").is_empty() {
                fields.push(ui::field_row(p, "Remote", field(value, "remote")));
            }
            if !field(value, "accessMode").is_empty() {
                fields.push(ui::field_row(p, "Access", field(value, "accessMode")));
            }
            if !field(value, "upstreamRepo").is_empty() {
                fields.push(ui::field_row(p, "Upstream", field(value, "upstreamRepo")));
            }
            if !field(value, "forkRepo").is_empty() {
                fields.push(ui::field_row(p, "Fork", field(value, "forkRepo")));
            }
            if !field(value, "unavailableReason").is_empty() {
                fields.push(ui::field_row(
                    p,
                    "Unavailable",
                    field(value, "unavailableReason"),
                ));
            }
            if let Some(controls) = crate::controls::project_controls::<H>(s, p, project) {
                fields.push(controls);
            }
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(header::<H>(
                    p,
                    project.clone(),
                    format!("project · {}", field(value, "path")),
                    if available {
                        "available".into()
                    } else {
                        "unavailable".into()
                    },
                ))
                .child(ui::divider(p))
                .child(body::<H>(p, fields))
        }
        DetailTarget::Task { project, id } => {
            let Some(task) = task_by_id(snapshot, project, id) else {
                return ui::empty_state(p, "Task is not in the current snapshot");
            };
            let title = field(task, "title");
            let state_name = field(task, "state");
            let instruction = field(task, "instruction");
            let markdown = preview(task, "markdown").unwrap_or(instruction);
            let code = preview(task, "code").map(str::to_owned).unwrap_or_else(|| {
                format!(
                    "revision: {}\nproject: {}\nphase: {}\nstate: {}\nkind: {}",
                    field(task, "revision"),
                    project,
                    field(task, "phaseId"),
                    state_name,
                    field(task, "kind")
                )
            });
            let diff = preview(task, "diff").map(str::to_owned).unwrap_or_else(|| {
                let candidates = [
                    ("prObservation", field(task, "prObservation")),
                    ("review", field(task, "review")),
                    ("checksRaw", field(task, "checksRaw")),
                    ("limitations", field(task, "limitations")),
                ];
                candidates
                    .iter()
                    .filter(|(_, value)| !value.is_empty())
                    .map(|(key, value)| format!("{key}:\n{value}"))
                    .collect::<Vec<_>>()
                    .join("\n\n")
            });
            let mut fields = vec![
                ui::field_row(p, "Task", format!("{project}/{id}")),
                ui::field_row(p, "Phase", field(task, "phaseId")),
                ui::field_row(p, "State", state_name),
                ui::field_row(p, "Kind", field(task, "kind")),
                ui::field_row(p, "Revision", field(task, "revision")),
            ];
            let editor_section = crate::editor::task_editor::<H>(s, p, project, id, task);
            let control_section = crate::controls::task_controls::<H>(s, p, project, id, task);
            let output_section = task_output_section::<H>(p, snapshot, project, id, task);
            if matches!(state_name, "DRAFT" | "QUEUED") {
                if let Some(sec) = editor_section {
                    fields.push(sec);
                }
                if let Some(sec) = control_section {
                    fields.push(sec);
                }
                if let Some(sec) = output_section {
                    fields.push(sec);
                }
            } else {
                if let Some(sec) = control_section {
                    fields.push(sec);
                }
                if let Some(sec) = output_section {
                    fields.push(sec);
                }
                if let Some(sec) = editor_section {
                    fields.push(sec);
                }
            }
            for (label, key) in [
                ("Run", "runId"),
                ("Owner", "harness"),
                ("Model", "model"),
                ("Effort", "effortApplied"),
                ("Pool", "pool"),
                ("Branch", "branch"),
                ("Worktree", "worktree"),
                ("Last event", "lastEvent"),
                ("Tier", "tier"),
                ("Approval", "approvalDigest"),
                ("Issue", "issueUrl"),
                ("PR", "prUrl"),
                ("Merge", "mergeCommit"),
            ] {
                if !field(task, key).is_empty() {
                    fields.push(ui::field_row(p, label, field(task, key)));
                }
            }
            if let Some(detail) = state
                .remote
                .detail_for(&DetailTarget::Task { project: project.clone(), id: id.clone() }.key())
            {
                let runs = detail.get("runs").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
                let notices = detail.get("notices").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
                fields.push(ui::field_row(
                    p,
                    "Server detail",
                    format!("{runs} runs · {notices} notices · revision {}", field(detail, "revision")),
                ));
            }
            fields.push(ui::section_title(p, "Instruction"));
            fields.push(ui::block(p, "Markdown", markdown, false));
            fields.push(ui::section_title(p, "Implementation"));
            fields.push(ui::block(p, "Code", &code, true));
            fields.push(ui::section_title(p, "Evidence"));
            if diff.is_empty() {
                fields.push(ui::empty_state(
                    p,
                    "No diff or review evidence recorded on this task.",
                ));
            } else {
                fields.push(ui::block(p, "Diff", &diff, true));
            }
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(header::<H>(
                    p,
                    format!("{id} · {title}"),
                    format!("{project} · phase {}", field(task, "phaseId")),
                    state_name.to_owned(),
                ))
                .child(ui::divider(p))
                .child(body::<H>(p, fields))
        }
        DetailTarget::Phase { project, phase } => {
            let Some(value) = phase_by_id(snapshot, project, phase) else {
                return ui::empty_state(p, "Phase is not in the current snapshot");
            };
            let status = crate::model::phase_display_status(value);
            let approved_stamp = field(value, "approvedStamp");
            let approved_label = if !approved_stamp.is_empty() {
                approved_stamp.to_owned()
            } else if flag(value, "parentApproved") {
                "yes".to_owned()
            } else {
                "no".to_owned()
            };
            let mut fields = vec![
                ui::field_row(p, "Project", project.clone()),
                ui::field_row(p, "Phase", phase.clone()),
                ui::field_row(p, "Status", status),
                ui::field_row(p, "Approved", approved_label),
                ui::field_row(p, "Review", field(value, "phaseReviewState")),
                ui::field_row(p, "Run", field(value, "phaseReviewRunId")),
                ui::field_row(p, "Head", field(value, "phaseReviewHead")),
                ui::field_row(p, "Revision", field(value, "revision")),
            ];
            let tasks: Vec<&Value> = array(snapshot, "tasks")
                .iter()
                .filter(|t| field(t, "project") == project && field(t, "phaseId") == phase)
                .collect();
            fields.push(ui::section_title(p, &format!("Tasks ({})", tasks.len())));
            if tasks.is_empty() {
                fields.push(ui::empty_state(p, "No Org tasks in this phase."));
            } else {
                for task in tasks {
                    fields.push(ui::field_row(
                        p,
                        field(task, "id"),
                        format!("{} · {}", field(task, "state"), field(task, "title")),
                    ));
                }
            }
            if !field(value, "phaseReviewReport").is_empty() {
                fields.push(ui::block(
                    p,
                    "Review report",
                    field(value, "phaseReviewReport"),
                    false,
                ));
            }
            if let Some(controls) = crate::controls::phase_controls::<H>(s, p, project, phase, value) {
                fields.push(controls);
            }
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(header::<H>(
                    p,
                    format!("Phase {phase}"),
                    protocol_subtitle(p, project, "phase"),
                    status.to_owned(),
                ))
                .child(ui::divider(p))
                .child(body::<H>(p, fields))
        }
        DetailTarget::Planning { project, id } => {
            let Some(packet) = array(snapshot, "planningPackets").iter().find(|packet| {
                field(packet, "project") == project && field(packet, "packetId") == id
            }) else {
                return ui::empty_state(p, "Planning packet is not in the current snapshot");
            };
            let state_name = field(packet, "reviewState");
            let mut fields = vec![
                ui::field_row(p, "Packet", format!("{project}/{id}")),
                ui::field_row(p, "Kind", field(packet, "kind")),
                ui::field_row(p, "Review", state_name),
                ui::field_row(p, "Template", field(packet, "templateVersion")),
                ui::field_row(p, "Draft hash", field(packet, "draftHash")),
                ui::field_row(p, "Attempt", field(packet, "attemptId")),
                ui::field_row(p, "Report hash", field(packet, "reviewReportHash")),
                ui::field_row(p, "Created", field(packet, "createdAt")),
            ];
            if let Some(decision) = packet.get("decision").filter(|v| !v.is_null()) {
                fields.push(ui::section_title(p, "Decision"));
                fields.push(ui::block(p, "Decision", &pretty(decision), true));
            }
            if let Some(sources) = packet.get("sourceHashes").filter(|v| !v.is_null()) {
                fields.push(ui::section_title(p, "Source hashes"));
                fields.push(ui::block(p, "Sources", &pretty(sources), true));
            }
            if let Some(edits) = packet.get("edits").filter(|v| !v.is_null()) {
                fields.push(ui::section_title(p, "Edits"));
                fields.push(ui::block(p, "Edits", &pretty(edits), true));
            }
            if !field(packet, "reviewReport").is_empty() {
                fields.push(ui::block(
                    p,
                    "Review report",
                    field(packet, "reviewReport"),
                    false,
                ));
            }
            if let Some(controls) = crate::controls::planning_controls::<H>(s, p, project, id, packet) {
                fields.push(controls);
            }
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(header::<H>(
                    p,
                    format!("Planning {id}"),
                    format!("{project} · {}", field(packet, "kind")),
                    if state_name.is_empty() {
                        "unknown".into()
                    } else {
                        state_name.to_owned()
                    },
                ))
                .child(ui::divider(p))
                .child(body::<H>(p, fields))
        }
        DetailTarget::Feature { id } => {
            let Some(feature) = array(snapshot, "features")
                .iter()
                .find(|f| field(f, "id") == id)
            else {
                return ui::empty_state(p, "Feature is not in the current snapshot");
            };
            let status = field(feature, "status");
            let mut fields = vec![
                ui::field_row(p, "Feature", id.clone()),
                ui::field_row(p, "Title", field(feature, "title")),
                ui::field_row(p, "Outcome", field(feature, "text")),
                ui::field_row(p, "Status", status),
                ui::field_row(
                    p,
                    "Coverage",
                    format!(
                        "{}/{} done · {}/{} merged",
                        text_num(feature, "doneCount"),
                        text_num(feature, "taskCount"),
                        text_num(feature, "mergedCount"),
                        text_num(feature, "taskCount")
                    ),
                ),
                ui::field_row(p, "Missing", flag(feature, "missingCoverage").to_string()),
                ui::field_row(p, "Stale", flag(feature, "staleInputs").to_string()),
                ui::field_row(p, "Local only", flag(feature, "localOnly").to_string()),
                ui::field_row(
                    p,
                    "Verified merge",
                    flag(feature, "verifiedMerge").to_string(),
                ),
                ui::field_row(p, "File", field(feature, "featuresFile")),
            ];
            let phases = array(feature, "phases");
            if !phases.is_empty() {
                fields.push(ui::section_title(p, "Phases"));
                for phase in phases {
                    fields.push(ui::field_row(
                        p,
                        &format!("Phase {}", field(phase, "phase")),
                        format!("{} · {}", field(phase, "status"), field(phase, "file")),
                    ));
                }
            }
            let tasks = array(feature, "tasks");
            if !tasks.is_empty() {
                fields.push(ui::section_title(p, "Tasks"));
                for task in tasks {
                    fields.push(ui::field_row(
                        p,
                        field(task, "id"),
                        format!("{} · {}", field(task, "state"), field(task, "title")),
                    ));
                }
            }
            if !array(feature, "issues").is_empty() || !array(feature, "prs").is_empty() {
                fields.push(ui::section_title(p, "Forge evidence"));
                fields.push(ui::block(p, "Issues / PRs", &pretty(feature), true));
            }
            if let Some(deferral) = feature.get("deferral").filter(|v| !v.is_null()) {
                fields.push(ui::block(p, "Deferral", &pretty(deferral), false));
            }
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(header::<H>(
                    p,
                    format!("{id} · {}", field(feature, "title")),
                    format!("feature · {}", field(feature, "featuresFile")),
                    status.to_owned(),
                ))
                .child(ui::divider(p))
                .child(body::<H>(p, fields))
        }
        DetailTarget::DagNode { project, id } => {
            let graphs = dag::graphs(snapshot);
            let Some(graph) = dag::graph_for(&graphs, project) else {
                return ui::empty_state(p, "DAG is not in the current snapshot");
            };
            let Some(node) = dag::node_in(graph, id) else {
                return ui::empty_state(p, "DAG node is not in the current snapshot");
            };
            let mut fields = vec![
                ui::field_row(p, "Project", project.clone()),
                ui::field_row(p, "Node", id.clone()),
                ui::field_row(p, "Type", node.kind.clone()),
                ui::field_row(p, "Title", node.title.clone()),
                ui::field_row(p, "Label", node.label.clone()),
                ui::field_row(p, "State", node.state.clone()),
                ui::field_row(p, "Phase", node.phase.clone()),
                ui::field_row(p, "Layer", node.layer.to_string()),
                ui::field_row(p, "Row", node.row.to_string()),
                ui::field_row(p, "Cyclic", node.cyclic.to_string()),
                ui::field_row(p, "Missing", node.missing.to_string()),
            ];
            let incoming = graph
                .edges
                .iter()
                .filter(|e| e.to == *id)
                .map(|e| format!("{} ({})", e.from, e.kind))
                .collect::<Vec<_>>();
            let outgoing = graph
                .edges
                .iter()
                .filter(|e| e.from == *id)
                .map(|e| format!("{} ({})", e.to, e.kind))
                .collect::<Vec<_>>();
            fields.push(ui::field_row(p, "Depends on", incoming.join(", ")));
            fields.push(ui::field_row(p, "Unblocks", outgoing.join(", ")));
            fields.push(ui::section_title(p, "Graph"));
            fields.push(ui::block(
                p,
                "DAG text projection",
                &dag::text_summary(graph),
                true,
            ));
            let state_label = if node.cyclic {
                format!("{} · cyclic", node.state)
            } else if node.missing {
                format!("{} · missing", node.state)
            } else {
                node.state.clone()
            };
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(header::<H>(
                    p,
                    format!("{} · {}", node.kind, id),
                    format!("{project} · DAG node"),
                    state_label,
                ))
                .child(ui::divider(p))
                .child(body::<H>(p, fields))
        }
        DetailTarget::Notice { key } => {
            let Some(notice) = array(snapshot, "notices")
                .iter()
                .find(|n| field(n, "keyId") == key)
            else {
                return ui::empty_state(p, "Notice is not in the current snapshot");
            };
            let summary = NoticeSummary::from_value(notice);
            let target = notice_target(notice);
            let mut fields = vec![
                ui::field_row(p, "Key", summary.key_id.clone()),
                ui::field_row(p, "Project", summary.project.clone()),
                ui::field_row(
                    p,
                    "Object",
                    format!("{} {}", summary.object_type, summary.object_id),
                ),
                ui::field_row(p, "Event", summary.event.clone()),
                ui::field_row(p, "Revision", summary.revision.clone()),
                ui::field_row(p, "Summary", summary.summary.clone()),
                ui::field_row(p, "Target", summary.target_label()),
                ui::field_row(p, "Created", field(notice, "createdAt")),
                ui::field_row(p, "Stale", summary.stale.to_string()),
            ];
            if let Some(target) = target.clone() {
                let target_key = target.key();
                fields.push(ui::section_title(p, "Open guarded item"));
                let target_label = format!("Open {target_key}");
                fields.push(ui::button::<H>(
                    p,
                    "dashboard-open-notice-target",
                    target_label,
                    true,
                    move |s, tx| {
                        selection::open_notice_target(s, target.clone(), tx);
                    },
                ));
            }
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(header::<H>(
                    p,
                    summary.summary.clone(),
                    format!("durable notice · {}", summary.project),
                    if summary.stale {
                        "stale".into()
                    } else {
                        summary.event.clone()
                    },
                ))
                .child(ui::divider(p))
                .child(body::<H>(p, fields))
        }
        DetailTarget::Run { project, run_id } => {
            let Some(run) = array(snapshot, "runRecords")
                .iter()
                .find(|run| field(run, "runId") == run_id)
            else {
                return ui::empty_state(p, "Run record is not in the current snapshot");
            };
            let status = crate::stream::run_status(run);
            let mut fields = vec![
                ui::field_row(p, "Run", run_id.clone()),
                ui::field_row(p, "Project / task", format!("{project}/{}", field(run, "taskId"))),
                ui::field_row(p, "Harness", field(run, "harness")),
                ui::field_row(p, "Model", field(run, "model")),
                ui::field_row(p, "Effort", field(run, "effort")),
                ui::field_row(p, "Kind", field(run, "kind")),
                ui::field_row(p, "Pool", field(run, "pool")),
                ui::field_row(p, "Status", field(run, "status")),
                ui::field_row(p, "Outcome", status.clone()),
                ui::field_row(p, "Verified", flag(run, "verified").to_string()),
                ui::field_row(p, "Base", field(run, "base")),
                ui::field_row(p, "Head", field(run, "head")),
                ui::field_row(p, "Branch", field(run, "branch")),
                ui::field_row(p, "Worktree", field(run, "worktree")),
                ui::field_row(p, "Session", field(run, "sessionId")),
                ui::field_row(p, "Started", field(run, "startedAt")),
                ui::field_row(p, "Finished", field(run, "finishedAt")),
                ui::field_row(p, "Last event", field(run, "lastEvent")),
            ];
            fields.push(ui::section_title(p, "Redacted run log"));
            let events = array(run, "events");
            let log = format_run_events(events, None, None);
            if log.is_empty() {
                fields.push(ui::empty_state(p, "No events recorded for this run."));
            } else {
                fields.push(ui::block(p, "Events (redacted)", &log, true));
            }
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(header::<H>(
                    p,
                    format!("Run {run_id}"),
                    format!("{project} · {} · {}", field(run, "harness"), field(run, "kind")),
                    status,
                ))
                .child(ui::divider(p))
                .child(body::<H>(p, fields))
        }
    }
}

fn protocol_subtitle(_p: &Pal, project: &str, kind: &str) -> String {
    format!("{project} · {kind}")
}

fn format_run_events(
    events: &[Value],
    max_events: Option<usize>,
    max_detail_chars: Option<usize>,
) -> String {
    let filtered: Vec<&Value> = events
        .iter()
        .filter(|event| !field(event, "summary").trim().is_empty() || !field(event, "detail").trim().is_empty())
        .collect();
    let start = max_events.map_or(0, |limit| filtered.len().saturating_sub(limit));
    filtered[start..]
        .iter()
        .map(|event| {
            let kind = field(event, "kind");
            let summary = field(event, "summary");
            let raw_detail = field(event, "detail");
            let detail = match max_detail_chars {
                Some(limit) if raw_detail.chars().count() > limit => {
                    let mut clipped: String = raw_detail.chars().take(limit).collect();
                    clipped.push('…');
                    clipped
                }
                _ => raw_detail.to_owned(),
            };
            if !detail.is_empty() && detail != summary {
                format!("[{kind}] {summary}\n  {detail}")
            } else {
                format!("[{kind}] {summary}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn task_output_section<H: AgentDashboardHost + 'static>(
    p: &Pal,
    snapshot: &Value,
    project: &str,
    id: &str,
    task: &Value,
) -> Option<El> {
    let task_state = field(task, "state");
    let task_run_id = field(task, "runId");
    let matching: Vec<&Value> = array(snapshot, "runRecords")
        .iter()
        .filter(|run| field(run, "project") == project && field(run, "taskId") == id)
        .collect();
    let selected_run = if !task_run_id.is_empty() {
        matching
            .iter()
            .copied()
            .find(|run| field(run, "runId") == task_run_id)
            .or_else(|| matching.last().copied())
    } else {
        matching.last().copied()
    };
    let show_empty = matches!(
        task_state,
        "RUNNING" | "REVIEW" | "DONE" | "FAILED" | "BLOCKED" | "SUBMITTED"
    );
    if selected_run.is_none() && !show_empty {
        return None;
    }
    let mut section = col()
        .key("dashboard-task-output")
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .child(ui::section_title(p, "Agent output"));
    let last_event = field(task, "lastEvent");
    if let Some(run) = selected_run {
        let run_id = field(run, "runId").to_owned();
        let meta_parts: Vec<&str> = [field(run, "harness"), field(run, "model"), field(run, "status")]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        let mut header_text = meta_parts.join(" · ");
        if matching.len() > 1 {
            header_text.push_str(&format!(" ({} runs)", matching.len()));
        }
        let target_project = project.to_owned();
        let target_run_id = run_id.clone();
        section = section.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(header_text)
                        .font(ui::META)
                        .color(p.muted)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(ui::button::<H>(
                    p,
                    "dashboard-open-task-run",
                    "Open run log",
                    false,
                    move |s, tx| {
                        selection::open_notice_target(
                            s,
                            DetailTarget::Run {
                                project: target_project.clone(),
                                run_id: target_run_id.clone(),
                            },
                            tx,
                        );
                    },
                )),
        );
        let events = array(run, "events");
        let latest_result = events.iter().rev().find(|ev| {
            field(ev, "kind") == "result"
                && (!field(ev, "detail").trim().is_empty() || !field(ev, "summary").trim().is_empty())
        });
        if let Some(res) = latest_result {
            let res_text = if !field(res, "detail").trim().is_empty() {
                field(res, "detail")
            } else {
                field(res, "summary")
            };
            section = section.child(ui::block(p, "Latest output", res_text, false));
        }
        let activity = format_run_events(events, Some(30), Some(500));
        if !activity.is_empty() {
            section = section.child(ui::block(p, "Run activity (redacted)", &activity, true));
        } else if field(run, "status") == "running" || task_state == "RUNNING" {
            section = section.child(ui::empty_state(p, "Run started. Waiting for agent output…"));
        } else if !last_event.is_empty() {
            section = section.child(ui::block(p, "Last event", last_event, true));
        } else {
            section = section.child(ui::empty_state(p, "No events recorded for this run."));
        }
    } else if !last_event.is_empty() {
        section = section.child(ui::block(p, "Last event", last_event, true));
    } else if task_state == "RUNNING" {
        section = section.child(ui::empty_state(p, "Run in progress. Waiting for run log…"));
    } else {
        section = section.child(ui::empty_state(p, "No stored run record for this task."));
    }
    Some(section)
}

fn text_num(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or(0)
}
