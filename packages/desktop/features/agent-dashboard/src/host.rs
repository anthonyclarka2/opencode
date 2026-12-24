//! Object-safe host boundary for the Agent Dashboard feature.
//!
//! All UI/state logic works on `&dyn AgentDashboardHost`; the desktop adapter binds the
//! per-window slot and server/waker accessors.

use opencode_kernel::{AppEnv, AppFeedback, AppOverlays};
use opencode_kit::client::Server;
use rune::{Tx, Waker};

use crate::State;

pub trait AgentDashboardHost: AppEnv + AppFeedback + AppOverlays {
    fn dashboard(&self) -> &State;
    fn dashboard_mut(&mut self) -> &mut State;
    fn dashboard_untracked(&self) -> &State;
    fn try_dashboard(&self) -> Option<&State> {
        Some(self.dashboard_untracked())
    }
    fn dashboard_cell_id(&self) -> u64;

    fn is_dashboard_route(&self) -> bool;
    fn enter_dashboard_route(&mut self);
    fn leave_dashboard_route(&mut self, tx: &mut Tx);

    fn dashboard_server(&self) -> Option<Server>;
    fn dashboard_directory(&self) -> Option<String>;
    fn dashboard_fixture(&self) -> bool;
    fn dashboard_waker(&self) -> Option<Waker>;
}
