//! Keyboard and pointer selection for the Miller columns and secondary lenses.

use rune::{Key, KeyEvent, Mods, Tx};

use crate::host::AgentDashboardHost;
use crate::model::{DetailTarget, Lens};
use crate::state::{Event, apply_effect, open, retry, step};

fn run(host: &mut dyn AgentDashboardHost, event: Event, tx: &mut Tx) {
    let effect = step(host.dashboard_mut(), event);
    apply_effect(host, effect, tx);
    tx.focus("agent-dashboard", true);
}

/// Handles dashboard-local keys when the dashboard root has focus.
pub fn key(host: &mut dyn AgentDashboardHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods != Mods::default() {
        if ev.mods.shift && matches!(ev.key, Key::Tab) {
            run(host, Event::PrevLens, tx);
            return true;
        }
        return false;
    }
    if matches!(&ev.key, Key::Escape) && host.dashboard().workspace.add_project_open {
        crate::toolbar::close_add_project(host, tx);
        return true;
    }
    if crate::existing_project::is_open(host.dashboard()) {
        if matches!(&ev.key, Key::Escape) {
            crate::existing_project::close(host, tx);
            return true;
        }
        return false;
    }
    if host.dashboard().workspace.workflows_ui.open {
        if matches!(&ev.key, Key::Escape) {
            crate::workflows_ui::close_wizard(host, tx);
            return true;
        }
        return false;
    }
    if matches!(&ev.key, Key::Escape) && host.dashboard().log.open {
        crate::controls::toggle_log(host, tx);
        return true;
    }
    let browse = host.dashboard().lens == Lens::Browse;
    let has_detail = host.dashboard().detail.is_some();
    match &ev.key {
        Key::Tab => {
            run(host, Event::NextLens, tx);
            true
        }
        Key::Escape => {
            if has_detail {
                run(host, Event::CloseDetail, tx);
                true
            } else if !browse {
                run(host, Event::BackToBrowse, tx);
                true
            } else {
                false
            }
        }
        Key::Left => {
            if browse || host.dashboard().column > 0 {
                run(host, Event::MoveColumn(-1), tx);
            } else {
                run(host, Event::BackToBrowse, tx);
            }
            true
        }
        Key::Right => {
            run(host, Event::MoveColumn(1), tx);
            true
        }
        Key::Up => {
            run(host, Event::MoveRow(-1), tx);
            true
        }
        Key::Down => {
            run(host, Event::MoveRow(1), tx);
            true
        }
        Key::Home => {
            if browse {
                run(host, Event::MoveColumn(-8), tx);
            } else {
                run(host, Event::SelectLensRow(0), tx);
            }
            true
        }
        Key::End => {
            if browse {
                run(host, Event::MoveColumn(8), tx);
            } else {
                let len = crate::remote::rows_or_local(host.dashboard(), host.dashboard().lens).len();
                if len > 0 {
                    run(host, Event::SelectLensRow(len - 1), tx);
                }
            }
            true
        }
        Key::Enter => {
            run(host, Event::Activate, tx);
            true
        }
        Key::Text(text) => match text.as_str() {
            "h" => {
                run(host, Event::MoveColumn(-1), tx);
                true
            }
            "l" => {
                run(host, Event::MoveColumn(1), tx);
                true
            }
            "k" => {
                run(host, Event::MoveRow(-1), tx);
                true
            }
            "j" => {
                run(host, Event::MoveRow(1), tx);
                true
            }
            "n" | "]" => {
                run(host, Event::NextLens, tx);
                true
            }
            "p" | "[" => {
                run(host, Event::PrevLens, tx);
                true
            }
            "b" => {
                run(host, Event::BackToBrowse, tx);
                true
            }
            "r" => {
                retry(host, tx);
                true
            }
            "m" => {
                crate::controls::toggle_log(host, tx);
                true
            }
            _ => false,
        },
        _ => false,
    }
}

pub fn open_dashboard(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    open(host, tx);
}

pub fn retry_dashboard(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    retry(host, tx);
}

pub fn click_lens(host: &mut dyn AgentDashboardHost, lens: Lens, tx: &mut Tx) {
    run(host, Event::SetLens(lens), tx);
}

pub fn click_project(host: &mut dyn AgentDashboardHost, project: &str, tx: &mut Tx) {
    run(host, Event::SelectProject(project.to_owned()), tx);
}

pub fn click_phase(host: &mut dyn AgentDashboardHost, phase: &str, tx: &mut Tx) {
    run(host, Event::SelectPhase(phase.to_owned()), tx);
}

pub fn click_task(host: &mut dyn AgentDashboardHost, task: &str, tx: &mut Tx) {
    run(host, Event::SelectTask(task.to_owned()), tx);
}

pub fn click_lens_row(host: &mut dyn AgentDashboardHost, index: usize, tx: &mut Tx) {
    run(host, Event::SelectLensRow(index), tx);
}

pub fn click_lens_row_open(host: &mut dyn AgentDashboardHost, index: usize, tx: &mut Tx) {
    run(host, Event::SelectLensRow(index), tx);
    run(host, Event::Activate, tx);
}

pub fn close_detail(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    run(host, Event::CloseDetail, tx);
}

pub fn back_to_browse(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    run(host, Event::BackToBrowse, tx);
}

pub fn open_notice_target(host: &mut dyn AgentDashboardHost, target: DetailTarget, tx: &mut Tx) {
    run(host, Event::OpenNoticeTarget(target), tx);
}
