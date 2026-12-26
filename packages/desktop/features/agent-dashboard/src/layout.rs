//! Hybrid Shape B workspace layout: Miller/lens main area, right split pane, and lower stage bar.
//!
//! Wave 2/3 extension seams inside this module:
//! - `UI8-T1` (`toolbar.rs`): optional action bar above `workspace_main_row`.
//! - `UI8-T3` (`stage_bar.rs`): replaces `stage_bar_slot` (`"dashboard-stage-bar-slot"`).
//! - `UI8-T4` (`laser.rs`): non-interactive GPU path overlay above `"dashboard-workspace"`.
//! - `UI10-T3` (`agents_pane.rs`, `config_pane.rs`): replaces `AgentsQuota` and `Configuration` cards in `split_tab_body`.
//! - `UI11-T3` (`project_log_pane.rs`, `context_pane.rs`): replaces `ProjectLog` and `RunLogContext` cards in `split_tab_body`.

use opencode_ui::palette::Pal;
use rune::{El, ScrollSpec, Tx, col, el, row, text};
use serde_json::Value;

use crate::host::AgentDashboardHost;
use crate::model::{DetailTarget, flag, task_by_id, text as field};
use crate::state::{Effect, Event, State, apply_effect, step};
use crate::ui;

/// Default right split-pane width in logical points.
pub const DEFAULT_SPLIT_WIDTH: f32 = 360.0;
/// Default Miller column widths (`Projects`, `Phases`, `Tasks`, `Detail`).
pub const DEFAULT_COLUMN_WIDTHS: [f32; 4] = [230.0, 270.0, 320.0, 420.0];
/// Default Manhattan laser trace flight duration in milliseconds.
pub const DEFAULT_LASER_SPEED_MS: u32 = 500;
/// Panel width threshold below which the open split pane stacks vertically.
pub const COMPACT_BREAKPOINT: f32 = 760.0;

/// Tabs hosted inside the right split pane (`dashboard-split-pane`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SplitPaneTab {
    #[default]
    ProjectLog,
    RunLogContext,
    AgentsQuota,
    Configuration,
}

impl SplitPaneTab {
    pub const ALL: [SplitPaneTab; 4] = [
        Self::ProjectLog,
        Self::RunLogContext,
        Self::AgentsQuota,
        Self::Configuration,
    ];

    /// Human-readable tab button and header label.
    pub fn label(self) -> &'static str {
        match self {
            Self::ProjectLog => "Project Log",
            Self::RunLogContext => "Run Log & Context",
            Self::AgentsQuota => "Agents & Quota",
            Self::Configuration => "Configuration",
        }
    }

    /// Stable kebab-case identifier used for element keys.
    pub fn slug(self) -> &'static str {
        match self {
            Self::ProjectLog => "project-log",
            Self::RunLogContext => "run-log-context",
            Self::AgentsQuota => "agents-quota",
            Self::Configuration => "configuration",
        }
    }
}

/// Miller-column sizing mode configured in Appearance settings (`UI8-T2`, `UI10-T3`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColumnWidthMode {
    #[default]
    Fixed,
    Auto,
    Manual,
}

impl ColumnWidthMode {
    pub const ALL: [ColumnWidthMode; 3] = [Self::Fixed, Self::Auto, Self::Manual];

    /// Human-readable mode label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Fixed => "Fixed",
            Self::Auto => "Auto",
            Self::Manual => "Manual",
        }
    }
}

/// Capability flags advertising which Wave 2/3 backend endpoints are active on the server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceCapabilities {
    pub queue: bool,
    pub pause: bool,
    pub config: bool,
    pub quota: bool,
    pub project_log: bool,
    pub context_report: bool,
    pub workflows: bool,
}

impl WorkspaceCapabilities {
    /// Extracts optional server capability flags from a snapshot payload, defaulting all to `false`.
    pub fn from_snapshot(snapshot: &Value) -> Self {
        let Some(caps) = snapshot.get("capabilities") else {
            return Self::default();
        };
        Self {
            queue: flag(caps, "queue"),
            pause: flag(caps, "pause"),
            config: flag(caps, "config"),
            quota: flag(caps, "quota"),
            project_log: flag(caps, "projectLog") || flag(caps, "project_log"),
            context_report: flag(caps, "contextReport") || flag(caps, "context_report"),
            workflows: flag(caps, "workflows"),
        }
    }
}

/// Per-window Shape B workspace layout and capability state stored inside `State`.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceState {
    pub split_open: bool,
    pub split_tab: SplitPaneTab,
    pub split_width: f32,
    pub split_expanded: bool,
    pub column_width_mode: ColumnWidthMode,
    pub column_widths: [f32; 4],
    pub laser_enabled: bool,
    pub laser_speed_ms: u32,
    pub capabilities: WorkspaceCapabilities,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            split_open: false,
            split_tab: SplitPaneTab::ProjectLog,
            split_width: DEFAULT_SPLIT_WIDTH,
            split_expanded: false,
            column_width_mode: ColumnWidthMode::Fixed,
            column_widths: DEFAULT_COLUMN_WIDTHS,
            laser_enabled: true,
            laser_speed_ms: DEFAULT_LASER_SPEED_MS,
            capabilities: WorkspaceCapabilities::default(),
        }
    }
}

pub(crate) fn step_event(workspace: &mut WorkspaceState, event: &Event) -> Effect {
    match event {
        Event::ToggleSplit => {
            workspace.split_open = !workspace.split_open;
            Effect::Redraw
        }
        Event::SetSplitTab(tab) => {
            workspace.split_tab = *tab;
            Effect::Redraw
        }
        Event::ToggleSplitExpanded => {
            workspace.split_expanded = !workspace.split_expanded;
            Effect::Redraw
        }
        Event::SetColumnWidthMode(mode) => {
            workspace.column_width_mode = *mode;
            Effect::Redraw
        }
        _ => Effect::None,
    }
}

/// Toggles the right split pane open or closed.
pub fn toggle_split(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    let effect = step(host.dashboard_mut(), Event::ToggleSplit);
    apply_effect(host, effect, tx);
}

/// Selects a split-pane tab without altering `split_open`.
pub fn select_split_tab(host: &mut dyn AgentDashboardHost, tab: SplitPaneTab, tx: &mut Tx) {
    let effect = step(host.dashboard_mut(), Event::SetSplitTab(tab));
    apply_effect(host, effect, tx);
}

/// Ensures the split pane is open and switches to `tab`.
pub fn open_split_tab(host: &mut dyn AgentDashboardHost, tab: SplitPaneTab, tx: &mut Tx) {
    if !host.dashboard().workspace.split_open {
        let _ = step(host.dashboard_mut(), Event::ToggleSplit);
    }
    let effect = step(host.dashboard_mut(), Event::SetSplitTab(tab));
    apply_effect(host, effect, tx);
}

/// Toggles expanded width on the right split pane (used by wide Configuration forms).
pub fn toggle_split_expanded(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    let effect = step(host.dashboard_mut(), Event::ToggleSplitExpanded);
    apply_effect(host, effect, tx);
}

/// Updates the Miller column width mode in `state.workspace`.
pub fn set_column_width_mode(
    host: &mut dyn AgentDashboardHost,
    mode: ColumnWidthMode,
    tx: &mut Tx,
) {
    let effect = step(host.dashboard_mut(), Event::SetColumnWidthMode(mode));
    apply_effect(host, effect, tx);
}

fn capability_badge(p: &Pal, enabled: bool) -> El {
    ui::badge(p, if enabled { "live" } else { "pending backend" }, enabled)
}

fn placeholder_card(
    p: &Pal,
    key: &str,
    title: &str,
    detail: String,
    capability_ready: bool,
    extra: Option<El>,
) -> El {
    let mut card = col()
        .key(key.to_owned())
        .w_full()
        .gap(6.0)
        .px(12.0)
        .py(10.0)
        .radius(8.0)
        .fill(p.layer1)
        .border(0.5, p.border)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(title.to_owned())
                        .font(ui::HEADING)
                        .color(p.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(capability_badge(p, capability_ready)),
        )
        .child(
            text(detail)
                .font(ui::BODY)
                .color(p.muted)
                .w_full()
                .min_w(0.0)
                .wrap_anywhere(),
        );
    if let Some(extra) = extra {
        card = card.child(extra);
    }
    card
}

/// Placeholder split-pane tab content seam (`UI10-T3` and `UI11-T3` mount here).
fn split_tab_body<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, tab: SplitPaneTab) -> El {
    let state = s.dashboard();
    let ws = &state.workspace;
    let project = state.project.as_deref().unwrap_or("all projects");
    match tab {
        SplitPaneTab::ProjectLog => placeholder_card(
            p,
            "dashboard-split-card-project-log",
            "Project Log",
            format!(
                "Tier 1 milestone cards for {project} mount here via project_log_pane.rs (chronological and phase-grouped summaries)."
            ),
            ws.capabilities.project_log,
            None,
        ),
        SplitPaneTab::RunLogContext => placeholder_card(
            p,
            "dashboard-split-card-run-log-context",
            "Run Log & Context",
            "Tier 2 redacted live stream and Tier 3 phase-completion shell-bloat reports mount here via context_pane.rs.".to_owned(),
            ws.capabilities.context_report,
            None,
        ),
        SplitPaneTab::AgentsQuota => placeholder_card(
            p,
            "dashboard-split-card-agents-quota",
            "Agents & Quota",
            "Quota-sorted provider headroom bars and active pool slot counts mount here via agents_pane.rs.".to_owned(),
            ws.capabilities.quota,
            None,
        ),
        SplitPaneTab::Configuration => {
            let active_mode = ws.column_width_mode;
            let mode_buttons = ColumnWidthMode::ALL.iter().map(|mode| {
                let mode = *mode;
                let key = format!("dashboard-width-mode-{}", mode.label().to_ascii_lowercase());
                ui::button::<H>(p, key, mode.label(), mode == active_mode, move |s, tx| {
                    set_column_width_mode(s, mode, tx);
                })
            });
            let controls = col()
                .w_full()
                .gap(4.0)
                .pt(4.0)
                .child(
                    text(format!(
                        "Columns: {} · Laser: {} ({} ms)",
                        ws.column_width_mode.label(),
                        if ws.laser_enabled { "on" } else { "off" },
                        ws.laser_speed_ms,
                    ))
                    .font(ui::META)
                    .color(p.faint)
                    .truncate(),
                )
                .child(row().gap(4.0).children(mode_buttons));
            placeholder_card(
                p,
                "dashboard-split-card-configuration",
                "Configuration",
                "Role-slot routing, appearance options, and config.jsonc persistence mount here via config_pane.rs.".to_owned(),
                ws.capabilities.config,
                Some(controls),
            )
        }
    }
}

fn split_pane<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, width: Option<f32>) -> El {
    let ws = &s.dashboard().workspace;
    let active_tab = ws.split_tab;
    let expanded = ws.split_expanded;
    let tabs = SplitPaneTab::ALL.iter().map(|tab| {
        let tab = *tab;
        ui::button::<H>(
            p,
            format!("dashboard-split-tab-{}", tab.slug()),
            tab.label(),
            tab == active_tab,
            move |s, tx| select_split_tab(s, tab, tx),
        )
    });

    let mut pane = col()
        .key("dashboard-split-pane")
        .min_h(0.0)
        .fill(p.bg_base)
        .child(
            row()
                .key("dashboard-split-header")
                .w_full()
                .h(34.0)
                .px(10.0)
                .gap(6.0)
                .center_y()
                .fill(p.bg_deep)
                .child(
                    text(active_tab.label().to_owned())
                        .font(ui::HEADING)
                        .color(p.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(ui::button::<H>(
                    p,
                    "dashboard-split-expand",
                    if expanded { "Compact" } else { "Expand" },
                    expanded,
                    |s, tx| toggle_split_expanded(s, tx),
                ))
                .child(ui::button::<H>(
                    p,
                    "dashboard-split-close",
                    "Close",
                    false,
                    |s, tx| toggle_split(s, tx),
                )),
        )
        .child(ui::divider(p))
        .child(
            el().key("dashboard-split-tabs")
                .w_full()
                .h(36.0)
                .px(8.0)
                .center_y()
                .fill(p.bg_deep)
                .scroll_x()
                .scroll_x_wheel(true)
                .scroll_mouse_drag(true)
                .child(row().gap(4.0).children(tabs)),
        )
        .child(ui::divider(p))
        .child(
            el().key("dashboard-split-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .key("dashboard-split-body")
                        .w_full()
                        .gap(8.0)
                        .px(10.0)
                        .py(10.0)
                        .child(split_tab_body::<H>(s, p, active_tab)),
                ),
        );

    if let Some(w) = width {
        pane = pane.w(w).h_full().shrink();
    } else {
        pane = pane.w_full().h_full();
    }
    pane
}

fn stage_summary(state: &State) -> String {
    if let (Some(snapshot), Some(DetailTarget::Task { project, id })) =
        (state.snapshot.as_ref(), state.detail.as_ref())
        && let Some(task) = task_by_id(snapshot, project, id)
    {
        let task_state = field(task, "state");
        let label = if task_state.is_empty() {
            "DRAFT"
        } else {
            task_state
        };
        return format!(
            "{project}/{id} · {label} · DRAFT -> QUEUED -> RUNNING -> REVIEW -> SUBMITTED -> DONE"
        );
    }
    "DRAFT -> QUEUED -> RUNNING -> REVIEW -> SUBMITTED -> DONE".to_owned()
}

/// Lower stage bar slot directly below the Miller/split row and above `Agent Fleet` (`UI8-T3`).
fn stage_bar_slot<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, _panel_sz: [f32; 2]) -> El {
    let summary = stage_summary(s.dashboard());
    row()
        .key("dashboard-stage-bar-slot")
        .w_full()
        .h(26.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(p.bg_deep)
        .child(
            text("Stage".to_owned())
                .font(ui::META)
                .color(p.faint)
                .shrink(),
        )
        .child(
            text(summary)
                .font(ui::META)
                .color(p.muted)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
}

/// Renders the Shape B workspace row (main area + optional right split pane outside Miller
/// horizontal scroll) above the lower `dashboard-stage-bar-slot`.
pub fn workspace<H: AgentDashboardHost + 'static>(
    s: &H,
    p: &Pal,
    panel_sz: [f32; 2],
    main_body: El,
) -> El {
    let ws = &s.dashboard().workspace;
    let wide = panel_sz[0] >= COMPACT_BREAKPOINT;

    let main_row = if !ws.split_open {
        row()
            .key("dashboard-workspace-row")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(
                col()
                    .key("dashboard-main-slot")
                    .h_full()
                    .grow(1.0)
                    .min_w(0.0)
                    .min_h(0.0)
                    .child(main_body),
            )
    } else if wide {
        let split_w = if ws.split_expanded {
            (panel_sz[0] * 0.58).clamp(360.0, (panel_sz[0] - 280.0).max(360.0))
        } else {
            ws.split_width.clamp(280.0, (panel_sz[0] * 0.46).max(280.0))
        };
        row()
            .key("dashboard-workspace-row")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(
                col()
                    .key("dashboard-main-slot")
                    .h_full()
                    .grow(1.0)
                    .min_w(0.0)
                    .min_h(0.0)
                    .child(main_body),
            )
            .child(el().w(0.5).h_full().fill(p.border).a11y_hidden())
            .child(split_pane::<H>(s, p, Some(split_w)))
    } else {
        let frac = if ws.split_expanded { 0.60 } else { 0.44 };
        col()
            .key("dashboard-workspace-row")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(
                col()
                    .key("dashboard-main-slot")
                    .w_full()
                    .grow(1.0)
                    .min_w(0.0)
                    .min_h(0.0)
                    .child(main_body),
            )
            .child(ui::divider(p))
            .child(
                el().w_full()
                    .h_frac(frac)
                    .min_h(160.0)
                    .child(split_pane::<H>(s, p, None)),
            )
    };

    col()
        .key("dashboard-workspace")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(main_row)
        .child(ui::divider(p))
        .child(stage_bar_slot::<H>(s, p, panel_sz))
}
