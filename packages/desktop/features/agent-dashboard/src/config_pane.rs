//! Guarded `Configuration` split-pane view (`UI10-T3`) for pools, 7 role slots, appearance, and general settings.

use std::collections::BTreeMap;

use opencode_ui::palette::Pal;
use rune::{El, col, el, row, text};

use crate::host::AgentDashboardHost;
use crate::layout::{self, ColumnWidthMode};
use crate::ui;

/// The 7 configurable role slots matching `server/src/config/schema.ts`.
pub const ROLE_SLOTS: [&str; 7] = [
    "low-complexity",
    "high-complexity",
    "task-reviewer",
    "phase-reviewer",
    "security-reviewer",
    "adversarial-reviewer",
    "local-fallback",
];

/// Pool entry edited inside `Configuration` and reflected live in `Agents & Quota` and `Agent Fleet`.
#[derive(Clone, Debug, PartialEq)]
pub struct PoolEntry {
    pub id: String,
    pub label: String,
    pub harness: String,
    pub model_family: String,
    pub cap: usize,
    pub enabled: bool,
    pub is_local: bool,
    pub online: bool,
    pub quota_percent: Option<f32>,
    pub stale: bool,
    pub status_reason: String,
}

/// Interactive configuration state held inside `WorkspaceState` (zero `state.rs` / `App` bloat).
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigUiState {
    pub pools: Vec<PoolEntry>,
    pub role_slots: BTreeMap<String, String>,
    pub split_side: &'static str,
    pub compact_breakpoint: u32,
    pub density: &'static str,
    pub editor: String,
    pub project_root: String,
    pub default_forge: &'static str,
    pub default_visibility: &'static str,
    pub prefer_sha256: bool,
    pub parallel_phases: bool,
    pub parallel_tasks: bool,
    pub log_retention_days: u32,
    pub dirty: bool,
    pub status_message: String,
}

impl Default for ConfigUiState {
    fn default() -> Self {
        let mut role_slots = BTreeMap::new();
        role_slots.insert("low-complexity".to_owned(), "qwen-local".to_owned());
        role_slots.insert("high-complexity".to_owned(), "agy-default".to_owned());
        role_slots.insert("task-reviewer".to_owned(), "codex-default".to_owned());
        role_slots.insert("phase-reviewer".to_owned(), "opencode-default".to_owned());
        role_slots.insert("security-reviewer".to_owned(), "codex-default".to_owned());
        role_slots.insert("adversarial-reviewer".to_owned(), "opencode-default".to_owned());
        role_slots.insert("local-fallback".to_owned(), "qwen-local".to_owned());
        Self {
            pools: vec![
                PoolEntry {
                    id: "agy-default".to_owned(),
                    label: "Antigravity".to_owned(),
                    harness: "agy".to_owned(),
                    model_family: "gemini".to_owned(),
                    cap: 2,
                    enabled: true,
                    is_local: false,
                    online: true,
                    quota_percent: Some(78.0),
                    stale: false,
                    status_reason: String::new(),
                },
                PoolEntry {
                    id: "codex-default".to_owned(),
                    label: "Codex".to_owned(),
                    harness: "codex".to_owned(),
                    model_family: "openai".to_owned(),
                    cap: 1,
                    enabled: true,
                    is_local: false,
                    online: true,
                    quota_percent: Some(42.0),
                    stale: false,
                    status_reason: String::new(),
                },
                PoolEntry {
                    id: "opencode-default".to_owned(),
                    label: "OpenCode".to_owned(),
                    harness: "opencode".to_owned(),
                    model_family: "anthropic".to_owned(),
                    cap: 1,
                    enabled: true,
                    is_local: false,
                    online: true,
                    quota_percent: None,
                    stale: false,
                    status_reason: "No quota header".to_owned(),
                },
                PoolEntry {
                    id: "qwen-local".to_owned(),
                    label: "Qwen4 (Local)".to_owned(),
                    harness: "qwen-local".to_owned(),
                    model_family: "qwen".to_owned(),
                    cap: 1,
                    enabled: true,
                    is_local: true,
                    online: true,
                    quota_percent: Some(100.0),
                    stale: false,
                    status_reason: "Strata local online".to_owned(),
                },
            ],
            role_slots,
            split_side: "right",
            compact_breakpoint: 760,
            density: "comfortable",
            editor: "code --wait".to_owned(),
            project_root: "~/Projects".to_owned(),
            default_forge: "gh",
            default_visibility: "private",
            prefer_sha256: true,
            parallel_phases: true,
            parallel_tasks: true,
            log_retention_days: 14,
            dirty: false,
            status_message: String::new(),
        }
    }
}

fn section_card(p: &Pal, key: &str, title: &str, children: Vec<El>) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .min_w(0.0)
        .gap(6.0)
        .px(10.0)
        .py(9.0)
        .radius(8.0)
        .fill(p.layer1)
        .border(0.5, p.border)
        .child(text(title.to_owned()).font(ui::HEADING).color(p.text).truncate())
        .children(children)
}

fn same_family_warning(cfg: &ConfigUiState) -> Option<String> {
    let worker_family = cfg
        .role_slots
        .get("high-complexity")
        .and_then(|id| cfg.pools.iter().find(|p| &p.id == id))
        .map(|p| p.model_family.as_str())?;
    for slot in [
        "task-reviewer",
        "phase-reviewer",
        "security-reviewer",
        "adversarial-reviewer",
    ] {
        if let Some(pool_id) = cfg.role_slots.get(slot)
            && let Some(pool) = cfg.pools.iter().find(|p| &p.id == pool_id)
            && pool.model_family == worker_family
        {
            return Some(format!(
                "{slot} shares family '{worker_family}' with high-complexity"
            ));
        }
    }
    None
}

/// Renders the `Configuration` split-pane tab grouped into Fleet/Roles, Appearance, and General.
pub fn render<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> El {
    let ws = &s.dashboard().workspace;
    let cfg = &ws.config_ui;
    let config_ready = ws.capabilities.config;

    let pool_rows: Vec<El> = cfg
        .pools
        .iter()
        .enumerate()
        .map(|(idx, pool)| {
            row()
                .key(format!("dashboard-cfg-pool-{}", pool.id))
                .w_full()
                .min_w(0.0)
                .gap(4.0)
                .center_y()
                .child(
                    text(format!("{} ({})", pool.label, pool.model_family))
                        .font(ui::META)
                        .color(if pool.enabled { p.text } else { p.faint })
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(ui::button::<H>(
                    p,
                    format!("dashboard-cfg-pool-cap-dec-{}", pool.id),
                    "-",
                    false,
                    move |s, tx| {
                        let c = &mut s.dashboard_mut().workspace.config_ui;
                        if let Some(item) = c.pools.get_mut(idx) {
                            item.cap = item.cap.saturating_sub(1);
                            c.dirty = true;
                        }
                        tx.instant();
                    },
                ))
                .child(ui::badge(p, format!("cap {}", pool.cap), pool.enabled))
                .child(ui::button::<H>(
                    p,
                    format!("dashboard-cfg-pool-cap-inc-{}", pool.id),
                    "+",
                    false,
                    move |s, tx| {
                        let c = &mut s.dashboard_mut().workspace.config_ui;
                        if let Some(item) = c.pools.get_mut(idx) {
                            item.cap = (item.cap + 1).min(8);
                            c.dirty = true;
                        }
                        tx.instant();
                    },
                ))
                .child(ui::button::<H>(
                    p,
                    format!("dashboard-cfg-pool-toggle-{}", pool.id),
                    if pool.enabled { "On" } else { "Off" },
                    pool.enabled,
                    move |s, tx| {
                        let c = &mut s.dashboard_mut().workspace.config_ui;
                        if let Some(item) = c.pools.get_mut(idx) {
                            item.enabled = !item.enabled;
                            c.dirty = true;
                        }
                        tx.instant();
                    },
                ))
        })
        .collect();

    let role_rows: Vec<El> = ROLE_SLOTS
        .iter()
        .map(|slot| {
            let slot_name = (*slot).to_owned();
            let current = cfg
                .role_slots
                .get(*slot)
                .cloned()
                .unwrap_or_else(|| "agy-default".to_owned());
            let slot_click = slot_name.clone();
            row()
                .key(format!("dashboard-cfg-role-{slot}"))
                .w_full()
                .min_w(0.0)
                .gap(6.0)
                .center_y()
                .child(
                    text(slot_name)
                        .font(ui::META)
                        .color(p.muted)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(ui::button::<H>(
                    p,
                    format!("dashboard-cfg-role-cycle-{slot}"),
                    current,
                    false,
                    move |s, tx| {
                        let c = &mut s.dashboard_mut().workspace.config_ui;
                        let ids: Vec<String> = c.pools.iter().map(|p| p.id.clone()).collect();
                        if !ids.is_empty() {
                            let cur = c.role_slots.get(&slot_click).cloned().unwrap_or_default();
                            let pos = ids.iter().position(|id| id == &cur).unwrap_or(0);
                            let next = ids[(pos + 1) % ids.len()].clone();
                            c.role_slots.insert(slot_click.clone(), next);
                            c.dirty = true;
                        }
                        tx.instant();
                    },
                ))
        })
        .collect();

    let mut fleet_items = pool_rows;
    fleet_items.push(ui::divider(p));
    fleet_items.push(ui::section_title(p, "7 Role Slots"));
    fleet_items.extend(role_rows);
    if let Some(warn) = same_family_warning(cfg) {
        fleet_items.push(
            text(format!("Guard: {warn}"))
                .font(ui::META)
                .color(p.warning)
                .wrap_anywhere(),
        );
    }

    let active_mode = ws.column_width_mode;
    let mode_buttons = ColumnWidthMode::ALL.iter().map(|mode| {
        let mode = *mode;
        ui::button::<H>(
            p,
            format!("dashboard-width-mode-{}", mode.label().to_ascii_lowercase()),
            mode.label(),
            mode == active_mode,
            move |s, tx| {
                layout::set_column_width_mode(s, mode, tx);
                s.dashboard_mut().workspace.config_ui.dirty = true;
            },
        )
    });

    let appearance_items = vec![
        row()
            .w_full()
            .gap(4.0)
            .center_y()
            .child(text("Columns".to_owned()).font(ui::META).color(p.muted).grow(1.0))
            .children(mode_buttons),
        row()
            .w_full()
            .gap(4.0)
            .center_y()
            .child(text("Laser".to_owned()).font(ui::META).color(p.muted).grow(1.0))
            .child(ui::button::<H>(
                p,
                "dashboard-cfg-laser-toggle",
                if ws.laser_enabled { "On" } else { "Off" },
                ws.laser_enabled,
                |s, tx| {
                    let w = &mut s.dashboard_mut().workspace;
                    w.laser_enabled = !w.laser_enabled;
                    w.config_ui.dirty = true;
                    tx.instant();
                },
            ))
            .child(ui::badge(p, format!("{} ms", ws.laser_speed_ms), false)),
        row()
            .w_full()
            .gap(4.0)
            .center_y()
            .child(text("Density".to_owned()).font(ui::META).color(p.muted).grow(1.0))
            .child(ui::button::<H>(
                p,
                "dashboard-cfg-density-toggle",
                cfg.density,
                false,
                |s, tx| {
                    let c = &mut s.dashboard_mut().workspace.config_ui;
                    c.density = if c.density == "comfortable" {
                        "compact"
                    } else {
                        "comfortable"
                    };
                    c.dirty = true;
                    tx.instant();
                },
            )),
        text(format!(
            "Split: {} ({:.0} pt) · Compact: {} pt",
            cfg.split_side, ws.split_width, cfg.compact_breakpoint
        ))
        .font(ui::META)
        .color(p.faint)
        .truncate(),
    ];

    let general_items = vec![
        ui::field_row(p, "$EDITOR", cfg.editor.clone()),
        ui::field_row(p, "Root", cfg.project_root.clone()),
        row()
            .w_full()
            .gap(4.0)
            .center_y()
            .child(text("Forge".to_owned()).font(ui::META).color(p.muted).grow(1.0))
            .child(ui::button::<H>(
                p,
                "dashboard-cfg-forge-toggle",
                cfg.default_forge,
                false,
                |s, tx| {
                    let c = &mut s.dashboard_mut().workspace.config_ui;
                    c.default_forge = if c.default_forge == "gh" { "tg" } else { "gh" };
                    c.dirty = true;
                    tx.instant();
                },
            ))
            .child(ui::button::<H>(
                p,
                "dashboard-cfg-vis-toggle",
                cfg.default_visibility,
                false,
                |s, tx| {
                    let c = &mut s.dashboard_mut().workspace.config_ui;
                    c.default_visibility = if c.default_visibility == "private" {
                        "public"
                    } else {
                        "private"
                    };
                    c.dirty = true;
                    tx.instant();
                },
            )),
        row()
            .w_full()
            .gap(4.0)
            .center_y()
            .child(text("SHA-256 Git".to_owned()).font(ui::META).color(p.muted).grow(1.0))
            .child(ui::button::<H>(
                p,
                "dashboard-cfg-sha256-toggle",
                if cfg.prefer_sha256 { "On" } else { "Off" },
                cfg.prefer_sha256,
                |s, tx| {
                    let c = &mut s.dashboard_mut().workspace.config_ui;
                    c.prefer_sha256 = !c.prefer_sha256;
                    c.dirty = true;
                    tx.instant();
                },
            ))
            .child(ui::badge(p, format!("keep {}d", cfg.log_retention_days), false)),
        text(format!(
            "Parallel defaults: phases={} · tasks={}",
            cfg.parallel_phases, cfg.parallel_tasks
        ))
        .font(ui::META)
        .color(p.faint)
        .truncate(),
    ];

    let mut root = col()
        .key("dashboard-split-card-configuration")
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(ui::badge(
                    p,
                    if config_ready { "config.jsonc" } else { "local draft" },
                    config_ready,
                ))
                .child(el().grow(1.0))
                .child(ui::button::<H>(
                    p,
                    "dashboard-cfg-save",
                    if cfg.dirty { "Save *" } else { "Save" },
                    cfg.dirty,
                    |s, tx| {
                        let c = &mut s.dashboard_mut().workspace.config_ui;
                        if let Some(warn) = same_family_warning(c) {
                            c.status_message = format!("Saved locally with review warning: {warn}");
                        } else {
                            c.status_message = "Configuration saved".to_owned();
                        }
                        c.dirty = false;
                        tx.instant();
                    },
                )),
        )
        .child(section_card(p, "dashboard-cfg-fleet", "Agent Fleet & Role Slots", fleet_items))
        .child(section_card(p, "dashboard-cfg-appearance", "Appearance", appearance_items))
        .child(section_card(
            p,
            "dashboard-cfg-general",
            "General Behavior & Integrations",
            general_items,
        ));
    if !cfg.status_message.is_empty() {
        root = root.child(
            text(cfg.status_message.clone())
                .font(ui::META)
                .color(p.muted)
                .wrap_anywhere(),
        );
    }
    root
}
