//! Miller-column workspace: Projects -> Phases -> Tasks -> Detail, with a compact column mode.

use opencode_ui::palette::Pal;
use rune::{El, Tx, col, row, text};

use crate::detail;
use crate::host::AgentDashboardHost;
use crate::model::{
    DetailTarget, array, flag, phase_by_id, phase_ids, project_by_name, project_names, task_by_id,
    task_ids, text as field,
};
use crate::selection;
use crate::state::Event;
use crate::ui;

fn column_shell(
    p: &Pal,
    index: usize,
    title: &str,
    count: usize,
    width: f32,
    rows: Vec<El>,
    empty_message: &str,
) -> El {
    let body = if rows.is_empty() {
        col().w_full().child(ui::empty_state(p, empty_message))
    } else {
        col().w_full().gap(1.0).children(rows)
    };
    col()
        .key(format!("dashboard-column-{index}"))
        .w(width)
        .h_full()
        .min_h(0.0)
        .shrink()
        .fill(p.bg_base)
        .child(
            row()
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
                        .truncate(),
                )
                .child(ui::badge(p, count.to_string(), false)),
        )
        .child(ui::divider(p))
        .child(
            col().w_full().grow(1.0).min_h(0.0).child(
                rune::el()
                    .key(format!("dashboard-col-{index}-scroll"))
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(rune::ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(col().w_full().gap(1.0).px(4.0).py(4.0).child(body)),
            ),
        )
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

fn project_column<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, width: f32) -> El {
    let state = s.dashboard();
    let Some(snapshot) = state.snapshot.as_ref() else {
        return column_shell(
            p,
            0,
            "Projects",
            0,
            width,
            Vec::new(),
            "No projects in snapshot",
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
    column_shell(p, 0, "Projects", names.len(), width, rows, "No projects")
}

fn phase_column<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, width: f32) -> El {
    let state = s.dashboard();
    let Some(snapshot) = state.snapshot.as_ref() else {
        return column_shell(p, 1, "Phases", 0, width, Vec::new(), "Select a project");
    };
    let Some(project) = state.project.as_deref() else {
        return column_shell(p, 1, "Phases", 0, width, Vec::new(), "Select a project");
    };
    let ids = phase_ids(snapshot, project);
    let rows: Vec<El> = ids
        .iter()
        .map(|pid| {
            let phase = phase_by_id(snapshot, project, pid);
            let status = phase.map(|v| field(v, "phaseStatus")).unwrap_or("PENDING");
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
    column_shell(
        p,
        1,
        "Phases",
        ids.len(),
        width,
        rows,
        "No phases for this project",
    )
}

fn task_column<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, width: f32) -> El {
    let state = s.dashboard();
    let Some(snapshot) = state.snapshot.as_ref() else {
        return column_shell(p, 2, "Tasks", 0, width, Vec::new(), "Select a phase");
    };
    let (Some(project), Some(phase)) = (state.project.as_deref(), state.phase.as_deref()) else {
        return column_shell(p, 2, "Tasks", 0, width, Vec::new(), "Select a phase");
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
    column_shell(
        p,
        2,
        "Tasks",
        ids.len(),
        width,
        rows,
        "No org tasks in this phase",
    )
}

fn detail_column<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, width: f32) -> El {
    col()
        .key("dashboard-column-3")
        .w(width)
        .h_full()
        .min_h(0.0)
        .shrink()
        .fill(p.bg_base)
        .child(
            row()
                .w_full()
                .h(34.0)
                .px(10.0)
                .gap(6.0)
                .center_y()
                .child(
                    text("Detail".to_owned())
                        .font(ui::HEADING)
                        .color(p.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(ui::badge(
                    p,
                    if s.dashboard()
                        .snapshot
                        .as_ref()
                        .is_some_and(crate::editor::editable)
                    {
                        "editable"
                    } else {
                        "read only"
                    },
                    false,
                )),
        )
        .child(ui::divider(p))
        .child(detail::render::<H>(s, p))
}

pub(crate) fn browse<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, panel_sz: [f32; 2]) -> El {
    let wide = panel_sz[0] >= 940.0;
    if wide {
        let detail_w = (panel_sz[0] - 820.0).clamp(420.0, 760.0);
        row()
            .key("dashboard-strip")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll_x()
            .scroll_x_wheel(true)
            .scroll_mouse_drag(true)
            .child(project_column::<H>(s, p, 230.0))
            .child(phase_column::<H>(s, p, 270.0))
            .child(task_column::<H>(s, p, 320.0))
            .child(detail_column::<H>(s, p, detail_w))
    } else {
        let state = s.dashboard();
        let column = state.column.min(3);
        let title = match column {
            0 => "Projects",
            1 => "Phases",
            2 => "Tasks",
            _ => "Detail",
        };
        let body = match column {
            0 => project_column::<H>(s, p, panel_sz[0].max(240.0)),
            1 => phase_column::<H>(s, p, panel_sz[0].max(240.0)),
            2 => task_column::<H>(s, p, panel_sz[0].max(240.0)),
            _ => detail_column::<H>(s, p, panel_sz[0].max(240.0)),
        };
        col()
            .key("dashboard-compact")
            .w_full()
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
                    .grow(1.0)
                    .min_h(0.0)
                    .child(rune::el().w_full().h_full().min_h(0.0).child(body)),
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
