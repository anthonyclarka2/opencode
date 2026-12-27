//! Read-only projection helpers over the `agent-dashboard` snapshot JSON.

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lens {
    Browse,
    Queue,
    NeedsMe,
    Portfolio,
    Ready,
    Running,
    Waiting,
    Backlog,
    Completed,
    Dag,
    Features,
    Plans,
    Notices,
}

impl Lens {
    pub const ALL: [Lens; 13] = [
        Lens::Browse,
        Lens::Queue,
        Lens::NeedsMe,
        Lens::Portfolio,
        Lens::Ready,
        Lens::Running,
        Lens::Waiting,
        Lens::Backlog,
        Lens::Completed,
        Lens::Dag,
        Lens::Features,
        Lens::Plans,
        Lens::Notices,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Lens::Browse => "Browse",
            Lens::Queue => "Queue",
            Lens::NeedsMe => "Needs me",
            Lens::Portfolio => "Portfolio",
            Lens::Ready => "Ready",
            Lens::Running => "Running",
            Lens::Waiting => "Waiting",
            Lens::Backlog => "Backlog",
            Lens::Completed => "Completed",
            Lens::Dag => "DAG",
            Lens::Features => "Features",
            Lens::Plans => "Plans",
            Lens::Notices => "Notices",
        }
    }

    pub fn is_secondary(self) -> bool {
        self != Lens::Browse
    }

    pub fn next(self) -> Lens {
        let i = Self::ALL.iter().position(|l| *l == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    pub fn previous(self) -> Lens {
        let i = Self::ALL.iter().position(|l| *l == self).unwrap_or(0);
        Self::ALL[(i + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DetailTarget {
    Project { project: String },
    Phase { project: String, phase: String },
    Task { project: String, id: String },
    Planning { project: String, id: String },
    Feature { id: String },
    DagNode { project: String, id: String },
    Notice { key: String },
    Run { project: String, run_id: String },
}

impl DetailTarget {
    pub fn key(&self) -> String {
        match self {
            DetailTarget::Project { project } => format!("dashboard-project-{project}"),
            DetailTarget::Phase { project, phase } => format!("dashboard-phase-{project}-{phase}"),
            DetailTarget::Task { project, id } => format!("dashboard-task-{project}-{id}"),
            DetailTarget::Planning { project, id } => format!("dashboard-planning-{project}-{id}"),
            DetailTarget::Feature { id } => format!("dashboard-feature-{id}"),
            DetailTarget::DagNode { project, id } => format!("dashboard-dag-{project}-{id}"),
            DetailTarget::Notice { key } => format!("dashboard-notice-{key}"),
            DetailTarget::Run { run_id, .. } => format!("dashboard-run-{run_id}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct LensRow {
    pub project: String,
    pub kind: &'static str,
    pub id: String,
    pub title: String,
    pub state: String,
    pub revision: String,
    pub blocker: String,
    pub target: DetailTarget,
}

pub fn array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

pub fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub fn project_names(snapshot: &Value) -> Vec<String> {
    array(snapshot, "projects")
        .iter()
        .map(|p| text(p, "name").to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

pub fn phase_ids(snapshot: &Value, project: &str) -> Vec<String> {
    array(snapshot, "phases")
        .iter()
        .filter(|p| text(p, "project") == project)
        .map(|p| text(p, "phaseId").to_owned())
        .filter(|id| !id.is_empty())
        .collect()
}

pub fn task_ids(snapshot: &Value, project: &str, phase: &str) -> Vec<String> {
    array(snapshot, "tasks")
        .iter()
        .filter(|t| text(t, "project") == project && text(t, "phaseId") == phase)
        .map(|t| text(t, "id").to_owned())
        .filter(|id| !id.is_empty())
        .collect()
}

pub fn task_by_id<'a>(snapshot: &'a Value, project: &str, id: &str) -> Option<&'a Value> {
    array(snapshot, "tasks")
        .iter()
        .find(|t| text(t, "project") == project && text(t, "id") == id)
}

pub fn phase_by_id<'a>(snapshot: &'a Value, project: &str, id: &str) -> Option<&'a Value> {
    array(snapshot, "phases")
        .iter()
        .find(|p| text(p, "project") == project && text(p, "phaseId") == id)
}

pub fn project_by_name<'a>(snapshot: &'a Value, name: &str) -> Option<&'a Value> {
    array(snapshot, "projects")
        .iter()
        .find(|p| text(p, "name") == name)
}

fn expand_home(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !home.is_empty() {
            return format!("{}/{}", home.trim_end_matches(['/', '\\']), rest);
        }
    }
    path.to_owned()
}

fn project_for_feature(snapshot: &Value, feature: &Value) -> String {
    let file = expand_home(text(feature, "featuresFile"));
    if !file.is_empty()
        && let Some(project) = array(snapshot, "projects").iter().find(|p| {
            let raw = expand_home(text(p, "path"));
            let path = raw.trim_end_matches(['/', '\\']);
            !path.is_empty()
                && (file == path
                    || file
                        .strip_prefix(path)
                        .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('\\')))
        })
    {
        return text(project, "name").to_owned();
    }
    String::new()
}

pub fn phase_approved(phase: &Value) -> bool {
    flag(phase, "parentApproved") || text(phase, "phaseStatus") == "APPROVED"
}

pub fn phase_display_status(phase: &Value) -> &str {
    let status = text(phase, "phaseStatus");
    if (status.is_empty() || status == "PENDING") && flag(phase, "parentApproved") {
        "APPROVED"
    } else if status.is_empty() {
        "PENDING"
    } else {
        status
    }
}

fn phase_state(phase: &Value) -> String {
    let status = text(phase, "phaseStatus");
    let review = text(phase, "phaseReviewState");
    if (status.is_empty() || status == "PENDING") && flag(phase, "parentApproved") {
        return "approved".into();
    }
    match (status, review) {
        ("APPROVED", _) => "approved".into(),
        ("REVIEW", "ready") => "review-ready".into(),
        ("REVIEW", "running") => "reviewing".into(),
        ("REVIEW", "failed") => "review-failed".into(),
        ("REVIEW", _) => "review-pending".into(),
        ("CHANGES_REQUESTED", _) => "changes-requested".into(),
        ("", _) => "pending".into(),
        (other, _) => other.to_ascii_lowercase(),
    }
}

fn task_state(task: &Value) -> String {
    match text(task, "state") {
        "DONE" => {
            if matches!(
                text(task, "prState").to_ascii_lowercase().as_str(),
                "merged"
            ) && !text(task, "mergeCommit").is_empty()
            {
                "merged".into()
            } else if matches!(text(task, "accessMode"), "contributor") {
                "unverified".into()
            } else {
                "completed".into()
            }
        }
        "CANCELLED" => "cancelled".into(),
        "RUNNING" => "active".into(),
        "REVIEW" => "review".into(),
        "QUEUED" => "queued".into(),
        "DRAFT" => "draft".into(),
        "FAILED" => "failed".into(),
        "BLOCKED" => "blocked".into(),
        "SUBMITTED" => "submitted".into(),
        other => other.to_ascii_lowercase(),
    }
}

fn planning_state(packet: &Value) -> String {
    let review = text(packet, "reviewState");
    let decision = packet.get("decision").filter(|d| !d.is_null());
    match (review, decision) {
        ("ready", None) => "decision".into(),
        ("running", _) => "active".into(),
        ("pending" | "failed" | "interrupted", _) => "waiting".into(),
        (_, Some(d)) if text(d, "outcome") == "request-changes" => "decision".into(),
        ("ready", Some(_)) => "completed".into(),
        _ => "unknown".into(),
    }
}

fn valid_approval_digest(task: &Value) -> bool {
    let digest = text(task, "approvalDigest");
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
}

fn capacity_blocker(snapshot: &Value, task: &Value) -> String {
    if let Some(wait) = task.get("capacityWait").and_then(Value::as_str)
        && !wait.is_empty()
    {
        return format!("Waiting for {wait}");
    }
    if text(task, "state") != "QUEUED" || !valid_approval_digest(task) || !flag(task, "parentApproved") {
        return String::new();
    }
    let harness = text(task, "harness");
    let pref = text(task, "prefHarness");
    let pool = text(task, "pool");
    let running: Vec<&Value> = array(snapshot, "tasks")
        .iter()
        .filter(|item| text(item, "state") == "RUNNING")
        .collect();
    let pool_cap = match pool {
        "agy-gemini" | "agy-review" | "qwen-local" => Some((pool, 1usize)),
        _ => None,
    };
    if let Some((name, cap)) = pool_cap {
        let count = running.iter().filter(|item| text(item, "pool") == name).count();
        if count >= cap {
            return format!("Waiting for {name} slot");
        }
    }
    let target_harness = if !harness.is_empty() {
        harness
    } else if !pref.is_empty() && pref != "auto" {
        pref
    } else {
        ""
    };
    let cap = match target_harness {
        "agy" => Some(2usize),
        "codex" | "opencode" => Some(1),
        _ => None,
    };
    if let Some(cap) = cap {
        let count = running
            .iter()
            .filter(|item| {
                let item_harness = text(item, "harness");
                let item_pref = text(item, "prefHarness");
                item_harness == target_harness
                    || (item_harness.is_empty()
                        && (item_pref == target_harness
                            || (text(item, "pool").is_empty() && target_harness == "opencode")))
            })
            .count();
        if count >= cap {
            return format!("Waiting for {target_harness} slot");
        }
    }
    String::new()
}

fn dag_blocker(snapshot: &Value, project: &str, id: &str) -> String {
    let mut blockers = Vec::new();
    for graph in array(snapshot, "dags")
        .iter()
        .filter(|graph| text(graph, "project") == project)
    {
        for edge in array(graph, "edges") {
            let kind = text(edge, "kind");
            if kind != "task" && kind != "DEPENDS" && kind != "depends" {
                continue;
            }
            if text(edge, "to") != id {
                continue;
            }
            let from = text(edge, "from");
            if from.is_empty() {
                continue;
            }
            let source_done = array(graph, "nodes")
                .iter()
                .find(|node| text(node, "id") == from)
                .is_some_and(|node| text(node, "state") == "DONE");
            if !source_done {
                blockers.push(from.to_owned());
            }
        }
    }
    blockers.sort();
    blockers.dedup();
    if blockers.is_empty() {
        String::new()
    } else {
        format!("Blocked by {}", blockers.join(", "))
    }
}

fn task_blocker(snapshot: &Value, task: &Value) -> String {
    let state = text(task, "state");
    let project = project_by_name(snapshot, text(task, "project"));
    if let Some(project) = project
        && !flag(project, "available")
    {
        let reason = text(project, "unavailableReason");
        return if reason.is_empty() {
            "Project unavailable".into()
        } else {
            format!("Project unavailable: {reason}")
        };
    }
    if state == "SUBMITTED" {
        return "Awaiting PR reconciliation".into();
    }
    if state == "BLOCKED" {
        return "Resolve blocker".into();
    }
    if state == "FAILED" {
        return "Inspect failure".into();
    }
    let parent = if flag(task, "parentApproved") {
        String::new()
    } else if matches!(state, "DRAFT" | "QUEUED" | "RUNNING" | "REVIEW") {
        "Parent phase is not approved".into()
    } else {
        String::new()
    };
    if !parent.is_empty() {
        return parent;
    }
    if matches!(state, "DRAFT" | "QUEUED") && text(task, "approvalDigest").is_empty() {
        return "Awaiting approval for current inputs".into();
    }
    if matches!(state, "DRAFT" | "QUEUED")
        && !text(task, "approvalDigest").is_empty()
        && !valid_approval_digest(task)
    {
        return "Approval digest is stale or invalid".into();
    }
    let capacity = capacity_blocker(snapshot, task);
    if !capacity.is_empty() {
        return capacity;
    }
    dag_blocker(snapshot, text(task, "project"), text(task, "id"))
}

impl LensRow {
    fn new(
        project: &str,
        kind: &'static str,
        id: &str,
        title: &str,
        state: &str,
        target: DetailTarget,
    ) -> Self {
        Self {
            project: project.to_owned(),
            kind,
            id: id.to_owned(),
            title: title.to_owned(),
            state: state.to_owned(),
            revision: String::new(),
            blocker: String::new(),
            target,
        }
    }

    fn revision(mut self, revision: &str) -> Self {
        self.revision = revision.to_owned();
        self
    }

    fn blocker(mut self, blocker: &str) -> Self {
        self.blocker = blocker.to_owned();
        self
    }
}

fn phase_rows(snapshot: &Value) -> Vec<LensRow> {
    array(snapshot, "phases")
        .iter()
        .map(|phase| {
            let project = text(phase, "project");
            let id = text(phase, "phaseId");
            LensRow::new(
                project,
                "phase",
                id,
                &format!("Phase {id}"),
                &phase_state(phase),
                DetailTarget::Phase {
                    project: project.to_owned(),
                    phase: id.to_owned(),
                },
            )
            .revision(text(phase, "revision"))
        })
        .collect()
}

fn task_rows(snapshot: &Value) -> Vec<LensRow> {
    array(snapshot, "tasks")
        .iter()
        .map(|task| {
            let project = text(task, "project");
            let id = text(task, "id");
            LensRow::new(
                project,
                "task",
                id,
                text(task, "title"),
                &task_state(task),
                DetailTarget::Task {
                    project: project.to_owned(),
                    id: id.to_owned(),
                },
            )
            .revision(text(task, "revision"))
            .blocker(&task_blocker(snapshot, task))
        })
        .collect()
}

fn planning_rows(snapshot: &Value) -> Vec<LensRow> {
    array(snapshot, "planningPackets")
        .iter()
        .map(|packet| {
            let project = text(packet, "project");
            let id = text(packet, "packetId");
            let revision = format!(
                "{}|{}",
                text(packet, "draftHash"),
                text(packet, "attemptId")
            );
            let blocker = if planning_state(packet) == "waiting" {
                "Reviewer unavailable"
            } else {
                ""
            };
            LensRow::new(
                project,
                "planning",
                id,
                &format!("Planning {} {}", text(packet, "kind"), id),
                &planning_state(packet),
                DetailTarget::Planning {
                    project: project.to_owned(),
                    id: id.to_owned(),
                },
            )
            .revision(&revision)
            .blocker(blocker)
        })
        .collect()
}

fn feature_rows(snapshot: &Value) -> Vec<LensRow> {
    let names = project_names(snapshot);
    array(snapshot, "features")
        .iter()
        .map(|feature| {
            let matched = project_for_feature(snapshot, feature);
            let project = if matched.is_empty() {
                names.first().cloned().unwrap_or_default()
            } else {
                matched
            };
            let id = text(feature, "id");
            let blocker = if flag(feature, "staleInputs") {
                "Stale inputs"
            } else {
                ""
            };
            LensRow::new(
                &project,
                "feature",
                id,
                text(feature, "title"),
                text(feature, "status"),
                DetailTarget::Feature { id: id.to_owned() },
            )
            .blocker(blocker)
        })
        .collect()
}

fn dag_rows(snapshot: &Value) -> Vec<LensRow> {
    let mut rows = Vec::new();
    for graph in array(snapshot, "dags") {
        let project = text(graph, "project");
        for node in array(graph, "nodes") {
            let id = text(node, "id");
            let state = if flag(node, "cyclic") {
                format!("{} · cyclic", text(node, "state"))
            } else if flag(node, "missing") {
                format!("{} · missing", text(node, "state"))
            } else {
                text(node, "state").to_owned()
            };
            rows.push(LensRow::new(
                project,
                "dag",
                id,
                &format!("{} {} · {}", text(node, "type"), id, text(node, "title")),
                &state,
                DetailTarget::DagNode {
                    project: project.to_owned(),
                    id: id.to_owned(),
                },
            ));
        }
    }
    rows
}

pub fn notice_rows(snapshot: &Value) -> Vec<LensRow> {
    array(snapshot, "notices")
        .iter()
        .map(|notice| {
            let project = text(notice, "project");
            let key = text(notice, "keyId");
            let object_id = text(notice, "objectId");
            let blocker = if flag(notice, "stale") {
                "Stale notice"
            } else {
                ""
            };
            LensRow::new(
                project,
                "notice",
                object_id,
                text(notice, "summary"),
                text(notice, "event"),
                DetailTarget::Notice {
                    key: key.to_owned(),
                },
            )
            .revision(text(notice, "revision"))
            .blocker(blocker)
        })
        .collect()
}

pub fn lens_rows(snapshot: &Value, lens: Lens) -> Vec<LensRow> {
    match lens {
        Lens::Browse | Lens::Queue => Vec::new(),
        Lens::NeedsMe => {
            let mut rows = Vec::new();
            for phase in phase_rows(snapshot) {
                if matches!(
                    phase.state.as_str(),
                    "review-ready" | "review-pending" | "review-failed" | "changes-requested"
                ) {
                    rows.push(phase);
                }
            }
            rows.extend(
                planning_rows(snapshot)
                    .into_iter()
                    .filter(|row| row.state == "decision"),
            );
            rows.extend(
                task_rows(snapshot)
                    .into_iter()
                    .filter(|row| matches!(row.state.as_str(), "review" | "failed" | "submitted")),
            );
            rows
        }
        Lens::Portfolio => {
            let mut rows = phase_rows(snapshot);
            rows.extend(task_rows(snapshot));
            rows.extend(planning_rows(snapshot));
            rows
        }
        Lens::Ready => task_rows(snapshot)
            .into_iter()
            .filter(|row| row.state == "queued" && row.blocker.is_empty())
            .collect(),
        Lens::Running => task_rows(snapshot)
            .into_iter()
            .filter(|row| row.state == "active")
            .collect(),
        Lens::Waiting => task_rows(snapshot)
            .into_iter()
            .filter(|row| {
                matches!(row.state.as_str(), "blocked" | "submitted")
                    || (row.state == "queued" && !row.blocker.is_empty())
            })
            .collect(),
        Lens::Backlog => task_rows(snapshot)
            .into_iter()
            .filter(|row| {
                matches!(row.state.as_str(), "draft")
                    || (row.state == "queued" && !row.blocker.is_empty())
            })
            .collect(),
        Lens::Completed => task_rows(snapshot)
            .into_iter()
            .filter(|row| {
                matches!(
                    row.state.as_str(),
                    "completed" | "merged" | "unverified" | "cancelled"
                )
            })
            .collect(),
        Lens::Dag => dag_rows(snapshot),
        Lens::Features => feature_rows(snapshot),
        Lens::Plans => planning_rows(snapshot),
        Lens::Notices => notice_rows(snapshot),
    }
}

/// Convert a notice's `target` into the guarded detail/selection target.
pub fn notice_target(notice: &Value) -> Option<DetailTarget> {
    let target = notice.get("target")?;
    let project = text(target, "project");
    let object_id = text(notice, "objectId");
    let id = {
        let target_id = text(target, "id");
        if target_id.is_empty() {
            object_id
        } else {
            target_id
        }
    };
    match text(target, "kind") {
        "task-detail" | "task-editor" | "submission-preview" | "pr-evidence"
            if !project.is_empty() && !id.is_empty() =>
        {
            Some(DetailTarget::Task {
                project: project.to_owned(),
                id: id.to_owned(),
            })
        }
        "phase" if !project.is_empty() => {
            let pid = {
                let p = text(target, "phaseId");
                if p.is_empty() { id } else { p }
            };
            Some(DetailTarget::Phase {
                project: project.to_owned(),
                phase: pid.to_owned(),
            })
        }
        "planning-review" if !project.is_empty() => {
            let pid = {
                let p = text(target, "packetId");
                if p.is_empty() { id } else { p }
            };
            Some(DetailTarget::Planning {
                project: project.to_owned(),
                id: pid.to_owned(),
            })
        }
        "feature" => {
            let fid = {
                let f = text(target, "featureId");
                if f.is_empty() { id } else { f }
            };
            (!fid.is_empty()).then(|| DetailTarget::Feature { id: fid.to_owned() })
        }
        _ => None,
    }
}
