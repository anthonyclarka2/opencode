//! Desktop host adapter implementing `AgentDashboardHost` and `Feature<App>` for the
//! Agent Dashboard view (`features/agent-dashboard`).

#![deny(unsafe_code)]

pub use opencode_feature_agent_dashboard::*;

use opencode_kernel::{CommandEntry, Feature, KernelBuilder, Slot};
use opencode_kit::client::Server;
use rune::{Tx, Waker};

use crate::{App, Route};

pub(crate) static AGENT_DASHBOARD: Slot<opencode_feature_agent_dashboard::State> = Slot::new();

impl opencode_feature_agent_dashboard::AgentDashboardHost for App {
    fn dashboard(&self) -> &opencode_feature_agent_dashboard::State {
        self.kernel.slots.get(&AGENT_DASHBOARD)
    }

    fn dashboard_mut(&mut self) -> &mut opencode_feature_agent_dashboard::State {
        self.kernel.slots.get_mut(&AGENT_DASHBOARD)
    }

    fn dashboard_untracked(&self) -> &opencode_feature_agent_dashboard::State {
        self.kernel.slots.untracked(&AGENT_DASHBOARD)
    }

    fn dashboard_cell_id(&self) -> u64 {
        self.kernel.slots.cell_id(&AGENT_DASHBOARD)
    }

    fn is_dashboard_route(&self) -> bool {
        *self.route == Route::Dashboard
    }

    fn enter_dashboard_route(&mut self) {
        crate::start_location::cancel_pending_new_session(self);
        *self.route = Route::Dashboard;
    }

    fn leave_dashboard_route(&mut self, tx: &mut Tx) {
        self.go_home(tx);
    }

    fn dashboard_server(&self) -> Option<Server> {
        let active = crate::servers::runtime::active(self).clone();
        crate::servers::runtime::listed()
            .into_iter()
            .find(|entry| {
                !entry.signed_out && crate::servers::runtime::same_peer_key(&entry.key, &active)
            })
            .map(|entry| entry.server)
    }

    fn dashboard_directory(&self) -> Option<String> {
        crate::start_location::server_directory(self)
            .map(str::to_owned)
            .or_else(|| Some((*self.default_dir).clone()))
    }

    fn dashboard_fixture(&self) -> bool {
        matches!(*self.source, crate::Source::Fixture)
    }

    fn dashboard_waker(&self) -> Option<Waker> {
        self.launch
            .inbox_wake
            .clone()
            .or_else(|| (*self.waker).clone())
    }
}

/// Kernel feature registration for Agent Dashboard.
pub struct AgentDashboardFeature;

impl Feature<App> for AgentDashboardFeature {
    fn id(&self) -> &'static str {
        "feature.agent-dashboard"
    }

    fn register(&self, builder: &mut KernelBuilder<App>) {
        builder.register_slot(&AGENT_DASHBOARD);
        builder.schedule(
            crate::tick::stage::INGEST_LOCAL,
            "agent-dashboard.poll",
            |s, _, tx| opencode_feature_agent_dashboard::poll(s, tx),
        );
        builder.add_command(
            CommandEntry::<App>::new(
                "agent-dashboard.open",
                "Open Agent Dashboard",
                crate::commands::order::AGENT_DASHBOARD,
                |s, tx| opencode_feature_agent_dashboard::open(s, tx),
            )
            .describe("Open the Agent Dashboard workspace")
            .keybind("alt+shift+mod+d")
            .section("view"),
        );
        builder
            .schedule(
                crate::tick::stage::REACT_SHELL,
                "agent-dashboard.startup",
                |s, _, tx| startup(s, tx),
            )
            .after("session.landing");
    }
}

/// Opens `/dashboard` from the command palette or shortcut.
pub fn open(s: &mut App, tx: &mut Tx) {
    s.close_settings();
    if let Some(cur) = s.current_tab() {
        *s.gestures.home_return_tab = Some(cur);
    }
    opencode_feature_agent_dashboard::open(s, tx);
}

/// Navigates to `/dashboard` or returns to the prior tab / Home when already open.
pub fn toggle(s: &mut App, tx: &mut Tx) {
    s.close_settings();
    if *s.route == Route::Dashboard {
        if let Some(uid) = s.gestures.home_return_tab.take()
            && s.tabs
                .iter()
                .any(|tab| tab.uid() == uid && s.tab_visible(tab))
        {
            s.select_tab(&uid, tx);
            return;
        }
        s.go_home(tx);
        return;
    }
    open(s, tx);
}

/// Opens the dashboard once on interactive startup so it is the fork's default UI.
/// Restored Session/Draft routes, Settings windows, `--session`, and `--home` keep their routes.
pub(crate) fn startup(s: &mut App, tx: &mut Tx) -> bool {
    if s.dashboard().startup_done {
        return false;
    }
    let skip = crate::headless()
        || s.window.is_settings()
        || crate::flag("--home")
        || crate::arg("--session").is_some();
    if skip {
        s.dashboard_mut().startup_done = true;
        return false;
    }
    let hydrated = s
        .kernel
        .slots
        .try_untracked(&crate::restore::RESTORE)
        .is_some_and(|restore| restore.hydrated());
    if !hydrated {
        return false;
    }
    if *s.route != Route::Home {
        s.dashboard_mut().startup_done = true;
        return false;
    }
    if crate::launch::waiting(s) || crate::launch::offline(s) || s.dashboard_server().is_none() {
        return false;
    }
    s.dashboard_mut().startup_done = true;
    opencode_feature_agent_dashboard::open(s, tx);
    true
}

#[cfg(all(not(target_arch = "wasm32"), feature = "stories"))]
pub mod story;
