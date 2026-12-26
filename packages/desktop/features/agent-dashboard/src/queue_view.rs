//! Queue management view (`UI9-T3`): sort/group, reorder, tags, pause, `qwen4` badges, blockers.

use std::collections::BTreeMap;

use opencode_ui::palette::Pal;
use rune::{El, Tx, col, el, row, text};
use serde_json::Value;

use crate::host::AgentDashboardHost;
use crate::model::{DetailTarget, array, flag, task_by_id, text as field};
use crate::state::{Event, apply_effect, step};
use crate::{detail, laser, ui};

/// Queue sort modes persisted in `WorkspaceState::queue_ui`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum QueueSort {
    #[default]
    Priority,
    Phase,
    Project,
    Duration,
    Age,
}

impl QueueSort {
    pub const ALL: [QueueSort; 5] = [
        Self::Priority,
        Self::Phase,
        Self::Project,
        Self::Duration,
        Self::Age,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Priority => "Priority",
            Self::Phase => "Phase",
            Self::Project => "Project",
            Self::Duration => "Duration",
            Self::Age => "Age",
        }
    }
}

/// Queue grouping modes persisted in `WorkspaceState::queue_ui`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum QueueGroup {
    #[default]
    None,
    Project,
    Phase,
    Priority,
}

impl QueueGroup {
    pub const ALL: [QueueGroup; 4] = [Self::None, Self::Project, Self::Phase, Self::Priority];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Flat",
            Self::Project => "Project",
            Self::Phase => "Phase",
            Self::Priority => "Priority",
        }
    }
}

/// Inline `:TASK_TAGS:` supported by Phase 9 `qwen4` / timeout routing.
pub const TASK_TAGS: [&str; 4] = [
    "low-priority",
    "low-complexity",
    "short-task",
    "long-task",
];

/// Local interactive Queue view state held inside `WorkspaceState` (zero `state.rs` / `App` bloat).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueueUiState {
    pub sort: QueueSort,
    pub group: QueueGroup,
    pub queue_paused: bool,
    pub paused_tasks: Vec<String>,
    pub priority_overrides: BTreeMap<String, String>,
    pub tag_overrides: BTreeMap<String, Vec<String>>,
    pub order_override: Vec<String>,
    pub status_message: String,
}

impl QueueUiState {
    fn task_key(project: &str, id: &str) -> String {
        format!("{project}/{id}")
    }

    pub fn is_paused(&self, project: &str, id: &str, task: &Value) -> bool {
        let key = Self::task_key(project, id);
        if self.paused_tasks.iter().any(|k| k == &key) {
            return true;
        }
        flag(task, "queuePaused") || field(task, "state") == "PAUSED"
    }

    pub fn priority_of<'a>(&'a self, project: &str, id: &str, task: &'a Value) -> &'a str {
        let key = Self::task_key(project, id);
        if let Some(ov) = self.priority_overrides.get(&key) {
            return ov.as_str();
        }
        let raw = field(task, "queuePriority");
        if raw.is_empty() { "normal" } else { raw }
    }

    pub fn tags_of(&self, project: &str, id: &str, task: &Value) -> Vec<String> {
        let key = Self::task_key(project, id);
        if let Some(ov) = self.tag_overrides.get(&key) {
            return ov.clone();
        }
        task.get("taskTags")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn priority_weight(priority: &str) -> u8 {
    match priority {
        "urgent" => 0,
        "high" => 1,
        "normal" => 2,
        "low" => 3,
        _ => 4,
    }
}

fn blocker_ids(snapshot: &Value, project: &str, task: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for key in ["blockerRef", "blockedBy"] {
        if let Some(s) = task.get(key).and_then(Value::as_str)
            && !s.trim().is_empty()
        {
            for part in s.split(',') {
                let id = part.trim();
                if !id.is_empty() && !out.iter().any(|x: &String| x == id) {
                    out.push(id.to_owned());
                }
            }
        }
    }
    if let Some(arr) = task.get("blockedBy").and_then(Value::as_array) {
        for item in arr.iter().filter_map(Value::as_str) {
            if !item.trim().is_empty() && !out.iter().any(|x| x == item.trim()) {
                out.push(item.trim().to_owned());
            }
        }
    }
    if out.is_empty() {
        let id = field(task, "id");
        for node in array(snapshot, "dags") {
            if field(node, "project") == project && field(node, "id") == id {
                for dep in array(node, "blockedBy") {
                    if let Some(d) = dep.as_str()
                        && !d.is_empty()
                        && !out.iter().any(|x| x == d)
                    {
                        out.push(d.to_owned());
                    }
                }
            }
        }
    }
    out
}

fn incomplete_blocker(snapshot: &Value, project: &str, task: &Value) -> Option<String> {
    blocker_ids(snapshot, project, task).into_iter().find(|dep| {
        task_by_id(snapshot, project, dep)
            .is_some_and(|t| !matches!(field(t, "state"), "DONE" | "MERGED" | "CANCELLED"))
    })
}

fn qwen_routed(tags: &[String], task: &Value) -> bool {
    field(task, "pool") == "qwen-local"
        || tags
            .iter()
            .any(|t| t == "low-complexity" || t == "low-priority")
}

struct QueueEntry {
    key: String,
    project: String,
    phase: String,
    id: String,
    title: String,
    state: String,
    priority: String,
    rank: i64,
    paused: bool,
    tags: Vec<String>,
    qwen: bool,
    blocker: Option<String>,
    duration_secs: i64,
    age_order: usize,
}

fn collect_entries(snapshot: &Value, ui_state: &QueueUiState) -> Vec<QueueEntry> {
    let mut entries = Vec::new();
    for (idx, task) in array(snapshot, "tasks").iter().enumerate() {
        let state = field(task, "state");
        if matches!(state, "DONE" | "MERGED" | "CANCELLED") {
            continue;
        }
        let project = field(task, "project").to_owned();
        let phase = field(task, "phaseId").to_owned();
        let id = field(task, "id").to_owned();
        let key = QueueUiState::task_key(&project, &id);
        let priority = ui_state.priority_of(&project, &id, task).to_owned();
        let paused = ui_state.is_paused(&project, &id, task);
        let tags = ui_state.tags_of(&project, &id, task);
        let qwen = qwen_routed(&tags, task);
        let blocker = incomplete_blocker(snapshot, &project, task);
        let rank = task
            .get("queueRank")
            .and_then(Value::as_i64)
            .unwrap_or((idx + 1) as i64 * 10);
        let duration_secs = if tags.iter().any(|t| t == "short-task") {
            300
        } else if tags.iter().any(|t| t == "long-task") {
            3600
        } else {
            1200
        };
        entries.push(QueueEntry {
            key,
            project,
            phase,
            id,
            title: field(task, "title").to_owned(),
            state: if paused { "PAUSED" } else { state }.to_owned(),
            priority,
            rank,
            paused,
            tags,
            qwen,
            blocker,
            duration_secs,
            age_order: idx,
        });
    }

    if !ui_state.order_override.is_empty() && ui_state.sort == QueueSort::Priority {
        entries.sort_by_key(|e| {
            let manual = ui_state
                .order_override
                .iter()
                .position(|k| k == &e.key)
                .unwrap_or(usize::MAX / 2);
            (
                manual,
                e.paused,
                priority_weight(&e.priority),
                e.rank,
                e.key.clone(),
            )
        });
        return entries;
    }

    entries.sort_by(|a, b| {
        let ord = match ui_state.sort {
            QueueSort::Priority => a
                .paused
                .cmp(&b.paused)
                .then_with(|| priority_weight(&a.priority).cmp(&priority_weight(&b.priority)))
                .then_with(|| a.rank.cmp(&b.rank)),
            QueueSort::Phase => a
                .project
                .cmp(&b.project)
                .then_with(|| a.phase.cmp(&b.phase))
                .then_with(|| a.rank.cmp(&b.rank)),
            QueueSort::Project => a
                .project
                .cmp(&b.project)
                .then_with(|| priority_weight(&a.priority).cmp(&priority_weight(&b.priority))),
            QueueSort::Duration => a.duration_secs.cmp(&b.duration_secs),
            QueueSort::Age => a.age_order.cmp(&b.age_order),
        };
        ord.then_with(|| a.key.cmp(&b.key))
    });
    entries
}

fn ensure_order(host: &mut dyn AgentDashboardHost, current: &[String]) {
    let order = &mut host.dashboard_mut().workspace.queue_ui.order_override;
    if order.is_empty() {
        *order = current.to_vec();
        return;
    }
    for k in current {
        if !order.contains(k) {
            order.push(k.clone());
        }
    }
    order.retain(|k| current.contains(k));
}

fn current_keys(host: &dyn AgentDashboardHost) -> Vec<String> {
    let state = host.dashboard();
    state
        .snapshot
        .as_ref()
        .map(|snap| {
            collect_entries(snap, &state.workspace.queue_ui)
                .into_iter()
                .map(|e| e.key)
                .collect()
        })
        .unwrap_or_default()
}

fn move_entry<H: AgentDashboardHost + 'static>(host: &mut H, key: &str, delta: isize, tx: &mut Tx) {
    let keys = current_keys(host);
    ensure_order(host, &keys);
    let order = &mut host.dashboard_mut().workspace.queue_ui.order_override;
    let Some(pos) = order.iter().position(|k| k == key) else {
        return;
    };
    let next = (pos as isize + delta).clamp(0, (order.len().saturating_sub(1)) as isize) as usize;
    if next != pos {
        let item = order.remove(pos);
        order.insert(next, item);
        host.dashboard_mut().workspace.queue_ui.status_message =
            format!("Moved {key} to position {}", next + 1);
        laser::trigger(
            host,
            tx,
            format!("dashboard-queue-up-{key}"),
            format!("dashboard-queue-row-{key}"),
        );
        tx.instant();
    }
}

fn send_to_top<H: AgentDashboardHost + 'static>(
    host: &mut H,
    project: &str,
    id: &str,
    priority: &str,
    source_key: &str,
    tx: &mut Tx,
) {
    let key = QueueUiState::task_key(project, id);
    if let Some(snap) = host.dashboard().snapshot.as_ref()
        && let Some(task) = task_by_id(snap, project, id)
        && let Some(blocker) = incomplete_blocker(snap, project, task)
    {
        host.dashboard_mut().workspace.queue_ui.status_message =
            format!("{id} is blocked by {blocker}; cannot promote past prerequisite");
        tx.instant();
        return;
    }
    let keys = current_keys(host);
    ensure_order(host, &keys);
    let q = &mut host.dashboard_mut().workspace.queue_ui;
    q.order_override.retain(|k| k != &key);
    q.order_override.insert(0, key.clone());
    q.priority_overrides.insert(key.clone(), priority.to_owned());
    q.sort = QueueSort::Priority;
    q.status_message = format!("Promoted {key} ({priority})");
    laser::trigger(host, tx, source_key, format!("dashboard-queue-row-{key}"));
    tx.instant();
}

fn toggle_tag(host: &mut dyn AgentDashboardHost, project: &str, id: &str, tag: &str, tx: &mut Tx) {
    let key = QueueUiState::task_key(project, id);
    let mut tags = host
        .dashboard()
        .snapshot
        .as_ref()
        .and_then(|s| task_by_id(s, project, id))
        .map(|t| host.dashboard().workspace.queue_ui.tags_of(project, id, t))
        .unwrap_or_default();
    if let Some(idx) = tags.iter().position(|t| t == tag) {
        tags.remove(idx);
    } else {
        tags.push(tag.to_owned());
    }
    let q = &mut host.dashboard_mut().workspace.queue_ui;
    q.tag_overrides.insert(key.clone(), tags);
    q.status_message = format!("Updated tags for {key}: toggled {tag}");
    tx.instant();
}

fn toggle_pause_task<H: AgentDashboardHost + 'static>(
    host: &mut H,
    project: &str,
    id: &str,
    tx: &mut Tx,
) {
    let key = QueueUiState::task_key(project, id);
    let q = &mut host.dashboard_mut().workspace.queue_ui;
    let paused = if let Some(idx) = q.paused_tasks.iter().position(|k| k == &key) {
        q.paused_tasks.remove(idx);
        false
    } else {
        q.paused_tasks.push(key.clone());
        true
    };
    q.status_message = if paused {
        format!("Paused {key} (slot released)")
    } else {
        format!("Resumed {key} to QUEUED")
    };
    laser::trigger(
        host,
        tx,
        format!("dashboard-queue-pause-{key}"),
        format!("dashboard-queue-row-{key}"),
    );
    tx.instant();
}

fn jump_to_task(host: &mut dyn AgentDashboardHost, project: &str, id: &str, tx: &mut Tx) {
    if host.dashboard().dirty_editor {
        host.dashboard_mut().workspace.queue_ui.status_message =
            "Save or discard dirty editor text before jumping".to_owned();
        tx.instant();
        return;
    }
    let effect = step(
        host.dashboard_mut(),
        Event::FocusTask {
            project: project.to_owned(),
            id: id.to_owned(),
        },
    );
    apply_effect(host, effect, tx);
}

fn tag_chip<H: AgentDashboardHost + 'static>(
    p: &Pal,
    project: &str,
    id: &str,
    tag: &str,
    active: bool,
) -> El {
    let pr = project.to_owned();
    let tid = id.to_owned();
    let tg = tag.to_owned();
    ui::button::<H>(
        p,
        format!("dashboard-queue-tag-{project}-{id}-{tag}"),
        tag,
        active,
        move |s, tx| toggle_tag(s, &pr, &tid, &tg, tx),
    )
}

fn queue_row<H: AgentDashboardHost + 'static>(p: &Pal, entry: &QueueEntry, selected: bool) -> El {
    let key = entry.key.clone();
    let pr_sel = entry.project.clone();
    let id_sel = entry.id.clone();
    let mut badges = row().gap(4.0).center_y().child(ui::badge(
        p,
        entry.state.clone(),
        entry.state == "RUNNING" || entry.state == "QUEUED",
    ));
    badges = badges.child(ui::badge(p, entry.priority.clone(), entry.priority == "urgent"));
    if entry.paused {
        badges = badges.child(ui::badge(p, "PAUSED", false));
    }
    if entry.qwen {
        badges = badges.child(ui::badge(p, "qwen4 local", true));
    }
    if let Some(blocker) = entry.blocker.as_deref() {
        let pr_b = entry.project.clone();
        let blk = blocker.to_owned();
        badges = badges.child(ui::button::<H>(
            p,
            format!("dashboard-queue-blocker-{}-{}", entry.project, entry.id),
            format!("Blocked by {blocker}"),
            false,
            move |s, tx| jump_to_task(s, &pr_b, &blk, tx),
        ));
    }

    let k_up = key.clone();
    let k_dn = key.clone();
    let pr_pri = entry.project.clone();
    let id_pri = entry.id.clone();
    let pr_top = entry.project.clone();
    let id_top = entry.id.clone();
    let pr_next = entry.project.clone();
    let id_next = entry.id.clone();
    let pr_pause = entry.project.clone();
    let id_pause = entry.id.clone();
    let src_top = format!("dashboard-queue-top-{key}");
    let src_next = format!("dashboard-queue-next-{key}");
    let src_pri = format!("dashboard-queue-prioritize-{key}");

    let actions = row()
        .gap(4.0)
        .center_y()
        .child(ui::button::<H>(
            p,
            format!("dashboard-queue-up-{key}"),
            "Up",
            false,
            move |s, tx| move_entry(s, &k_up, -1, tx),
        ))
        .child(ui::button::<H>(
            p,
            format!("dashboard-queue-down-{key}"),
            "Down",
            false,
            move |s, tx| move_entry(s, &k_dn, 1, tx),
        ))
        .child(ui::button::<H>(
            p,
            src_pri.clone(),
            "Prioritize",
            entry.priority == "high",
            move |s, tx| send_to_top(s, &pr_pri, &id_pri, "high", &src_pri, tx),
        ))
        .child(ui::button::<H>(
            p,
            src_top.clone(),
            "Send to Top",
            false,
            move |s, tx| send_to_top(s, &pr_top, &id_top, "high", &src_top, tx),
        ))
        .child(ui::button::<H>(
            p,
            src_next.clone(),
            "Run Next",
            entry.priority == "urgent",
            move |s, tx| send_to_top(s, &pr_next, &id_next, "urgent", &src_next, tx),
        ))
        .child(ui::button::<H>(
            p,
            format!("dashboard-queue-pause-{key}"),
            if entry.paused { "Resume" } else { "Pause Task" },
            entry.paused,
            move |s, tx| toggle_pause_task(s, &pr_pause, &id_pause, tx),
        ));

    let chips = TASK_TAGS.iter().map(|tag| {
        let active = entry.tags.iter().any(|t| t == *tag);
        tag_chip::<H>(p, &entry.project, &entry.id, tag, active)
    });

    col()
        .key(format!("dashboard-queue-row-{key}"))
        .w_full()
        .min_w(0.0)
        .gap(5.0)
        .px(10.0)
        .py(8.0)
        .radius(8.0)
        .fill(if selected { p.row_active } else { p.layer1 })
        .border(if selected { 1.0 } else { 0.5 }, if selected { p.accent } else { p.border })
        .child(
            row()
                .w_full()
                .min_w(0.0)
                .gap(8.0)
                .center_y()
                .on_press(move |s: &mut H, tx: &mut Tx| jump_to_task(s, &pr_sel, &id_sel, tx))
                .child(
                    text(format!("{} · {} · {}", entry.id, entry.title, entry.project))
                        .font(ui::BODY_MED)
                        .color(p.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(badges),
        )
        .child(
            el().w_full()
                .scroll_x()
                .scroll_x_wheel(true)
                .child(row().gap(4.0).center_y().child(actions)),
        )
        .child(
            el().w_full()
                .scroll_x()
                .scroll_x_wheel(true)
                .child(row().gap(4.0).center_y().children(chips)),
        )
}

fn group_label(entry: &QueueEntry, group: QueueGroup) -> String {
    match group {
        QueueGroup::None => String::new(),
        QueueGroup::Project => entry.project.clone(),
        QueueGroup::Phase => format!("{} · Phase {}", entry.project, entry.phase),
        QueueGroup::Priority => entry.priority.to_uppercase(),
    }
}

/// Renders the Phase 9 `Queue` lens (`UI9-T3`) with compact narrow fallback.
pub fn render<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, panel_sz: [f32; 2]) -> El {
    let state = s.dashboard();
    let Some(snapshot) = state.snapshot.as_ref() else {
        return ui::empty_state(p, "No snapshot loaded");
    };
    let ui_state = &state.workspace.queue_ui;
    let entries = collect_entries(snapshot, ui_state);
    let selected_key = state.detail.as_ref().and_then(|d| match d {
        DetailTarget::Task { project, id } => Some(QueueUiState::task_key(project, id)),
        _ => None,
    });

    let sort_buttons = QueueSort::ALL.iter().map(|mode| {
        let mode = *mode;
        ui::button::<H>(
            p,
            format!("dashboard-queue-sort-{}", mode.label().to_ascii_lowercase()),
            mode.label(),
            ui_state.sort == mode,
            move |s, tx| {
                s.dashboard_mut().workspace.queue_ui.sort = mode;
                tx.instant();
            },
        )
    });
    let group_buttons = QueueGroup::ALL.iter().map(|mode| {
        let mode = *mode;
        ui::button::<H>(
            p,
            format!("dashboard-queue-group-{}", mode.label().to_ascii_lowercase()),
            mode.label(),
            ui_state.group == mode,
            move |s, tx| {
                s.dashboard_mut().workspace.queue_ui.group = mode;
                tx.instant();
            },
        )
    });

    let mut header = row()
        .key("dashboard-queue-controls")
        .w_full()
        .px(10.0)
        .py(6.0)
        .gap(6.0)
        .center_y()
        .fill(p.bg_deep)
        .child(text("Sort".to_owned()).font(ui::META).color(p.faint).shrink())
        .child(row().gap(3.0).children(sort_buttons))
        .child(text("Group".to_owned()).font(ui::META).color(p.faint).shrink())
        .child(row().gap(3.0).children(group_buttons))
        .child(el().grow(1.0).min_w(0.0))
        .child(ui::button::<H>(
            p,
            "dashboard-queue-pause-all",
            if ui_state.queue_paused {
                "Resume Queue"
            } else {
                "Pause Queue"
            },
            ui_state.queue_paused,
            |s, tx| {
                let q = &mut s.dashboard_mut().workspace.queue_ui;
                q.queue_paused = !q.queue_paused;
                q.status_message = if q.queue_paused {
                    "Queue paused: zero new tasks will launch".to_owned()
                } else {
                    "Queue resumed".to_owned()
                };
                tx.instant();
            },
        ));
    if ui_state.queue_paused {
        header = header.child(ui::badge(p, "QUEUE PAUSED", false));
    }

    let mut list_items = Vec::new();
    let mut last_group = String::new();
    for entry in &entries {
        if ui_state.group != QueueGroup::None {
            let g = group_label(entry, ui_state.group);
            if g != last_group {
                list_items.push(ui::section_title(p, &g));
                last_group = g;
            }
        }
        let selected = selected_key.as_deref() == Some(entry.key.as_str());
        list_items.push(queue_row::<H>(p, entry, selected));
    }
    if list_items.is_empty() {
        list_items.push(ui::empty_state(p, "No active or queued tasks."));
    }

    let scroller = opencode_ui::scroller::scroller("dashboard-queue-scroll")
        .always_visible()
        .build::<H>(
            p,
            col().w_full().h_full().grow(1.0).min_h(0.0),
            col().w_full().min_w(0.0).gap(6.0).px(8.0).py(8.0).children(list_items),
        );

    let mut main_col = col()
        .key("dashboard-queue-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .grow(1.0)
        .fill(p.bg_base)
        .child(
            el().w_full()
                .scroll_x()
                .scroll_x_wheel(true)
                .child(header),
        )
        .child(ui::divider(p));
    if !ui_state.status_message.is_empty() {
        main_col = main_col
            .child(
                row()
                    .w_full()
                    .px(10.0)
                    .py(4.0)
                    .fill(p.layer1)
                    .child(
                        text(ui_state.status_message.clone())
                            .font(ui::META)
                            .color(p.muted)
                            .truncate(),
                    ),
            )
            .child(ui::divider(p));
    }
    main_col = main_col.child(scroller);

    let detail_pane = col()
        .key("dashboard-queue-detail")
        .w_full()
        .h_full()
        .min_h(0.0)
        .grow(1.0)
        .fill(p.bg_base)
        .child(detail::render::<H>(s, p));

    if panel_sz[0] >= 900.0 {
        row()
            .w_full()
            .h_full()
            .grow(1.0)
            .min_h(0.0)
            .child(el().w_frac(0.62).h_full().min_w(0.0).min_h(0.0).child(main_col))
            .child(el().w(0.5).h_full().fill(p.border).a11y_hidden())
            .child(el().w_frac(0.38).h_full().min_w(0.0).min_h(0.0).child(detail_pane))
    } else {
        col()
            .w_full()
            .h_full()
            .grow(1.0)
            .min_h(0.0)
            .child(el().w_full().h_frac(0.62).min_h(160.0).child(main_col))
            .child(ui::divider(p))
            .child(el().w_full().grow(1.0).min_h(0.0).child(detail_pane))
    }
}
