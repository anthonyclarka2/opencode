//! Read-only `agent-dashboard` RPC client (`POST /api/rpc/agent-dashboard/snapshot`).
//!
//! The plugin is optional on a server, so `rpc.unavailable` and route-missing replies map to
//! [`DashboardSnapshotError::Unavailable`] and leave the UI in its install/retry state.

use serde_json::{Value, json};

use super::{Server, encode_component};
use crate::wire_error::{WireError, WireKind};

pub const RPC_ID: &str = "agent-dashboard";

/// Builds the RPC endpoint path with the optional `location[directory]` query.
pub fn rpc_path(method: &str, directory: &str) -> String {
    format!(
        "/api/rpc/{}/{}?location%5Bdirectory%5D={}",
        encode_component(RPC_ID),
        encode_component(method),
        encode_component(directory),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DashboardSnapshotError {
    /// The server is reachable but does not have the `agent-dashboard` plugin registered.
    Unavailable,
    /// Transport, validation, or server failure.
    Other(String),
}

fn unavailable(error: &WireError) -> bool {
    if matches!(error.status(), Some(404 | 405 | 501)) {
        return true;
    }
    if let WireKind::Status { tag, message, .. } = &error.kind {
        if tag.as_deref() == Some("rpc.unavailable") {
            return true;
        }
        if message
            .as_deref()
            .is_some_and(|text| text.contains("RPC is unavailable"))
        {
            return true;
        }
    }
    error.to_string().contains("RPC is unavailable")
}

impl Server {
    /// Calls the read-only `agent-dashboard.snapshot` RPC at `directory`.
    pub async fn agent_dashboard_snapshot(
        &self,
        directory: &str,
    ) -> Result<Value, DashboardSnapshotError> {
        let path = rpc_path("snapshot", directory);
        let response = self
            .write("POST", &path, Some(json!({ "input": {} })))
            .await
            .map_err(|error| {
                if unavailable(&error) {
                    DashboardSnapshotError::Unavailable
                } else {
                    DashboardSnapshotError::Other(error.to_string())
                }
            })?;
        let output = response.get("output").cloned().unwrap_or(response);
        if output.get("schemaVersion").is_some() {
            Ok(output)
        } else {
            Err(DashboardSnapshotError::Other(
                "Invalid agent-dashboard snapshot".to_owned(),
            ))
        }
    }
}
