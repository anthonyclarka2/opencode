//! Miller-column workspace: Projects -> Phases -> Tasks -> Detail, with active focus chrome,
//! independent vertical scrollers, one shared horizontal scrollbar, and `Fixed` / `Auto` / `Manual`
//! column sizing (`UI8-T2`).

use opencode_ui::palette::Pal;
use rune::{Color, Cursor, Drag, El, Phase, Tx, col, el, row, text};
use rune_kit::ScrollBar as _;

use crate::detail;
use crate::host::AgentDashboardHost;
use crate::layout::ColumnWidthMode;
use crate::model::{
    DetailTarget, Lens, array, flag, phase_by_id, phase_ids, project_by_name, project_names,
    task_by_id, task_ids, text as field,
};
use crate::selection;
use crate::state::{Event, State};
use crate::ui;

const MIN_COL_WIDTHS: [f32; 4] = [180.0, 200.0, 240.0, 360.0];
const MAX_COL_WIDTHS: [f32; 4] = [360.0, 400.0, 520.0, 840.0];

fn column_header(p: &Pal, index: usize, title: &str, badge: El, active: bool) -> El {
    col()
        .w_full()
        .shrink()
        .fill(if active { p.layer1 } else { p.bg_base })
        .child(
            el().key(format!("dashboard-col-{index}-accent"))
                .w_full()
                .h(2.0)
                .fill(if active { p.accent } else { Color::TRANSPARENT })
                .a11y_hidden(),
        )
        .child(
            row()
                .key(format!("dashboard-col-{index}-header"))
                .w_full()
                .h(34.0)
                .px(10.0)
                .gap(6.0)
                .center_y()
                .child(
                    text(title.to_owned())
                        .font(ui::HEADING)
                        .color(p.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(badge),
        )
}

struct ColumnShellSpec<'a> {
    index: usize,
    title: &'a str,
    count: usize,
    width: f32,
    active: bool,
    rows: Vec<El>,
    empty_message: &'a str,
}

fn column_shell<H: AgentDashboardHost + 'static>(p: &Pal, spec: ColumnShellSpec<'_>) -> El {
    let ColumnShellSpec {
        index,
        title,
        count,
        width,
        active,
        rows,
        empty_message,
    } = spec;
    let body = if rows.is_empty() {
        col()
            .w_full()
            .min_w(0.0)
            .child(ui::empty_state(p, empty_message))
    } else {
        col().w_full().min_w(0.0).gap(1.0).children(rows)
    };
    let scroll = opencode_ui::scroller::scroller(format!("dashboard-col-{index}-scroll"))
        .always_visible()
        .build::<H>(
            p,
            col().w_full().h_full().grow(1.0).min_h(0.0),
            col()
                .w_full()
                .min_w(0.0)
                .gap(1.0)
                .px(4.0)
                .py(4.0)
                .child(body),
        );
    col()
        .key(format!("dashboard-column-{index}"))
        .w(width)
        .h_full()
        .min_h(0.0)
        .shrink()
        .fill(p.bg_base)
        .border(
            if active { 1.0 } else { 0.5 },
            if active { p.accent } else { p.border },
        )
        .child(column_header(
            p,
            index,
            title,
            ui::badge(p, count.to_string(), active),
            active,
        ))
        .child(ui::divider(p))
        .child(col().w_full().h_full().grow(1.0).min_h(0.0).child(scroll))
}

fn case_row<H: AgentDashboardHost + 'static>(
    p: &Pal,
    key: String,
    title: String,
    meta: String,
    selected: bool,
    disabled: bool,
    on_click: impl Fn(&mut H, &mut Tx) + 'static,
) -> El {
    let a11y = title.clone();
    col()
        .key(key)
        .role("button")
        .label(a11y)
        .w_full()
        .min_w(0.0)
        .px(8.0)
        .py(5.0)
        .gap(1.0)
        .radius(6.0)
        .fill(if selected { p.row_active } else { p.bg_base })
        .a11y_selected(selected)
        .focusable(true)
        .hover(p.hover)
        .press(p.pressed)
        .on_press(move |s: &mut H, tx: &mut Tx| on_click(s, tx))
        .child(
            text(title)
                .font(ui::BODY_MED)
                .color(if disabled { p.faint } else { p.text })
                .w_full()
                .min_w(0.0)
                .truncate(),
        )
        .child(
            text(meta)
                .font(ui::META)
                .color(if disabled { p.faint } else { p.muted })
                .w_full()
                .min_w(0.0)
                .truncate(),
        )
}

fn project_column<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, width: f32, active: bool) -> El {
    let state = s.dashboard();
    let Some(snapshot) = state.snapshot.as_ref() else {
        return column_shell::<H>(
            p,
            ColumnShellSpec {
                index: 0,
                title: "Projects",
                count: 0,
                width,
                active,
                rows: Vec::new(),
                empty_message: "No projects in snapshot",
            },
        );
    };
    let names = project_names(snapshot);
    let rows: Vec<El> = names
        .iter()
        .map(|name| {
            let project = project_by_name(snapshot, name);
            let available = project.is_some_and(|p| flag(p, "available"));
            let path = project.map(|p| field(p, "path")).unwrap_or("");
            let meta = if available {
                format!(
                    "{}/{}",
                    field(project.unwrap_or(&serde_json::Value::Null), "base"),
                    path
                )
            } else {
                format!("Unavailable · {path}")
            };
            let selected = state.project.as_deref() == Some(name.as_str());
            let click_name = name.clone();
            case_row::<H>(
                p,
                format!("dashboard-project-{name}"),
                name.clone(),
                meta,
                selected,
                !available,
                move |s: &mut H, tx: &mut Tx| selection::click_project(s, &click_name, tx),
            )
        })
        .collect();
    column_shell::<H>(
        p,
        ColumnShellSpec {
            index: 0,
            title: "Projects",
            count: names.len(),
            width,
            active,
            rows,
            empty_message: "No projects",
        },
    )
}

fn phase_column<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, width: f32, active: bool) -> El {
    let state = s.dashboard();
    let Some(snapshot) = state.snapshot.as_ref() else {
        return column_shell::<H>(
            p,
            ColumnShellSpec {
                index: 1,
                title: "Phases",
                count: 0,
                width,
                active,
                rows: Vec::new(),
                empty_message: "Select a project",
            },
        );
    };
    let Some(project) = state.project.as_deref() else {
        return column_shell::<H>(
            p,
            ColumnShellSpec {
                index: 1,
                title: "Phases",
                count: 0,
                width,
                active,
                rows: Vec::new(),
                empty_message: "Select a project",
            },
        );
    };
    let ids = phase_ids(snapshot, project);
    let rows: Vec<El> = ids
        .iter()
        .map(|pid| {
            let phase = phase_by_id(snapshot, project, pid);
            let status = phase
                .map(crate::model::phase_display_status)
                .unwrap_or("PENDING");
            let review = phase.map(|v| field(v, "phaseReviewState")).unwrap_or("");
            let meta = if review.is_empty() {
                status.to_owned()
            } else {
                format!("{status} · {review}")
            };
            let selected = state.phase.as_deref() == Some(pid.as_str());
            let click_phase = pid.clone();
            case_row::<H>(
                p,
                format!("dashboard-phase-{project}-{pid}"),
                format!("Phase {pid}"),
                meta,
                selected,
                false,
                move |s: &mut H, tx: &mut Tx| selection::click_phase(s, &click_phase, tx),
            )
        })
        .collect();
    column_shell::<H>(
        p,
        ColumnShellSpec {
            index: 1,
            title: "Phases",
            count: ids.len(),
            width,
            active,
            rows,
            empty_message: "No phases for this project",
        },
    )
}

fn task_column<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, width: f32, active: bool) -> El {
    let state = s.dashboard();
    let Some(snapshot) = state.snapshot.as_ref() else {
        return column_shell::<H>(
            p,
            ColumnShellSpec {
                index: 2,
                title: "Tasks",
                count: 0,
                width,
                active,
                rows: Vec::new(),
                empty_message: "Select a phase",
            },
        );
    };
    let (Some(project), Some(phase)) = (state.project.as_deref(), state.phase.as_deref()) else {
        return column_shell::<H>(
            p,
            ColumnShellSpec {
                index: 2,
                title: "Tasks",
                count: 0,
                width,
                active,
                rows: Vec::new(),
                empty_message: "Select a phase",
            },
        );
    };
    let ids = task_ids(snapshot, project, phase);
    let rows: Vec<El> = ids
        .iter()
        .map(|tid| {
            let task = task_by_id(snapshot, project, tid);
            let title = task.map(|t| field(t, "title")).unwrap_or("Untitled task");
            let task_state = task.map(|t| field(t, "state")).unwrap_or("DRAFT");
            let revision = task.map(|t| field(t, "revision")).unwrap_or("");
            let selected = state.task.as_deref() == Some(tid.as_str());
            let click_task = tid.clone();
            case_row::<H>(
                p,
                format!("dashboard-task-{project}-{tid}"),
                format!("{tid} · {title}"),
                format!(
                    "{task_state} · rev {}",
                    revision.chars().take(8).collect::<String>()
                ),
                selected,
                false,
                move |s: &mut H, tx: &mut Tx| selection::click_task(s, &click_task, tx),
            )
        })
        .collect();
    column_shell::<H>(
        p,
        ColumnShellSpec {
            index: 2,
            title: "Tasks",
            count: ids.len(),
            width,
            active,
            rows,
            empty_message: "No org tasks in this phase",
        },
    )
}

fn detail_column<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, width: f32, active: bool) -> El {
    let badge_label = if s
        .dashboard()
        .snapshot
        .as_ref()
        .is_some_and(crate::editor::editable)
    {
        "editable"
    } else {
        "read only"
    };
    col()
        .key("dashboard-column-3")
        .w(width)
        .h_full()
        .min_h(0.0)
        .shrink()
        .fill(p.bg_base)
        .border(
            if active { 1.0 } else { 0.5 },
            if active { p.accent } else { p.border },
        )
        .child(column_header(
            p,
            3,
            "Detail",
            ui::badge(p, badge_label, active),
            active,
        ))
        .child(ui::divider(p))
        .child(
            col()
                .w_full()
                .h_full()
                .grow(1.0)
                .min_h(0.0)
                .child(detail::render::<H>(s, p)),
        )
}

fn auto_column_widths(state: &State, avail_w: f32) -> [f32; 4] {
    let Some(snapshot) = state.snapshot.as_ref() else {
        return [210.0, 230.0, 290.0, 460.0];
    };
    let proj_chars = project_names(snapshot)
        .iter()
        .map(|name| {
            let path_len = project_by_name(snapshot, name)
                .map(|p| field(p, "path").chars().count() + 6)
                .unwrap_or(0);
            name.chars().count().max(path_len)
        })
        .max()
        .unwrap_or(14);
    let phase_chars = state
        .project
        .as_deref()
        .map(|proj| {
            phase_ids(snapshot, proj)
                .iter()
                .map(|pid| {
                    let status_len = phase_by_id(snapshot, proj, pid)
                        .map(|ph| {
                            crate::model::phase_display_status(ph).chars().count()
                                + field(ph, "phaseReviewState").chars().count()
                                + 4
                        })
                        .unwrap_or(8);
                    (pid.chars().count() + 6).max(status_len)
                })
                .max()
                .unwrap_or(16)
        })
        .unwrap_or(16);
    let task_chars = match (state.project.as_deref(), state.phase.as_deref()) {
        (Some(proj), Some(ph)) => task_ids(snapshot, proj, ph)
            .iter()
            .map(|tid| {
                task_by_id(snapshot, proj, tid)
                    .map(|t| field(t, "title").chars().count() + tid.chars().count() + 4)
                    .unwrap_or(20)
            })
            .max()
            .unwrap_or(24),
        _ => 24,
    };

    let c0 = (proj_chars as f32 * 7.0 + 36.0).clamp(MIN_COL_WIDTHS[0], MAX_COL_WIDTHS[0]);
    let c1 = (phase_chars as f32 * 7.0 + 36.0).clamp(MIN_COL_WIDTHS[1], MAX_COL_WIDTHS[1]);
    let c2 = (task_chars as f32 * 7.0 + 40.0).clamp(MIN_COL_WIDTHS[2], MAX_COL_WIDTHS[2]);
    let c3 = (avail_w - (c0 + c1 + c2 + 20.0)).clamp(440.0, MAX_COL_WIDTHS[3]);
    [c0, c1, c2, c3]
}

fn resolve_column_widths(state: &State, panel_w: f32) -> [f32; 4] {
    let ws = &state.workspace;
    let avail_w = if ws.split_open && panel_w >= crate::layout::COMPACT_BREAKPOINT {
        let split_w = if ws.split_expanded {
            (panel_w * 0.58).clamp(360.0, (panel_w - 280.0).max(360.0))
        } else {
            ws.split_width.clamp(280.0, (panel_w * 0.46).max(280.0))
        };
        (panel_w - split_w).max(360.0)
    } else {
        panel_w
    };
    match ws.column_width_mode {
        ColumnWidthMode::Fixed => {
            let detail_w = (avail_w - 840.0).clamp(480.0, 760.0);
            [230.0, 270.0, 320.0, detail_w]
        }
        ColumnWidthMode::Auto => auto_column_widths(state, avail_w),
        ColumnWidthMode::Manual => [
            ws.column_widths[0].clamp(MIN_COL_WIDTHS[0], MAX_COL_WIDTHS[0]),
            ws.column_widths[1].clamp(MIN_COL_WIDTHS[1], MAX_COL_WIDTHS[1]),
            ws.column_widths[2].clamp(MIN_COL_WIDTHS[2], MAX_COL_WIDTHS[2]),
            ws.column_widths[3].clamp(MIN_COL_WIDTHS[3], MAX_COL_WIDTHS[3]),
        ],
    }
}

fn column_splitter<H: AgentDashboardHost + 'static>(
    p: &Pal,
    index: usize,
    seed_widths: [f32; 4],
) -> El {
    row()
        .key(format!("dashboard-col-resize-{index}"))
        .w(5.0)
        .h_full()
        .shrink()
        .center()
        .hover(p.hover)
        .cursor(Cursor::ResizeColumn)
        .on_drag(move |s: &mut H, d: &mut Drag, tx: &mut Tx| match d.phase {
            Phase::Down => {
                let ws = &mut s.dashboard_mut().workspace;
                if ws.column_width_mode != ColumnWidthMode::Manual {
                    ws.column_widths = seed_widths;
                    ws.column_width_mode = ColumnWidthMode::Manual;
                }
                let start = ws.column_widths[index];
                ws.drag_col_start = Some((index, start));
                tx.instant();
            }
            Phase::Move => {
                let ws = &mut s.dashboard_mut().workspace;
                if let Some((idx, start)) = ws.drag_col_start
                    && idx == index
                {
                    let next = (start + d.dx).clamp(MIN_COL_WIDTHS[index], MAX_COL_WIDTHS[index]);
                    if (ws.column_widths[index] - next).abs() >= 0.5 {
                        ws.column_widths[index] = next;
                        tx.instant();
                    } else {
                        tx.live_only();
                    }
                } else {
                    tx.live_only();
                }
            }
            Phase::Up => {
                let ws = &mut s.dashboard_mut().workspace;
                if !d.cancelled()
                    && let Some((idx, start)) = ws.drag_col_start
                    && idx == index
                {
                    ws.column_widths[index] =
                        (start + d.dx).clamp(MIN_COL_WIDTHS[index], MAX_COL_WIDTHS[index]);
                }
                ws.drag_col_start = None;
                tx.instant();
            }
        })
        .child(el().w(0.5).h_full().fill(p.border).a11y_hidden())
}

pub(crate) fn browse<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, panel_sz: [f32; 2]) -> El {
    let state = s.dashboard();
    let active_col = if state.lens == Lens::Browse {
        state.column.min(3)
    } else {
        usize::MAX
    };
    let wide = panel_sz[0] >= 940.0;
    if wide {
        let widths = resolve_column_widths(state, panel_sz[0]);
        let h_bar = opencode_ui::scroller::native_bar(p)
            .horizontal()
            .always_visible();
        row()
            .key("dashboard-strip")
            .w_full()
            .h_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll_x()
            .scroll_x_wheel(true)
            .scroll_mouse_drag(true)
            .child(project_column::<H>(s, p, widths[0], active_col == 0))
            .child(column_splitter::<H>(p, 0, widths))
            .child(phase_column::<H>(s, p, widths[1], active_col == 1))
            .child(column_splitter::<H>(p, 1, widths))
            .child(task_column::<H>(s, p, widths[2], active_col == 2))
            .child(column_splitter::<H>(p, 2, widths))
            .child(detail_column::<H>(s, p, widths[3], active_col == 3))
            .child(column_splitter::<H>(p, 3, widths))
            .scroll_bar_styled(h_bar)
    } else {
        let column = state.column.min(3);
        let title = match column {
            0 => "Projects",
            1 => "Phases",
            2 => "Tasks",
            _ => "Detail",
        };
        let col_w = panel_sz[0].max(240.0);
        let body = match column {
            0 => project_column::<H>(s, p, col_w, true),
            1 => phase_column::<H>(s, p, col_w, true),
            2 => task_column::<H>(s, p, col_w, true),
            _ => detail_column::<H>(s, p, col_w, true),
        };
        col()
            .key("dashboard-compact")
            .w_full()
            .h_full()
            .grow(1.0)
            .min_h(0.0)
            .child(
                row()
                    .w_full()
                    .h(38.0)
                    .px(10.0)
                    .gap(6.0)
                    .center_y()
                    .fill(p.bg_deep)
                    .child(ui::button::<H>(
                        p,
                        "dashboard-compact-back",
                        "‹ Back",
                        false,
                        |s, tx| {
                            let effect =
                                crate::state::step(s.dashboard_mut(), Event::MoveColumn(-1));
                            crate::state::apply_effect(s, effect, tx);
                        },
                    ))
                    .child(
                        text(format!("{title} {}/4", column + 1))
                            .font(ui::HEADING)
                            .color(p.text)
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate(),
                    )
                    .child(ui::button::<H>(
                        p,
                        "dashboard-compact-next",
                        "Next ›",
                        false,
                        |s, tx| {
                            let effect =
                                crate::state::step(s.dashboard_mut(), Event::MoveColumn(1));
                            crate::state::apply_effect(s, effect, tx);
                        },
                    )),
            )
            .child(
                row()
                    .w_full()
                    .h_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .child(el().w_full().h_full().min_h(0.0).child(body)),
            )
    }
}

/// A small route/read-only summary used by the header and scene tree.
pub fn summary(snapshot: &serde_json::Value) -> String {
    format!(
        "{} projects · {} tasks · {} phases · {} notices · {} features · {} dags",
        array(snapshot, "projects").len(),
        array(snapshot, "tasks").len(),
        array(snapshot, "phases").len(),
        array(snapshot, "notices").len(),
        array(snapshot, "features").len(),
        array(snapshot, "dags").len(),
    )
}

/// Helper for keyboard reveal of the current column, exposed for scenes.
pub fn reveal_key(column: usize) -> String {
    format!("dashboard-column-{}", column.min(3))
}

pub fn selected_detail(state: &crate::State) -> Option<&DetailTarget> {
    state.detail.as_ref()
}
