//! Durable notice predicates and target normalization.

use serde_json::Value;

use crate::model::{array, flag, text};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeSummary {
    pub key_id: String,
    pub project: String,
    pub object_id: String,
    pub object_type: String,
    pub event: String,
    pub revision: String,
    pub summary: String,
    pub target_kind: String,
    pub stale: bool,
}

impl NoticeSummary {
    pub fn from_value(notice: &Value) -> Self {
        let target = notice.get("target").unwrap_or(&Value::Null);
        Self {
            key_id: text(notice, "keyId").to_owned(),
            project: text(notice, "project").to_owned(),
            object_id: text(notice, "objectId").to_owned(),
            object_type: text(notice, "objectType").to_owned(),
            event: text(notice, "event").to_owned(),
            revision: text(notice, "revision").to_owned(),
            summary: text(notice, "summary").to_owned(),
            target_kind: text(target, "kind").to_owned(),
            stale: flag(notice, "stale"),
        }
    }

    pub fn target_label(&self) -> String {
        if self.target_kind.is_empty() {
            format!("{}/{} {}", self.project, self.object_type, self.object_id)
        } else {
            format!(
                "{} · {}/{} {}",
                self.target_kind, self.project, self.object_type, self.object_id
            )
        }
    }
}

pub fn notices(snapshot: &Value) -> Vec<NoticeSummary> {
    array(snapshot, "notices")
        .iter()
        .map(NoticeSummary::from_value)
        .collect()
}
