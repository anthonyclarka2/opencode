//! Quota-sorted `Agents & Quota` split-pane view (`UI10-T3`) and dynamic `Agent Fleet` summary.

use opencode_ui::palette::Pal;
use rune::{El, col, el, row, text};
use serde_json::Value;

use crate::host::AgentDashboardHost;
use crate::model::{array, text as field};
use crate::state::State;
use crate::ui;

/// Snapshot/config row representing one pool's live slot usage and quota headroom.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentQuotaRow {
    pub pool_id: String,
    pub label: String,
    pub harness: String,
    pub busy: usize,
    pub cap: usize,
    pub is_local: bool,
    pub online: bool,
    pub remaining_percent: Option<f32>,
    pub source: &'static str,
    pub stale: bool,
    pub reason: String,
}

fn default_pools() -> Vec<(&'static str, &'static str, &'static str, usize, bool)> {
    vec![
        ("agy-default", "Antigravity", "agy", 2, false),
        ("codex-default", "Codex", "codex", 1, false),
        ("opencode-default", "OpenCode", "opencode", 1, false),
        ("qwen-local", "Qwen4 (Local)", "qwen-local", 1, true),
    ]
}

fn busy_for(snapshot: Option<&Value>, pool_id: &str, harness: &str) -> usize {
    let Some(snap) = snapshot else {
        return 0;
    };
    array(snap, "tasks")
        .iter()
        .filter(|task| field(task, "state") == "RUNNING")
        .filter(|task| {
            let p = field(task, "pool");
            if !p.is_empty() {
                p == pool_id
            } else if harness == "qwen-local" {
                field(task, "harness") == "opencode" && field(task, "pool") == "qwen-local"
            } else {
                field(task, "harness") == harness
            }
        })
        .count()
}

/// Deterministic descending sort: online local 100% -> cloud % desc -> untracked n/a -> 0%.
pub fn sort_quota_rows(mut rows: Vec<AgentQuotaRow>) -> Vec<AgentQuotaRow> {
    let bucket = |r: &AgentQuotaRow| match r.remaining_percent {
        None => 1u8,
        Some(pct) if pct <= 0.0 => 2u8,
        Some(_) => 0u8,
    };
    rows.sort_by(|a, b| {
        let ba = bucket(a);
        let bb = bucket(b);
        ba.cmp(&bb)
            .then_with(|| {
                if ba == 0 {
                    let pa = a.remaining_percent.unwrap_or(0.0);
                    let pb = b.remaining_percent.unwrap_or(0.0);
                    pb.total_cmp(&pa).then_with(|| b.is_local.cmp(&a.is_local))
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .then_with(|| b.online.cmp(&a.online))
            .then_with(|| {
                let avail_a = a.cap.saturating_sub(a.busy);
                let avail_b = b.cap.saturating_sub(b.busy);
                avail_b.cmp(&avail_a)
            })
            .then_with(|| a.pool_id.cmp(&b.pool_id))
    });
    rows
}

/// Computes live quota rows from `config_ui.pools` plus snapshot running tasks.
pub fn quota_rows(state: &State) -> Vec<AgentQuotaRow> {
    let cfg_pools = &state.workspace.config_ui.pools;
    let snapshot = state.snapshot.as_ref();
    let mut rows = Vec::new();
    if cfg_pools.is_empty() {
        for (id, label, harness, cap, is_local) in default_pools() {
            rows.push(AgentQuotaRow {
                pool_id: id.to_owned(),
                label: label.to_owned(),
                harness: harness.to_owned(),
                busy: busy_for(snapshot, id, harness),
                cap,
                is_local,
                online: true,
                remaining_percent: if is_local {
                    Some(100.0)
                } else if harness == "agy" {
                    Some(78.0)
                } else if harness == "codex" {
                    Some(42.0)
                } else {
                    None
                },
                source: if is_local {
                    "local"
                } else if harness == "opencode" {
                    "untracked"
                } else {
                    "header"
                },
                stale: false,
                reason: if is_local {
                    "Strata local online".to_owned()
                } else if harness == "opencode" {
                    "No quota header configured".to_owned()
                } else {
                    String::new()
                },
            });
        }
    } else {
        for pool in cfg_pools.iter().filter(|p| p.enabled) {
            rows.push(AgentQuotaRow {
                pool_id: pool.id.clone(),
                label: pool.label.clone(),
                harness: pool.harness.clone(),
                busy: busy_for(snapshot, &pool.id, &pool.harness),
                cap: pool.cap,
                is_local: pool.is_local,
                online: pool.online,
                remaining_percent: if pool.is_local && !pool.online {
                    Some(0.0)
                } else {
                    pool.quota_percent
                },
                source: if pool.is_local {
                    "local"
                } else if pool.quota_percent.is_some() {
                    "header"
                } else {
                    "untracked"
                },
                stale: pool.stale,
                reason: pool.status_reason.clone(),
            });
        }
    }
    sort_quota_rows(rows)
}

/// Dynamic `Agent Fleet` bar summary replacing hardcoded `agy 0/2 · codex 0/1 · opencode 0/1 · qwen 0/1`.
pub fn fleet_summary(state: &State) -> String {
    let rows = quota_rows(state);
    if rows.is_empty() {
        return "No enabled pools".to_owned();
    }
    rows.iter()
        .map(|r| {
            let short = if r.is_local {
                "qwen"
            } else {
                r.harness.as_str()
            };
            let q = match r.remaining_percent {
                Some(pct) => format!("{:.0}%", pct.clamp(0.0, 100.0)),
                None => "n/a".to_owned(),
            };
            format!("{short} {}/{} ({q})", r.busy, r.cap)
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

fn quota_bar(p: &Pal, percent: Option<f32>) -> El {
    let frac = percent.map(|v| (v / 100.0).clamp(0.0, 1.0)).unwrap_or(0.0);
    let fill = match percent {
        None => p.faint,
        Some(v) if v <= 0.0 => p.danger,
        Some(v) if v < 25.0 => p.warning,
        Some(_) => p.accent,
    };
    el().w_full()
        .h(6.0)
        .radius(3.0)
        .fill(p.bg_deep)
        .child(el().w_frac(frac).h_full().radius(3.0).fill(fill))
}

/// Renders the `Agents & Quota` split-pane tab sorted by descending headroom.
pub fn render<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.dashboard();
    let rows = quota_rows(state);
    let quota_ready = state.workspace.capabilities.quota;

    let cards = rows.into_iter().map(|entry| {
        let pct_label = match entry.remaining_percent {
            Some(pct) => format!("{:.0}%", pct.clamp(0.0, 100.0)),
            None => "n/a".to_owned(),
        };
        let mut status_badges = row()
            .gap(4.0)
            .center_y()
            .child(ui::badge(
                p,
                format!("{}/{}", entry.busy, entry.cap),
                entry.busy > 0,
            ))
            .child(ui::badge(
                p,
                pct_label,
                entry.remaining_percent.is_some_and(|v| v > 25.0),
            ));
        if entry.is_local {
            status_badges = status_badges.child(ui::badge(p, "local", entry.online));
        }
        if entry.stale {
            status_badges = status_badges.child(ui::badge(p, "stale", false));
        }
        if !entry.online {
            status_badges = status_badges.child(ui::badge(p, "offline", false));
        }
        let meta = if entry.reason.is_empty() {
            format!("{} · {}", entry.harness, entry.source)
        } else {
            format!("{} · {} · {}", entry.harness, entry.source, entry.reason)
        };
        col()
            .key(format!("dashboard-agent-row-{}", entry.pool_id))
            .w_full()
            .min_w(0.0)
            .gap(5.0)
            .px(10.0)
            .py(8.0)
            .radius(8.0)
            .fill(p.layer1)
            .border(0.5, p.border)
            .child(
                row()
                    .w_full()
                    .min_w(0.0)
                    .gap(6.0)
                    .center_y()
                    .child(
                        text(entry.label)
                            .font(ui::BODY_MED)
                            .color(p.text)
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate(),
                    )
                    .child(status_badges),
            )
            .child(quota_bar(p, entry.remaining_percent))
            .child(
                text(meta)
                    .font(ui::META)
                    .color(p.muted)
                    .w_full()
                    .min_w(0.0)
                    .truncate(),
            )
    });

    col()
        .key("dashboard-split-card-agents-quota")
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .min_w(0.0)
                .gap(6.0)
                .center_y()
                .child(
                    text("Sorted by remaining headroom".to_owned())
                        .font(ui::META)
                        .color(p.muted)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(ui::badge(
                    p,
                    if quota_ready { "live" } else { "local cache" },
                    quota_ready,
                )),
        )
        .children(cards)
}
