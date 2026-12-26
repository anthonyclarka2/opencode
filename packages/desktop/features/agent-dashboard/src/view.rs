//! Page shell, lens switcher, loading/unavailable/retry states, and secondary lens panes.

use opencode_ui::palette::Pal;
use rune::{El, Tx, col, el, row, text};

use crate::detail;
use crate::editor;
use crate::host::AgentDashboardHost;
use crate::layout;
use crate::miller;
use crate::model::{Lens, LensRow, array};
use crate::selection;
use crate::state::LoadPhase;
use crate::stream;
use crate::ui;

fn header<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.dashboard();
    let summary = state
        .snapshot
        .as_ref()
        .map(|snapshot| {
            format!(
                "{} projects · {} tasks · {} runs · {} phases · {} plans · {} notices",
                array(snapshot, "projects").len(),
                array(snapshot, "tasks").len(),
                array(snapshot, "runRecords").len(),
                array(snapshot, "phases").len(),
                array(snapshot, "planningPackets").len(),
                array(snapshot, "notices").len(),
            )
        })
        .unwrap_or_default();
    let mode = if state.fixture { "fixture" } else { "live" };
    let read_only = state.snapshot.as_ref().is_none_or(|snapshot| {
        crate::model::flag(snapshot, "readOnly")
            || crate::model::text(snapshot, "writer") != "server-plugin"
    });
    let mut title_row = row()
        .key("agent-dashboard-titlebar")
        .w_full()
        .h(42.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(p.bg_deep)
        .child(
            text("Agent Dashboard".to_owned())
                .key("agent-dashboard-title")
                .role("heading")
                .label("Agent Dashboard")
                .level(1)
                .font(ui::TITLE)
                .color(p.text)
                .truncate(),
        )
        .child(
            text(summary)
                .font(ui::META)
                .color(p.muted)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(ui::badge(
            p,
            if read_only { "Read only" } else { "Editable" },
            !read_only,
        ))
        .child(ui::badge(p, mode, false))
        .child(ui::button::<H>(
            p,
            "dashboard-split-toggle",
            "Split",
            state.workspace.split_open,
            |s, tx| {
                layout::toggle_split(s, tx);
            },
        ));
    if matches!(state.load, LoadPhase::Unavailable | LoadPhase::Failed)
        || (state.error.is_some() && state.load != LoadPhase::Loading)
    {
        title_row = title_row.child(ui::button::<H>(
            p,
            "dashboard-retry",
            "Retry",
            true,
            |s, tx| {
                selection::retry_dashboard(s, tx);
            },
        ));
    }
    title_row
}

fn lens_strip<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> El {
    let active = s.dashboard().lens;
    let tabs = Lens::ALL.iter().map(|lens| {
        let lens = *lens;
        ui::button::<H>(
            p,
            format!("dashboard-lens-{}", lens.label()),
            lens.label(),
            lens == active,
            move |s, tx| selection::click_lens(s, lens, tx),
        )
    });
    el().key("dashboard-lens-strip")
        .w_full()
        .h(38.0)
        .px(8.0)
        .center_y()
        .fill(p.bg_deep)
        .scroll_x()
        .scroll_x_wheel(true)
        .scroll_mouse_drag(true)
        .child(row().gap(4.0).children(tabs))
}

fn centered_card<H: AgentDashboardHost + 'static>(
    p: &Pal,
    title: &str,
    message: &str,
    show_retry: bool,
    retry_label: &str,
) -> El {
    let mut card = col()
        .key("dashboard-state-card")
        .max_w(460.0)
        .gap(8.0)
        .px(18.0)
        .py(16.0)
        .radius(10.0)
        .fill(p.layer1)
        .border(0.5, p.border)
        .child(text(title.to_owned()).font(ui::TITLE).color(p.text))
        .child(
            text(message.to_owned())
                .font(ui::BODY)
                .color(p.muted)
                .wrap_anywhere(),
        );
    if show_retry {
        card = card.child(ui::button::<H>(
            p,
            "dashboard-state-retry",
            retry_label,
            true,
            |s, tx| selection::retry_dashboard(s, tx),
        ));
    }
    col()
        .key("dashboard-state")
        .w_full()
        .h_full()
        .grow(1.0)
        .min_h(0.0)
        .justify_center()
        .items_center()
        .child(card)
}

fn lens_row<H: AgentDashboardHost + 'static>(
    p: &Pal,
    index: usize,
    row_data: &LensRow,
    selected: bool,
) -> El {
    let key = format!("dashboard-lens-row-{index}");
    let a11y = format!("{} {} {}", row_data.project, row_data.kind, row_data.id);
    let title = format!("{} · {}", row_data.id, row_data.title);
    let meta = format!(
        "{} · {} · {}",
        row_data.project,
        row_data.kind,
        if row_data.state.is_empty() {
            "unknown"
        } else {
            &row_data.state
        }
    );
    let mut item = col()
        .key(key)
        .role("button")
        .label(a11y)
        .w_full()
        .px(10.0)
        .py(6.0)
        .gap(2.0)
        .radius(6.0)
        .fill(if selected { p.row_active } else { p.bg_base })
        .a11y_selected(selected)
        .focusable(true)
        .hover(p.hover)
        .press(p.pressed)
        .on_press(move |s: &mut H, tx: &mut Tx| selection::click_lens_row(s, index, tx))
        .child(
            text(title)
                .font(ui::BODY_MED)
                .color(p.text)
                .w_full()
                .min_w(0.0)
                .truncate(),
        )
        .child(
            text(meta)
                .font(ui::META)
                .color(p.muted)
                .w_full()
                .min_w(0.0)
                .truncate(),
        );
    if !row_data.blocker.is_empty() {
        item = item.child(
            text(row_data.blocker.clone())
                .font(ui::META)
                .color(p.faint)
                .w_full()
                .min_w(0.0)
                .truncate(),
        );
    }
    if !row_data.revision.is_empty() {
        item = item.child(
            text(format!(
                "rev {}",
                row_data.revision.chars().take(12).collect::<String>()
            ))
            .font(ui::META)
            .color(p.faint)
            .truncate(),
        );
    }
    item
}

fn lens_list<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, lens: Lens, rows: &[LensRow]) -> El {
    let selected_row = s.dashboard().lens_row;
    let items: Vec<El> = rows
        .iter()
        .enumerate()
        .map(|(index, row_data)| lens_row::<H>(p, index, row_data, index == selected_row))
        .collect();
    let body = if items.is_empty() {
        col().w_full().grow(1.0).child(ui::empty_state(
            p,
            "No rows in this lens for the current snapshot.",
        ))
    } else {
        opencode_ui::scroller::scroller("dashboard-lens-list")
            .always_visible()
            .build::<H>(
                p,
                col().w_full().h_full().grow(1.0).min_h(0.0),
                col().w_full().min_w(0.0).gap(1.0).px(6.0).py(6.0).children(items),
            )
    };
    col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(p.bg_base)
        .child(
            row()
                .w_full()
                .h(36.0)
                .px(12.0)
                .gap(8.0)
                .center_y()
                .child(
                    text(lens.label().to_owned())
                        .font(ui::HEADING)
                        .color(p.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(ui::badge(p, rows.len().to_string(), false)),
        )
        .child(ui::divider(p))
        .child(body)
}

fn lens_page<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, panel_sz: [f32; 2]) -> El {
    let lens = s.dashboard().lens;
    let rows = crate::remote::rows_or_local(s.dashboard(), lens);
    let wide = panel_sz[0] >= 760.0;
    let list_w = (panel_sz[0] * 0.34).clamp(280.0, 380.0);
    let list = lens_list::<H>(s, p, lens, &rows);
    let detail_pane = col()
        .key("dashboard-lens-detail")
        .w_full()
        .h_full()
        .min_h(0.0)
        .grow(1.0)
        .fill(p.bg_base)
        .child(detail::render::<H>(s, p));
    if wide {
        row()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(el().w(list_w).h_full().min_h(0.0).shrink().child(list))
            .child(el().w(0.5).h_full().fill(p.border).a11y_hidden())
            .child(detail_pane)
    } else {
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(el().w_full().h_frac(0.38).min_h(160.0).child(list))
            .child(ui::divider(p))
            .child(el().w_full().grow(1.0).min_h(0.0).child(detail_pane))
    }
}

fn body<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, panel_sz: [f32; 2]) -> El {
    let state = s.dashboard();
    let has_snapshot = state.snapshot.is_some();
    if state.load == LoadPhase::Unavailable && !has_snapshot {
        return centered_card::<H>(
            p,
            "Agent Dashboard plugin unavailable",
            "Install and enable the agent-dashboard server plugin on this OpenCode server, then retry. The view never writes Org files or launches work.",
            true,
            "Retry",
        );
    }
    if state.load == LoadPhase::Failed && !has_snapshot {
        let message = state
            .error
            .as_deref()
            .unwrap_or("The dashboard snapshot could not be loaded.");
        return centered_card::<H>(
            p,
            "Could not load the dashboard snapshot",
            message,
            true,
            "Retry",
        );
    }
    if !has_snapshot && state.load == LoadPhase::Loading {
        return centered_card::<H>(
            p,
            "Loading Agent Dashboard",
            "Reading the snapshot from the server plugin...",
            false,
            "Retry",
        );
    }
    if !has_snapshot {
        return centered_card::<H>(
            p,
            "Agent Dashboard is not ready",
            "Open the dashboard from the command palette or retry the snapshot.",
            true,
            "Load snapshot",
        );
    }
    if state.lens == Lens::Browse {
        miller::browse::<H>(s, p, panel_sz)
    } else if state.lens == Lens::Queue {
        crate::queue_view::render::<H>(s, p, panel_sz)
    } else {
        lens_page::<H>(s, p, panel_sz)
    }
}

fn footer_label(snapshot: Option<&serde_json::Value>) -> &'static str {
    let read_only = snapshot.is_none_or(|value| {
        crate::model::flag(value, "readOnly")
            || crate::model::text(value, "writer") != "server-plugin"
    });
    if read_only {
        "Read-only workspace · no writes, launches, or forge calls"
    } else {
        "Server plugin writer · guarded saves, runs, approvals, forge, and planning actions"
    }
}

/// Root page view for `Route::Dashboard`.
pub fn page<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, panel_sz: [f32; 2]) -> El {
    let body_el = el()
        .w_full()
        .h_full()
        .grow(1.0)
        .min_h(0.0)
        .child(body::<H>(s, p, panel_sz));
    let mut root = col()
        .key("agent-dashboard")
        .role("main")
        .label("Agent Dashboard")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(p.bg_base)
        .focusable(true)
        .autofocus()
        .on_key(|s: &mut H, ev, tx| selection::key(s, ev, tx))
        .child(header::<H>(s, p))
        .child(lens_strip::<H>(s, p))
        .child(ui::divider(p))
        .child(layout::workspace::<H>(s, p, panel_sz, body_el));
    if let Some(panel) = stream::message_log::<H>(s, p) {
        root = root.child(ui::divider(p)).child(panel);
    }
    root.child(ui::divider(p))
        .child(stream::fleet_bar::<H>(s, p))
        .child(ui::divider(p))
        .child(
            row()
                .key("agent-dashboard-footer")
                .w_full()
                .h(24.0)
                .px(12.0)
                .gap(12.0)
                .center_y()
                .fill(p.bg_deep)
                .child(
                    text(footer_label(s.dashboard().snapshot.as_ref()).to_owned())
                        .font(ui::META)
                        .color(p.muted)
                        .truncate(),
                )
                .child(
                    text(editor::footer_note(s.dashboard()))
                        .font(ui::META)
                        .color(p.faint)
                        .truncate(),
                ),
        )
}

/// Small text summary used by the scene/test tooling and error states.
pub fn status_label(state: &crate::State) -> String {
    let load = match state.load {
        LoadPhase::Idle => "idle",
        LoadPhase::Loading => "loading",
        LoadPhase::Ready => "ready",
        LoadPhase::Unavailable => "unavailable",
        LoadPhase::Failed => "failed",
    };
    format!(
        "{load} · {} · {}",
        state.lens.label(),
        state.detail.as_ref().map(|d| d.key()).unwrap_or_default()
    )
}
