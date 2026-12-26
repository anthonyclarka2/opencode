//! Agent Fleet strip, Message Log panel, and live run polling helpers.

use opencode_ui::palette::Pal;
use core::time::Duration;
use rune::time::Instant;
use rune::{El, Tx, col, row, text};
use serde_json::Value;

use crate::controls::{self, ControlPhase};
use crate::host::AgentDashboardHost;
use crate::model::{array, flag, text as field};
use crate::ui;

#[derive(Debug, Default)]
pub struct LogState {
    pub open: bool,
    pub selected_run: Option<String>,
}

/// True while a task or run record is still active.
pub fn has_live_run(snapshot: &Value) -> bool {
    array(snapshot, "tasks")
        .iter()
        .any(|task| field(task, "state") == "RUNNING")
        || array(snapshot, "runRecords")
            .iter()
            .any(|run| field(run, "status") == "running")
}

const LIVE_POLL_MS: u64 = 600;
const IDLE_POLL_MS: u64 = 5_000;

/// Time-gated refresh: fast while a run is active, slower while idle so external Org/plan edits appear.
pub fn poll_due(state: &crate::State) -> bool {
    if state.snapshot.is_none() {
        return false;
    }
    match state.next_refresh {
        None => true,
        Some(at) => Instant::now() >= at,
    }
}

/// Schedule the next poll (fast live refresh, slower idle revision refresh).
pub fn after_fetch(state: &mut crate::State) {
    if state.fixture {
        state.next_refresh = None;
        return;
    }
    let delay = if state.snapshot.as_ref().is_some_and(has_live_run) {
        Duration::from_millis(LIVE_POLL_MS)
    } else {
        Duration::from_millis(IDLE_POLL_MS)
    };
    state.next_refresh = Some(Instant::now() + delay);
}

fn auto_projects(snapshot: &Value) -> &[Value] {
    snapshot
        .get("auto")
        .and_then(|auto| auto.get("projects"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn auto_grants(snapshot: &Value) -> &[Value] {
    snapshot
        .get("auto")
        .and_then(|auto| auto.get("grants"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn auto_on_for(snapshot: &Value, project: Option<&str>) -> bool {
    let Some(project) = project else {
        return false;
    };
    auto_projects(snapshot)
        .iter()
        .any(|item| item.as_str() == Some(project))
}

fn fleet_counts(snapshot: &Value) -> (usize, usize, usize, usize) {
    let mut agy = 0;
    let mut codex = 0;
    let mut opencode = 0;
    let mut qwen = 0;
    for task in array(snapshot, "tasks")
        .iter()
        .filter(|task| field(task, "state") == "RUNNING")
    {
        match field(task, "harness") {
            "agy" => agy += 1,
            "codex" => codex += 1,
            "opencode" if field(task, "pool") == "qwen-local" => qwen += 1,
            "opencode" => opencode += 1,
            _ => {}
        }
    }
    (agy, codex, opencode, qwen)
}

/// Persistent Agent Fleet strip above the footer.
pub fn fleet_bar<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.dashboard();
    let snapshot = state.snapshot.as_ref();
    let project = state
        .project
        .clone()
        .or_else(|| match &state.detail {
            Some(crate::model::DetailTarget::Task { project, .. }) => Some(project.clone()),
            _ => None,
        });
    let revision = snapshot
        .map(|value| field(value, "revision").to_owned())
        .unwrap_or_default();
    let (agy, codex, opencode, qwen) = snapshot.map(fleet_counts).unwrap_or((0, 0, 0, 0));
    let runs = snapshot.map(|value| array(value, "runRecords").len()).unwrap_or(0);
    let auto_on = snapshot.is_some_and(|value| auto_on_for(value, project.as_deref()));
    let auto_any = snapshot.is_some_and(|value| !auto_projects(value).is_empty());
    let grants = snapshot.map(|value| auto_grants(value).len()).unwrap_or(0);
    let busy = state.control.phase.busy();
    let log_open = state.log.open;
    let editable = snapshot.is_some_and(crate::editor::editable);
    let project_toggle = project.clone().unwrap_or_default();
    let revision_toggle = revision.clone();
    let revision_recover = revision.clone();
    let can_pause = auto_any || grants > 0;

    let mut bar = row()
        .key("agent-dashboard-fleet")
        .w_full()
        .h(32.0)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .fill(p.layer1)
        .child(
            text("Agent Fleet".to_owned())
                .font(ui::HEADING)
                .color(p.text)
                .truncate(),
        )
        .child(
            text(format!(
                "agy {agy}/2 · codex {codex}/1 · opencode {opencode}/1 · qwen {qwen}/1"
            ))
            .font(ui::META)
            .color(p.muted)
            .grow(1.0)
            .min_w(0.0)
            .truncate(),
        )
        .child(ui::badge(
            p,
            if auto_on { "Auto on" } else { "Auto off" },
            auto_on,
        ));
    if grants > 0 {
        bar = bar.child(ui::badge(p, format!("{grants} grants"), false));
    }
    bar = bar.child(ui::action_button::<H>(
        p,
        "dashboard-auto-toggle",
        if auto_on { "Auto on" } else { "Auto off" },
        auto_on,
        editable && !busy && project.is_some(),
        move |s, tx| controls::toggle_auto(s, tx, &project_toggle, &revision_toggle, auto_on),
    ));
    bar = bar
        .child(ui::action_button::<H>(
            p,
            "dashboard-pause-auto",
            "Pause",
            false,
            editable && !busy && can_pause,
            move |s, tx| {
                let revision = s
                    .dashboard()
                    .snapshot
                    .as_ref()
                    .map(|value| field(value, "revision").to_owned())
                    .unwrap_or_default();
                controls::pause_auto(s, tx, None, &revision);
                crate::laser::trigger(s, tx, "dashboard-pause-auto", "dashboard-stage-bar");
            },
        ))
        .child(ui::action_button::<H>(
            p,
            "dashboard-recover",
            "Recover",
            false,
            editable && !busy,
            move |s, tx| controls::recover(s, tx, &revision_recover),
        ))
        .child(ui::action_button::<H>(
            p,
            "dashboard-log-toggle",
            format!("Log ({runs})"),
            log_open,
            true,
            |s, tx| controls::toggle_log(s, tx),
        ));
    bar
}

fn run_label(run: &Value) -> String {
    let project = field(run, "project");
    let task = field(run, "taskId");
    let harness = field(run, "harness");
    let status = {
        let outcome = field(run, "outcome");
        if !outcome.is_empty() {
            outcome.to_owned()
        } else {
            field(run, "status").to_owned()
        }
    };
    format!("{project}/{task} · {harness} · {status}")
}

fn event_lines(run: &Value) -> Vec<String> {
    let events = array(run, "events");
    let start = events.len().saturating_sub(8);
    events[start..]
        .iter()
        .map(|event| {
            let kind = field(event, "kind");
            let summary = field(event, "summary");
            let detail = field(event, "detail");
            if !detail.is_empty() && detail != summary {
                format!("[{kind}] {summary}\n  {}", detail.chars().take(360).collect::<String>())
            } else {
                format!("[{kind}] {summary}")
            }
        })
        .collect()
}

/// Toggleable Message Log panel showing redacted live run events.
pub fn message_log<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> Option<El> {
    let state = s.dashboard();
    if !state.log.open {
        return None;
    }
    let snapshot = state.snapshot.as_ref();
    let mut runs: Vec<&Value> = snapshot
        .map(|value| array(value, "runRecords").iter().collect())
        .unwrap_or_default();
    runs.reverse();
    if runs.is_empty() {
        let close = row().w_full().h(30.0).px(12.0).gap(8.0).center_y().fill(p.bg_deep)
            .child(text("Message Log".to_owned()).font(ui::HEADING).color(p.text).grow(1.0))
            .child(ui::action_button::<H>(
                p,
                "dashboard-log-close",
                "Close log",
                false,
                true,
                |s, tx| controls::toggle_log(s, tx),
            ));
        return Some(
            col()
                .key("dashboard-message-log")
                .w_full()
                .h(120.0)
                .min_h(0.0)
                .fill(p.bg_base)
                .child(close)
                .child(ui::divider(p))
                .child(ui::empty_state(
                    p,
                    "No run logs yet. Run an approved task to see redacted output here.",
                )),
        );
    }
    let selected_id = state
        .log
        .selected_run
        .clone()
        .filter(|id| runs.iter().any(|run| field(run, "runId") == id.as_str()))
        .unwrap_or_else(|| {
            runs.first()
                .map(|run| field(run, "runId").to_owned())
                .unwrap_or_default()
        });
    let selected = runs
        .iter()
        .find(|run| field(run, "runId") == selected_id)
        .copied();
    let run_rows: Vec<El> = runs
        .iter()
        .enumerate()
        .map(|(index, run)| {
            let run_id = field(run, "runId").to_owned();
            let project = field(run, "project").to_owned();
            let active = run_id == selected_id;
            let click_project = project.clone();
            let click_run = run_id.clone();
            col()
                .key(format!("dashboard-log-run-{run_id}"))
                .role("button")
                .label(run_label(run))
                .w_full()
                .px(8.0)
                .py(4.0)
                .gap(1.0)
                .radius(5.0)
                .fill(if active { p.row_active } else { p.bg_base })
                .a11y_selected(active)
                .focusable(true)
                .hover(p.hover)
                .press(p.pressed)
                .on_press(move |s: &mut H, tx: &mut Tx| {
                    controls::open_run_log(s, tx, &click_project, &click_run);
                })
                .child(
                    text(run_label(run))
                        .font(ui::META)
                        .color(p.text)
                        .w_full()
                        .truncate(),
                )
                .child(
                    text(field(run, "lastEvent").to_owned())
                        .font(ui::META)
                        .color(p.faint)
                        .w_full()
                        .truncate(),
                )
                .child(
                    text(format!("#{}", index + 1))
                        .font(ui::META)
                        .color(p.faint)
                        .truncate(),
                )
        })
        .collect();
    let header = row()
        .w_full()
        .h(30.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(p.bg_deep)
        .child(text("Message Log".to_owned()).font(ui::HEADING).color(p.text))
        .child(
            text("redacted run logs · live while a run is active".to_owned())
                .font(ui::META)
                .color(p.muted)
                .grow(1.0)
                .truncate(),
        )
        .child(ui::action_button::<H>(
            p,
            "dashboard-log-close",
            "Close log",
            false,
            true,
            |s, tx| controls::toggle_log(s, tx),
        ));
    let run_list = col()
        .key("dashboard-message-log-runs")
        .w(320.0)
        .h_full()
        .min_h(0.0)
        .shrink()
        .child(
            rune::el()
                .w_full()
                .h_full()
                .min_h(0.0)
                .scroll(rune::ScrollSpec { stick_bottom: false })
                .child(col().w_full().gap(1.0).px(6.0).py(4.0).children(run_rows)),
        );
    let lines = selected.map(event_lines).unwrap_or_default();
    let event_body = if lines.is_empty() {
        ui::empty_state(p, "No events recorded for this run.")
    } else {
        let mut list = col().w_full().gap(2.0).px(10.0).py(6.0);
        for (index, line) in lines.into_iter().enumerate() {
            list = list.child(
                text(line)
                    .key(format!("dashboard-log-event-{index}"))
                    .font(ui::CODE)
                    .color(p.text)
                    .w_full()
                    .min_w(0.0)
                    .wrap_anywhere(),
            );
        }
        rune::el()
            .key("dashboard-message-log-events")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(rune::ScrollSpec { stick_bottom: false })
            .child(list)
    };
    let event_pane = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            row()
                .w_full()
                .h(24.0)
                .px(10.0)
                .center_y()
                .gap(6.0)
                .child(
                    text(
                        selected
                            .map(run_label)
                            .unwrap_or_else(|| "No run selected".into()),
                    )
                    .font(ui::META)
                    .color(p.muted)
                    .truncate(),
                ),
        )
        .child(event_body);
    Some(
        col()
            .key("dashboard-message-log")
            .w_full()
            .h(176.0)
            .min_h(0.0)
            .fill(p.bg_base)
            .child(header)
            .child(ui::divider(p))
            .child(
                row()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .child(run_list)
                    .child(rune::el().w(0.5).h_full().fill(p.border).a11y_hidden())
                    .child(event_pane),
            ),
    )
}

/// Format a short run status for detail rows.
pub fn run_status(run: &Value) -> String {
    let outcome = field(run, "outcome");
    if !outcome.is_empty() {
        outcome.to_owned()
    } else if field(run, "status") == "running" {
        "running".into()
    } else {
        field(run, "status").to_owned()
    }
}

/// Whether the selected project has Auto enabled in the snapshot.
pub fn project_auto_on(snapshot: &Value, project: &str) -> bool {
    auto_on_for(snapshot, Some(project))
}

/// Count active runs for the fleet strip.
pub fn active_run_count(snapshot: &Value) -> usize {
    array(snapshot, "runRecords")
        .iter()
        .filter(|run| field(run, "status") == "running")
        .count()
}

/// Control phases considered busy for disabling the fleet buttons.
pub fn control_busy(phase: &ControlPhase) -> bool {
    phase.busy()
}

/// Whether a snapshot task is flagged as running.
pub fn task_running(task: &Value) -> bool {
    field(task, "state") == "RUNNING" || flag(task, "running")
}
