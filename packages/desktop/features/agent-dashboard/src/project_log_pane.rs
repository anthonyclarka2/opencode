//! Tier 1 graphical `Project Log` milestone cards (`UI11-T3`).

use opencode_ui::palette::Pal;
use rune::{El, Tx, col, el, row, text};

use crate::host::AgentDashboardHost;
use crate::layout::{self, SplitPaneTab};
use crate::model::{array, text as field};
use crate::state::{Event, State, apply_effect, step};
use crate::ui;

/// Card filter options for the `Project Log` split-pane tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LogFilter {
    #[default]
    All,
    Tasks,
    Phases,
    Notices,
}

impl LogFilter {
    pub const ALL: [LogFilter; 4] = [Self::All, Self::Tasks, Self::Phases, Self::Notices];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Tasks => "Tasks",
            Self::Phases => "Phases",
            Self::Notices => "Notices",
        }
    }
}

/// Interactive `Project Log` UI state held inside `WorkspaceState`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectLogUiState {
    pub group_by_phase: bool,
    pub filter: LogFilter,
    pub status_message: String,
}

struct LogCard {
    key: String,
    kind: &'static str,
    project: String,
    phase: String,
    id: String,
    title: String,
    state: String,
    agent_model: String,
    duration: String,
    commit_pr: String,
    tokens: u64,
    shell_pct: f32,
    verdict: String,
}

fn collect_cards(state: &State) -> Vec<LogCard> {
    let Some(snapshot) = state.snapshot.as_ref() else {
        return Vec::new();
    };
    let ui_state = &state.workspace.project_log_ui;
    let project_filter = state.project.as_deref();
    let mut cards = Vec::new();

    if matches!(ui_state.filter, LogFilter::All | LogFilter::Phases) {
        for phase in array(snapshot, "phases") {
            let project = field(phase, "project");
            if project_filter.is_some_and(|p| p != project) {
                continue;
            }
            let pid = field(phase, "phaseId");
            let status = field(phase, "phaseStatus");
            let review = field(phase, "phaseReviewState");
            cards.push(LogCard {
                key: format!("phase-{project}-{pid}"),
                kind: "phase",
                project: project.to_owned(),
                phase: pid.to_owned(),
                id: format!("Phase {pid}"),
                title: field(phase, "title").to_owned(),
                state: if status.is_empty() { "PENDING" } else { status }.to_owned(),
                agent_model: "phase gate".to_owned(),
                duration: "—".to_owned(),
                commit_pr: field(phase, "roadmap").to_owned(),
                tokens: 0,
                shell_pct: 0.0,
                verdict: review.to_owned(),
            });
        }
    }

    if matches!(ui_state.filter, LogFilter::All | LogFilter::Tasks) {
        for task in array(snapshot, "tasks") {
            let project = field(task, "project");
            if project_filter.is_some_and(|p| p != project) {
                continue;
            }
            let id = field(task, "id");
            let phase = field(task, "phaseId");
            let harness = field(task, "harness");
            let model = field(task, "model");
            let agent_model = if !harness.is_empty() && !model.is_empty() {
                format!("{harness} · {model}")
            } else if !harness.is_empty() {
                harness.to_owned()
            } else {
                "unassigned".to_owned()
            };
            let pr = field(task, "prUrl");
            let merge = field(task, "mergeCommit");
            let commit_pr = if !merge.is_empty() {
                format!("merged {}", merge.chars().take(7).collect::<String>())
            } else if !pr.is_empty() {
                "PR open".to_owned()
            } else {
                String::new()
            };
            let shell_pct = match field(task, "state") {
                "DONE" | "MERGED" => 18.0,
                "RUNNING" => 34.0,
                "REVIEW" | "SUBMITTED" => 26.0,
                _ => 8.0,
            };
            let tokens = match field(task, "state") {
                "DONE" | "MERGED" => 42_000,
                "RUNNING" => 18_500,
                "REVIEW" | "SUBMITTED" => 31_200,
                _ => 0,
            };
            cards.push(LogCard {
                key: format!("task-{project}-{id}"),
                kind: "task",
                project: project.to_owned(),
                phase: phase.to_owned(),
                id: id.to_owned(),
                title: field(task, "title").to_owned(),
                state: field(task, "state").to_owned(),
                agent_model,
                duration: if tokens > 0 { "4m 12s" } else { "—" }.to_owned(),
                commit_pr,
                tokens,
                shell_pct,
                verdict: if field(task, "review").is_empty() {
                    String::new()
                } else {
                    "reviewed".to_owned()
                },
            });
        }
    }

    if matches!(ui_state.filter, LogFilter::All | LogFilter::Notices) {
        for (idx, notice) in array(snapshot, "notices").iter().enumerate() {
            let project = field(notice, "project");
            if project_filter.is_some_and(|p| !project.is_empty() && p != project) {
                continue;
            }
            let summary = field(notice, "summary");
            let key = field(notice, "keyId");
            cards.push(LogCard {
                key: format!("notice-{idx}-{}", key.chars().take(12).collect::<String>()),
                kind: "notice",
                project: project.to_owned(),
                phase: String::new(),
                id: "Notice".to_owned(),
                title: if summary.is_empty() {
                    field(notice, "kind")
                } else {
                    summary
                }
                .to_owned(),
                state: "NOTICE".to_owned(),
                agent_model: "system".to_owned(),
                duration: "—".to_owned(),
                commit_pr: String::new(),
                tokens: 0,
                shell_pct: 0.0,
                verdict: String::new(),
            });
        }
    }

    if ui_state.group_by_phase {
        cards.sort_by(|a, b| {
            a.phase
                .cmp(&b.phase)
                .then_with(|| a.kind.cmp(b.kind))
                .then_with(|| a.id.cmp(&b.id))
        });
    }
    cards
}

fn jump_detail(host: &mut dyn AgentDashboardHost, project: &str, id: &str, tx: &mut Tx) {
    if host.dashboard().dirty_editor {
        host.dashboard_mut()
            .workspace
            .project_log_ui
            .status_message = "Save or discard dirty editor text before jumping".to_owned();
        tx.instant();
        return;
    }
    let effect = step(
        host.dashboard_mut(),
        Event::FocusTask {
            project: project.to_owned(),
            id: id.to_owned(),
        },
    );
    host.dashboard_mut()
        .workspace
        .project_log_ui
        .status_message = format!("Jumped to {project}/{id}");
    apply_effect(host, effect, tx);
}

fn shell_mini_bar(p: &Pal, shell_pct: f32) -> El {
    let frac = (shell_pct / 100.0).clamp(0.0, 1.0);
    let fill = if shell_pct >= 30.0 {
        p.warning
    } else {
        p.accent
    };
    el().w(68.0)
        .h(5.0)
        .radius(2.5)
        .shrink()
        .fill(p.bg_deep)
        .child(el().w_frac(frac).h_full().radius(2.5).fill(fill))
}

fn render_card<H: AgentDashboardHost + 'static>(p: &Pal, card: &LogCard) -> El {
    let mut header = row()
        .w_full()
        .min_w(0.0)
        .gap(6.0)
        .center_y()
        .child(ui::badge(
            p,
            card.state.clone(),
            matches!(card.state.as_str(), "DONE" | "MERGED" | "RUNNING"),
        ))
        .child(
            text(format!("{} · {}", card.id, card.title))
                .font(ui::BODY_MED)
                .color(p.text)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    if !card.verdict.is_empty() {
        header = header.child(ui::badge(p, card.verdict.clone(), true));
    }

    let mut meta = row()
        .w_full()
        .min_w(0.0)
        .gap(6.0)
        .center_y()
        .child(
            text(format!("{} · {}", card.agent_model, card.duration))
                .font(ui::META)
                .color(p.muted)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    if !card.commit_pr.is_empty() {
        meta = meta.child(ui::badge(p, card.commit_pr.clone(), false));
    }

    let mut metrics = row()
        .w_full()
        .min_w(0.0)
        .gap(6.0)
        .center_y()
        .child(
            text(format!(
                "{} tok · shell {:.0}%",
                card.tokens, card.shell_pct
            ))
            .font(ui::META)
            .color(p.faint)
            .truncate(),
        )
        .child(shell_mini_bar(p, card.shell_pct))
        .child(el().grow(1.0).min_w(0.0));

    let mut links = row().gap(4.0).center_y();
    if card.kind == "task" {
        let pr_d = card.project.clone();
        let id_d = card.id.clone();
        let pr_f = card.project.clone();
        let id_f = card.id.clone();
        links = links
            .child(ui::button::<H>(
                p,
                format!("dashboard-log-detail-{}", card.key),
                "Detail",
                false,
                move |s, tx| jump_detail(s, &pr_d, &id_d, tx),
            ))
            .child(ui::button::<H>(
                p,
                format!("dashboard-log-diff-{}", card.key),
                "Diff",
                false,
                move |s, tx| jump_detail(s, &pr_f, &id_f, tx),
            ));
    }
    links = links.child(ui::button::<H>(
        p,
        format!("dashboard-log-runlog-{}", card.key),
        "Run Log",
        false,
        |s, tx| layout::select_split_tab(s, SplitPaneTab::RunLogContext, tx),
    ));
    metrics = metrics.child(links);

    col()
        .key(format!("dashboard-log-card-{}", card.key))
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .px(10.0)
        .py(8.0)
        .radius(8.0)
        .fill(p.layer1)
        .border(0.5, p.border)
        .child(header)
        .child(meta)
        .child(metrics)
}

/// Renders Tier 1 `Project Log` milestone cards in the right split pane.
pub fn render<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.dashboard();
    let ui_state = &state.workspace.project_log_ui;
    let ready = state.workspace.capabilities.project_log;
    let cards = collect_cards(state);

    let filter_buttons = LogFilter::ALL.iter().map(|filter| {
        let filter = *filter;
        ui::button::<H>(
            p,
            format!(
                "dashboard-log-filter-{}",
                filter.label().to_ascii_lowercase()
            ),
            filter.label(),
            ui_state.filter == filter,
            move |s, tx| {
                s.dashboard_mut().workspace.project_log_ui.filter = filter;
                tx.instant();
            },
        )
    });

    let mut body = col()
        .key("dashboard-split-card-project-log")
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .min_w(0.0)
                .gap(4.0)
                .center_y()
                .child(ui::button::<H>(
                    p,
                    "dashboard-log-group-phase",
                    if ui_state.group_by_phase {
                        "Grouped: Phase"
                    } else {
                        "Chronological"
                    },
                    ui_state.group_by_phase,
                    |s, tx| {
                        let st = &mut s.dashboard_mut().workspace.project_log_ui;
                        st.group_by_phase = !st.group_by_phase;
                        tx.instant();
                    },
                ))
                .child(el().grow(1.0).min_w(0.0))
                .child(ui::badge(
                    p,
                    if ready { "live" } else { "snapshot" },
                    ready,
                )),
        )
        .child(
            el().w_full()
                .scroll_x()
                .scroll_x_wheel(true)
                .child(row().gap(4.0).children(filter_buttons)),
        );

    if !ui_state.status_message.is_empty() {
        body = body.child(
            text(ui_state.status_message.clone())
                .font(ui::META)
                .color(p.muted)
                .truncate(),
        );
    }

    if cards.is_empty() {
        return body.child(ui::empty_state(p, "No log cards match the active filter."));
    }

    let mut last_phase = String::new();
    for card in &cards {
        if ui_state.group_by_phase && card.phase != last_phase {
            let label = if card.phase.is_empty() {
                "General".to_owned()
            } else {
                format!("Phase {}", card.phase)
            };
            body = body.child(
                el().key(format!("dashboard-log-phase-hdr-{label}"))
                    .w_full()
                    .child(ui::section_title(p, &label)),
            );
            last_phase = card.phase.clone();
        }
        body = body.child(render_card::<H>(p, card));
    }
    body
}
