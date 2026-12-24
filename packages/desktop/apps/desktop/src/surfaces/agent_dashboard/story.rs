//! Deterministic scenes for the Agent Dashboard (`--scene agent-dashboard`).

use opencode_feature_agent_dashboard::{AgentDashboardHost, LoadPhase};

use crate::{App, Route};

pub fn setup(s: &mut App) {
    crate::scenes::open_scene(s);
    s.finish_stream();
    *s.route = Route::Dashboard;
}

pub fn setup_default(s: &mut App) {
    setup(s);
    crate::agent_dashboard::seed_fixture(
        s,
        crate::agent_dashboard::fixture::fixture_snapshot(),
        Some(("alpha", "1", "P1-T2")),
    );
}

pub fn setup_empty(s: &mut App) {
    setup(s);
    crate::agent_dashboard::seed_fixture(
        s,
        crate::agent_dashboard::fixture::fixture_snapshot(),
        None,
    );
}

pub fn setup_unavailable(s: &mut App) {
    setup(s);
    let state = s.dashboard_mut();
    state.fixture = true;
    state.snapshot = None;
    state.load = LoadPhase::Unavailable;
    state.error = Some("Agent Dashboard plugin is not installed on this server".into());
}

pub fn setup_dirty(s: &mut App) {
    setup_default(s);
    crate::agent_dashboard::editor::seed_dirty(s.dashboard_mut());
}
