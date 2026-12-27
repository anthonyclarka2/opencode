//! Dashboard route lifecycle, fixture seeding, and effect execution.

use serde_json::Value;

use crate::editor;
use crate::host::AgentDashboardHost;
use crate::model::{DetailTarget, Lens};
use crate::state::{
    Effect, Event, LoadPhase, State, normalize_selection, step,
};

pub fn open(host: &mut dyn AgentDashboardHost, tx: &mut rune::Tx) {
    host.enter_dashboard_route();
    let fixture = host.dashboard_fixture();
    if fixture && host.dashboard().snapshot.is_none() {
        seed_fixture(
            host.dashboard_mut(),
            crate::fixture::fixture_snapshot(),
            Some(("alpha", "1", "P1-T2")),
        );
        tx.instant();
        return;
    }
    let state = host.dashboard_mut();
    if fixture && state.snapshot.is_some() {
        if state.load == LoadPhase::Idle {
            state.load = LoadPhase::Ready;
        }
    } else if state.load != LoadPhase::Loading || state.snapshot.is_none() {
        state.load = LoadPhase::Loading;
        state.in_flight = false;
        state.error = None;
    }
    state.request_id = state.request_id.wrapping_add(1);
    // A fresh request id makes any stale in-flight result harmless; poll spawns the replacement.
    state.in_flight = false;
    state.focus_requested = true;
    tx.instant();
}

pub fn retry(host: &mut dyn AgentDashboardHost, tx: &mut rune::Tx) {
    let state = host.dashboard_mut();
    state.load = LoadPhase::Loading;
    state.in_flight = false;
    state.error = None;
    state.request_id = state.request_id.wrapping_add(1);
    tx.instant();
}

pub fn select_lens_from_ui(
    host: &mut dyn AgentDashboardHost,
    lens: Lens,
    tx: &mut rune::Tx,
) {
    let effect = step(host.dashboard_mut(), Event::SetLens(lens));
    apply_effect(host, effect, tx);
}

pub fn apply_effect(host: &mut dyn AgentDashboardHost, effect: Effect, tx: &mut rune::Tx) {
    match effect {
        Effect::None => {}
        Effect::Redraw => tx.instant(),
        Effect::Reveal { column, row } => {
            if host.dashboard().lens == Lens::Browse {
                tx.scroll_into_view_in("dashboard-strip", format!("dashboard-column-{column}"));
                if column < 3
                    && let Some(row) = row
                {
                    tx.scroll_into_view_in(format!("dashboard-col-{column}-scroll"), row);
                }
            } else if let Some(row) = row {
                tx.scroll_into_view_in("dashboard-lens-list", row);
            }
            tx.instant();
        }
    }
}

pub fn seed_fixture(state: &mut State, snapshot: Value, focus: Option<(&str, &str, &str)>) {
    state.fixture = true;
    state.workspace.capabilities = crate::layout::WorkspaceCapabilities::from_snapshot(&snapshot);
    state.workspace.add_project_open = false;
    state.workspace.existing_project = Default::default();
    state.workspace.workflows_ui.open = false;
    state.workspace.laser_flight = None;
    state.snapshot = Some(snapshot);
    state.load = LoadPhase::Ready;
    state.error = None;
    state.in_flight = false;
    state.lens = Lens::Browse;
    state.column = 0;
    state.browse_column = 0;
    state.project = None;
    state.phase = None;
    state.task = None;
    state.detail = None;
    state.lens_row = 0;
    state.focus_requested = true;
    normalize_selection(state);
    if let Some((project, phase, task)) = focus {
        state.project = Some(project.to_owned());
        state.phase = Some(phase.to_owned());
        state.task = Some(task.to_owned());
        state.detail = Some(DetailTarget::Task {
            project: project.to_owned(),
            id: task.to_owned(),
        });
        state.column = 3;
        state.browse_column = 3;
    }
    editor::sync(state);
}
