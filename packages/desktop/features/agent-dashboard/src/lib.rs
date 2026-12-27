//! Agent Dashboard Rune feature (`features/agent-dashboard`).
//!
//! Renders the `agent-dashboard` RPC snapshot as a Miller-column workspace and secondary lenses.
//! Phase R3 adds guarded instruction editing when the snapshot writer is `server-plugin`; state
//! lives in a per-window `StateSlots` slot and no `App` fields are added.

#![forbid(unsafe_code)]

pub mod actions;
pub mod agents_pane;
pub mod config_pane;
pub mod context_pane;
pub mod controls;
pub mod dag;
pub mod detail;
pub mod editor;
pub mod existing_project;
pub mod fixture;
pub mod host;
pub mod laser;
pub mod layout;
pub mod lifecycle;
pub mod miller;
pub mod model;
pub mod notices;
pub mod project_log_pane;
pub mod queue_view;
pub mod r5;
pub mod remote;
pub mod selection;
pub mod stage_bar;
pub mod state;
pub mod stream;
pub mod toolbar;
pub mod ui;
pub mod view;
pub mod workflows_ui;

/// 16×16 2×2 grid icon used by the permanent titlebar and sidebar `Dashboard` navigation entry.
pub static DASHBOARD_ICON: rune::Icon = rune::Icon {
    name: "dashboard",
    view: 16.0,
    body: r#"<rect x="2" y="2" width="5" height="5" rx="1" stroke="currentColor"/><rect x="9" y="2" width="5" height="5" rx="1" stroke="currentColor"/><rect x="2" y="9" width="5" height="5" rx="1" stroke="currentColor"/><rect x="9" y="9" width="5" height="5" rx="1" stroke="currentColor"/>"#,
};

// Wave 2/3 parallel module extension seams (keep hub edits isolated to `layout.rs` slots):
// - Phase 8: `toolbar` (`UI8-T1`), `stage_bar` (`UI8-T3` -> `layout::stage_bar_slot`),
//   `laser` (`UI8-T4` -> `layout::workspace` overlay).
// - Phase 9: `queue_view` (`UI9-T3` -> lens / queue workspace view).
// - Phase 10: `agents_pane`, `config_pane` (`UI10-T3` -> `layout::split_tab_body`).
// - Phase 11: `project_log_pane`, `context_pane` (`UI11-T3` -> `layout::split_tab_body`).
// - Phase 12: `workflows_ui` (`UI12-T3` -> authoring wizard + terminal-dock `$EDITOR` handoff).

pub use host::AgentDashboardHost;
pub use model::{DetailTarget, Lens};
pub use selection::{
    back_to_browse, click_lens, click_lens_row, click_task, close_detail, open_dashboard,
    retry_dashboard,
};
pub use state::{Effect, Event, FetchOutcome, LoadPhase, SnapshotFailure, State};

use std::sync::Arc;

/// Per-frame poll: drains background snapshot results and starts one read-only snapshot fetch.
pub fn poll(host: &mut dyn AgentDashboardHost, tx: &mut rune::Tx) -> bool {
    let mut changed = false;
    let results = {
        let state = host.dashboard_untracked();
        Arc::clone(&state.results)
    };
    let mut outcomes = Vec::new();
    if let Ok(mut queue) = results.lock() {
        outcomes.append(&mut *queue);
    }
    for outcome in outcomes {
        let effect = state::step(host.dashboard_mut(), Event::FetchDone(outcome));
        if let Some(delay) = stream::after_fetch(host.dashboard_mut())
            && host.is_dashboard_route()
        {
            tx.wake_after(delay);
        }
        if effect != Effect::None {
            state::apply_effect(host, effect, tx);
        }
        changed = true;
    }
    let action_results = {
        let state = host.dashboard_untracked();
        Arc::clone(&state.editor_results)
    };
    let mut action_outcomes = Vec::new();
    if let Ok(mut queue) = action_results.lock() {
        action_outcomes.append(&mut *queue);
    }
    for outcome in action_outcomes {
        let effect = state::step(host.dashboard_mut(), Event::ActionDone(outcome));
        if effect != Effect::None {
            state::apply_effect(host, effect, tx);
        }
        changed = true;
    }
    let control_results = {
        let state = host.dashboard_untracked();
        Arc::clone(&state.control.results)
    };
    let mut control_outcomes = Vec::new();
    if let Ok(mut queue) = control_results.lock() {
        control_outcomes.append(&mut *queue);
    }
    for outcome in control_outcomes {
        let effect = state::step(host.dashboard_mut(), Event::ControlDone(outcome));
        if effect != Effect::None {
            state::apply_effect(host, effect, tx);
        }
        changed = true;
    }
    changed |= r5::poll(host, tx);
    changed |= existing_project::poll(host, tx);
    changed |= remote::poll(host, tx);
    changed |= laser::poll(host, tx);

    if host.is_dashboard_route() {
        remote::drive(host, tx);
        if host.dashboard_untracked().focus_requested {
            host.dashboard_mut().focus_requested = false;
            tx.focus("agent-dashboard", true);
            changed = true;
            tx.instant();
        }
        let (load, in_flight, fixture, request, live_due) = {
            let state = host.dashboard_untracked();
            (
                state.load,
                state.in_flight,
                state.fixture,
                state.request_id,
                state.load != LoadPhase::Loading && !state.fixture && stream::poll_due(state),
            )
        };
        if (load == LoadPhase::Loading && !in_flight && !fixture) || (live_due && !in_flight) {
            let server = host.dashboard_server();
            let directory = host.dashboard_directory();
            match (server, directory) {
                (Some(server), Some(directory)) => {
                    let waker = host.dashboard_waker();
                    let results = Arc::clone(&results);
                    let request_id = request;
                    let _ = state::step(
                        host.dashboard_mut(),
                        Event::FetchStarted {
                            request: request_id,
                        },
                    );
                    let spawned = opencode_kit::async_task::spawn_async(
                        "agent-dashboard-snapshot",
                        async move {
                            let outcome = match server.agent_dashboard_snapshot(&directory).await {
                                Ok(snapshot) => FetchOutcome {
                                    request: request_id,
                                    result: Ok(snapshot),
                                },
                                Err(opencode_kit::client::DashboardSnapshotError::Unavailable) => {
                                    FetchOutcome {
                                        request: request_id,
                                        result: Err(SnapshotFailure::Unavailable),
                                    }
                                }
                                Err(opencode_kit::client::DashboardSnapshotError::Other(
                                    message,
                                )) => FetchOutcome {
                                    request: request_id,
                                    result: Err(SnapshotFailure::Other(message)),
                                },
                            };
                            if let Ok(mut queue) = results.lock() {
                                queue.push(outcome);
                            }
                            if let Some(wake) = waker {
                                wake();
                            }
                        },
                    );
                    if spawned.is_err() {
                        state::step(
                            host.dashboard_mut(),
                            Event::FetchDone(FetchOutcome {
                                request: request_id,
                                result: Err(SnapshotFailure::Other(
                                    "Could not start dashboard snapshot task".into(),
                                )),
                            }),
                        );
                        let _ = stream::after_fetch(host.dashboard_mut());
                    }
                    changed = true;
                    tx.instant();
                }
                _ => {
                    state::step(
                        host.dashboard_mut(),
                        Event::FetchDone(FetchOutcome {
                            request,
                            result: Err(SnapshotFailure::Other(
                                "No active OpenCode server is available for the dashboard".into(),
                            )),
                        }),
                    );
                    let _ = stream::after_fetch(host.dashboard_mut());
                    changed = true;
                    tx.instant();
                }
            }
        }
    }
    changed
}

/// Seeds a deterministic fixture snapshot for scenes/stories.
pub fn seed_fixture(
    host: &mut dyn AgentDashboardHost,
    snapshot: serde_json::Value,
    focus: Option<(&str, &str, &str)>,
) {
    state::seed_fixture(host.dashboard_mut(), snapshot, focus);
}

/// Whether the dashboard route is active and ready.
pub fn ready(host: &dyn AgentDashboardHost) -> bool {
    host.dashboard().load == LoadPhase::Ready
}

/// Opens the dashboard from a command or shortcut.
pub fn open(host: &mut dyn AgentDashboardHost, tx: &mut rune::Tx) {
    open_dashboard(host, tx);
}
