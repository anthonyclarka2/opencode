//! Desktop host adapter implementing `AgentDashboardHost` and `Feature<App>` for the
//! read-only Agent Dashboard view (`features/agent-dashboard`).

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
            .describe("Open the read-only Agent Dashboard workspace")
            .keybind("alt+shift+mod+d")
            .section("view"),
        );
    }
}

/// Opens `/dashboard` from the command palette or shortcut.
pub fn open(s: &mut App, tx: &mut Tx) {
    opencode_feature_agent_dashboard::open(s, tx);
}

#[cfg(all(not(target_arch = "wasm32"), feature = "stories"))]
pub mod story;
