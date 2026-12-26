//! Chained authoring wizard (`UI12-T3`): Create Project -> Create Features -> Parallel EG Roadmap.

use opencode_ui::palette::Pal;
use rune::{El, Tx, col, el, row, text};

use crate::host::AgentDashboardHost;
use crate::ui;

/// Active wizard stage inside the modal overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WizardStage {
    #[default]
    Project,
    Features,
    Roadmap,
}

impl WizardStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Project => "1. Create Project",
            Self::Features => "2. Create Features",
            Self::Roadmap => "3. Create Roadmap",
        }
    }
}

/// Interactive authoring wizard state held inside `WorkspaceState` (zero `state.rs` / `App` bloat).
#[derive(Clone, Debug, PartialEq)]
pub struct WorkflowsUiState {
    pub open: bool,
    pub mode: &'static str,
    pub stage: WizardStage,
    pub desc_source: &'static str,
    pub editor_dock_active: bool,
    pub selected_name: &'static str,
    pub forge: &'static str,
    pub visibility: &'static str,
    pub sha256_supported: bool,
    pub forge_previewed: bool,
    pub forge_confirmed: bool,
    pub opt_in_research: bool,
    pub analysis_reviewed: bool,
    pub features_confirmed: bool,
    pub phase_count: u32,
    pub elephant_goldfish: bool,
    pub eg_running: bool,
    pub org_previewed: bool,
    pub org_confirmed: bool,
    pub status_message: String,
}

impl Default for WorkflowsUiState {
    fn default() -> Self {
        Self {
            open: false,
            mode: "new",
            stage: WizardStage::Project,
            desc_source: "inline",
            editor_dock_active: false,
            selected_name: "wyrde",
            forge: "gh",
            visibility: "private",
            sha256_supported: true,
            forge_previewed: false,
            forge_confirmed: false,
            opt_in_research: false,
            analysis_reviewed: false,
            features_confirmed: false,
            phase_count: 3,
            elephant_goldfish: false,
            eg_running: false,
            org_previewed: false,
            org_confirmed: false,
            status_message: String::new(),
        }
    }
}

const NAME_CANDIDATES: [(&str, &str); 3] = [
    ("wyrde", "clear"),
    ("rune-desk", "conflict"),
    ("skald-forge", "unknown"),
];

const EG_CRITICS: [&str; 6] = [
    "egm-design",
    "egm-zoom-out",
    "egm-comprehension",
    "egm-inventive-catalyst",
    "egm-implementation-readiness",
    "egm-synthesizer",
];

/// Opens the authoring wizard in `"new"` or `"existing"` mode.
pub fn open_wizard(host: &mut dyn AgentDashboardHost, mode: &'static str, tx: &mut Tx) {
    let w = &mut host.dashboard_mut().workspace.workflows_ui;
    w.open = true;
    w.mode = mode;
    w.stage = WizardStage::Project;
    w.status_message = if mode == "existing" {
        "Register an existing local repository".to_owned()
    } else {
        "Create a new project, then chain into Features and Roadmap".to_owned()
    };
    tx.instant();
}

/// Closes the authoring wizard overlay.
pub fn close_wizard(host: &mut dyn AgentDashboardHost, tx: &mut Tx) {
    host.dashboard_mut().workspace.workflows_ui.open = false;
    tx.instant();
}

fn collision_badge(p: &Pal, status: &str) -> El {
    let ok = status == "clear";
    ui::badge(p, status.to_owned(), ok)
}

fn project_stage<H: AgentDashboardHost + 'static>(p: &Pal, w: &WorkflowsUiState) -> El {
    let desc_buttons = [("inline", "Inline"), ("import", "Import File"), ("editor", "$EDITOR")]
        .iter()
        .map(|(id, label)| {
            let id = *id;
            ui::button::<H>(
                p,
                format!("dashboard-wf-desc-{id}"),
                *label,
                w.desc_source == id,
                move |s, tx| {
                    let st = &mut s.dashboard_mut().workspace.workflows_ui;
                    st.desc_source = id;
                    st.editor_dock_active = id == "editor";
                    if id == "editor" {
                        st.status_message =
                            "Terminal-dock $EDITOR armed; watching temp .md for save/exit"
                                .to_owned();
                    }
                    tx.instant();
                },
            )
        });

    let name_rows = NAME_CANDIDATES.iter().map(|(name, status)| {
        let name = *name;
        row()
            .key(format!("dashboard-wf-name-{name}"))
            .w_full()
            .min_w(0.0)
            .gap(6.0)
            .center_y()
            .child(ui::button::<H>(
                p,
                format!("dashboard-wf-pick-{name}"),
                name,
                w.selected_name == name,
                move |s, tx| {
                    s.dashboard_mut().workspace.workflows_ui.selected_name = name;
                    tx.instant();
                },
            ))
            .child(el().grow(1.0).min_w(0.0))
            .child(collision_badge(p, status))
    });

    let mut actions = row()
        .key("dashboard-wf-project-actions")
        .w_full()
        .gap(6.0)
        .center_y();
    if !w.forge_confirmed {
        actions = actions.child(ui::button::<H>(
            p,
            "dashboard-wf-forge-preview",
            if w.forge_previewed {
                "Hide Forge Preview"
            } else {
                "Preview Forge Create"
            },
            w.forge_previewed,
            |s, tx| {
                let st = &mut s.dashboard_mut().workspace.workflows_ui;
                st.forge_previewed = !st.forge_previewed;
                tx.instant();
            },
        ));
        if w.forge_previewed {
            actions = actions.child(ui::button::<H>(
                p,
                "dashboard-wf-forge-confirm",
                "Confirm Create Project",
                true,
                |s, tx| {
                    let st = &mut s.dashboard_mut().workspace.workflows_ui;
                    st.forge_confirmed = true;
                    st.status_message = format!(
                        "Project '{}' confirmed on {} ({}, sha256={})",
                        st.selected_name, st.forge, st.visibility, st.sha256_supported
                    );
                    tx.instant();
                },
            ));
        }
    } else {
        actions = actions.child(ui::button::<H>(
            p,
            "dashboard-wf-start-features",
            "Start Features Workflow",
            true,
            |s, tx| {
                let st = &mut s.dashboard_mut().workspace.workflows_ui;
                st.stage = WizardStage::Features;
                st.status_message = "Drafting features (research off by default per D20)".to_owned();
                tx.instant();
            },
        ));
    }

    let mut body = col()
        .key("dashboard-wf-stage-project")
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .child(row().gap(4.0).center_y().children(desc_buttons));

    if w.editor_dock_active {
        body = body.child(
            row()
                .key("dashboard-wf-terminal-dock")
                .w_full()
                .px(8.0)
                .py(5.0)
                .radius(6.0)
                .fill(p.bg_deep)
                .gap(6.0)
                .center_y()
                .child(ui::badge(p, "terminal-dock", true))
                .child(
                    text("Watching mode-0600 temp description file for $EDITOR save/exit".to_owned())
                        .font(ui::META)
                        .color(p.muted)
                        .truncate(),
                ),
        );
    }

    body = body
        .child(ui::section_title(p, "Name Collisions"))
        .children(name_rows)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(ui::button::<H>(
                    p,
                    "dashboard-wf-forge-toggle",
                    format!("Forge: {}", w.forge),
                    false,
                    |s, tx| {
                        let st = &mut s.dashboard_mut().workspace.workflows_ui;
                        st.forge = if st.forge == "gh" { "tg" } else { "gh" };
                        st.sha256_supported = st.forge == "gh";
                        tx.instant();
                    },
                ))
                .child(ui::button::<H>(
                    p,
                    "dashboard-wf-vis-toggle",
                    w.visibility,
                    false,
                    |s, tx| {
                        let st = &mut s.dashboard_mut().workspace.workflows_ui;
                        st.visibility = if st.visibility == "private" {
                            "public"
                        } else {
                            "private"
                        };
                        tx.instant();
                    },
                ))
                .child(ui::badge(
                    p,
                    if w.sha256_supported {
                        "SHA-256 supported"
                    } else {
                        "SHA-1 fallback"
                    },
                    w.sha256_supported,
                )),
        )
        .child(actions);
    body
}

fn features_stage<H: AgentDashboardHost + 'static>(p: &Pal, w: &WorkflowsUiState) -> El {
    let mut actions = row()
        .key("dashboard-wf-features-actions")
        .w_full()
        .gap(6.0)
        .center_y();
    if !w.features_confirmed {
        actions = actions
            .child(ui::button::<H>(
                p,
                "dashboard-wf-analysis-review",
                if w.analysis_reviewed {
                    "Analysis Reviewed"
                } else {
                    "Review analysis.ts Gate"
                },
                w.analysis_reviewed,
                |s, tx| {
                    let st = &mut s.dashboard_mut().workspace.workflows_ui;
                    st.analysis_reviewed = true;
                    st.status_message = "Zero unresolved duplicates or contradictions".to_owned();
                    tx.instant();
                },
            ))
            .child(ui::button::<H>(
                p,
                "dashboard-wf-features-confirm",
                "Confirm Write FEATURES.md",
                w.analysis_reviewed,
                |s, tx| {
                    let st = &mut s.dashboard_mut().workspace.workflows_ui;
                    if st.analysis_reviewed {
                        st.features_confirmed = true;
                        st.status_message = "FEATURES.md approved; ready for Roadmap".to_owned();
                    } else {
                        st.status_message =
                            "Review analysis.ts gate before writing FEATURES.md".to_owned();
                    }
                    tx.instant();
                },
            ));
    } else {
        actions = actions.child(ui::button::<H>(
            p,
            "dashboard-wf-start-roadmap",
            "Create Roadmap",
            true,
            |s, tx| {
                let st = &mut s.dashboard_mut().workspace.workflows_ui;
                st.stage = WizardStage::Roadmap;
                st.status_message = "Parallel-first DAG ready (D21)".to_owned();
                tx.instant();
            },
        ));
    }

    col()
        .key("dashboard-wf-stage-features")
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .child(
            text("Stack: Rust / TypeScript · Runtime: Bun + Rune Desktop".to_owned())
                .font(ui::META)
                .color(p.muted)
                .truncate(),
        )
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(ui::button::<H>(
                    p,
                    "dashboard-wf-research-toggle",
                    if w.opt_in_research {
                        "[x] Opt-in Research (D20)"
                    } else {
                        "[ ] Opt-in Research (D20)"
                    },
                    w.opt_in_research,
                    |s, tx| {
                        let st = &mut s.dashboard_mut().workspace.workflows_ui;
                        st.opt_in_research = !st.opt_in_research;
                        st.status_message = if st.opt_in_research {
                            "Web/skill lookup opted in for this run".to_owned()
                        } else {
                            "Research disabled (zero network calls)".to_owned()
                        };
                        tx.instant();
                    },
                ))
                .child(ui::badge(
                    p,
                    if w.opt_in_research { "network on" } else { "offline" },
                    !w.opt_in_research,
                )),
        )
        .child(actions)
}

fn roadmap_stage<H: AgentDashboardHost + 'static>(p: &Pal, w: &WorkflowsUiState) -> El {
    let mut body = col()
        .key("dashboard-wf-stage-roadmap")
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(text("Phases".to_owned()).font(ui::META).color(p.muted))
                .child(ui::button::<H>(
                    p,
                    "dashboard-wf-phases-dec",
                    "-",
                    false,
                    |s, tx| {
                        let st = &mut s.dashboard_mut().workspace.workflows_ui;
                        st.phase_count = st.phase_count.saturating_sub(1).max(1);
                        tx.instant();
                    },
                ))
                .child(ui::badge(p, format!("{}", w.phase_count), false))
                .child(ui::button::<H>(
                    p,
                    "dashboard-wf-phases-inc",
                    "+",
                    false,
                    |s, tx| {
                        let st = &mut s.dashboard_mut().workspace.workflows_ui;
                        st.phase_count = (st.phase_count + 1).min(12);
                        tx.instant();
                    },
                ))
                .child(el().grow(1.0).min_w(0.0))
                .child(ui::button::<H>(
                    p,
                    "dashboard-wf-eg-toggle",
                    if w.elephant_goldfish {
                        "[x] Elephant Goldfish"
                    } else {
                        "[ ] Elephant Goldfish"
                    },
                    w.elephant_goldfish,
                    |s, tx| {
                        let st = &mut s.dashboard_mut().workspace.workflows_ui;
                        st.elephant_goldfish = !st.elephant_goldfish;
                        st.eg_running = st.elephant_goldfish;
                        tx.instant();
                    },
                )),
        )
        .child(
            col()
                .key("dashboard-wf-dag-preview")
                .w_full()
                .px(8.0)
                .py(6.0)
                .radius(6.0)
                .fill(p.bg_deep)
                .gap(3.0)
                .child(
                    text(format!(
                        "Parallel DAG (D21): Wave 1 (P1 || P2) -> Wave 2 ({} phases total, ** DRAFT only)",
                        w.phase_count
                    ))
                    .font(ui::META)
                    .color(p.text)
                    .wrap_anywhere(),
                )
                .child(
                    text("Zero auto-approvals or auto-launches on Org import.".to_owned())
                        .font(ui::META)
                        .color(p.faint)
                        .truncate(),
                ),
        );

    if w.elephant_goldfish {
        let critic_badges = EG_CRITICS.iter().map(|c| {
            ui::badge(p, (*c).to_owned(), w.eg_running)
        });
        body = body.child(
            el().key("dashboard-wf-eg-critics")
                .w_full()
                .scroll_x()
                .scroll_x_wheel(true)
                .child(row().gap(4.0).children(critic_badges)),
        );
    }

    let mut actions = row()
        .key("dashboard-wf-roadmap-actions")
        .w_full()
        .gap(6.0)
        .center_y()
        .child(ui::button::<H>(
            p,
            "dashboard-wf-org-preview",
            if w.org_previewed {
                "Hide Org Preview"
            } else {
                "Preview Org Import"
            },
            w.org_previewed,
            |s, tx| {
                let st = &mut s.dashboard_mut().workspace.workflows_ui;
                st.org_previewed = !st.org_previewed;
                tx.instant();
            },
        ));
    if w.org_previewed && !w.org_confirmed {
        actions = actions.child(ui::button::<H>(
            p,
            "dashboard-wf-org-confirm",
            "Confirm Import (** DRAFT)",
            true,
            |s, tx| {
                let st = &mut s.dashboard_mut().workspace.workflows_ui;
                st.org_confirmed = true;
                st.status_message =
                    "Imported DRAFT roadmap into dispatch.org preview (zero auto-launches)"
                        .to_owned();
                tx.instant();
            },
        ));
    } else if w.org_confirmed {
        actions = actions.child(ui::badge(p, "imported DRAFT", true));
    }
    body.child(actions)
}

/// Renders the chained authoring wizard overlay when `workspace.workflows_ui.open` is true.
pub fn overlay<H: AgentDashboardHost + 'static>(s: &H, p: &Pal, panel_sz: [f32; 2]) -> Option<El> {
    let ws = &s.dashboard().workspace;
    let w = &ws.workflows_ui;
    if !w.open {
        return None;
    }
    let stage_el = match w.stage {
        WizardStage::Project => project_stage::<H>(p, w),
        WizardStage::Features => features_stage::<H>(p, w),
        WizardStage::Roadmap => roadmap_stage::<H>(p, w),
    };
    let modal_w = (panel_sz[0] - 48.0).clamp(320.0, 620.0);
    let left = ((panel_sz[0] - modal_w) * 0.5).max(12.0);
    let tabs = [WizardStage::Project, WizardStage::Features, WizardStage::Roadmap]
        .iter()
        .map(|stage| {
            let stage = *stage;
            ui::button::<H>(
                p,
                format!(
                    "dashboard-wf-tab-{}",
                    stage.label().to_ascii_lowercase().replace([' ', '.'], "-")
                ),
                stage.label(),
                w.stage == stage,
                move |s, tx| {
                    s.dashboard_mut().workspace.workflows_ui.stage = stage;
                    tx.instant();
                },
            )
        });

    let mut card = col()
        .key("dashboard-workflows-wizard")
        .role("dialog")
        .label("Project Authoring Wizard")
        .absolute(left, 44.0)
        .w(modal_w)
        .max_h((panel_sz[1] - 80.0).max(260.0))
        .gap(10.0)
        .px(14.0)
        .py(12.0)
        .radius(10.0)
        .fill(p.layer1)
        .border(1.0, p.accent)
        .raise()
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    text(if w.mode == "existing" {
                        "Add Existing Project"
                    } else {
                        "New Project Workflow"
                    }
                    .to_owned())
                    .font(ui::TITLE)
                    .color(p.text)
                    .grow(1.0)
                    .truncate(),
                )
                .child(ui::badge(
                    p,
                    if ws.capabilities.workflows {
                        "live"
                    } else {
                        "local draft"
                    },
                    ws.capabilities.workflows,
                ))
                .child(ui::button::<H>(
                    p,
                    "dashboard-wf-close",
                    "Close",
                    false,
                    |s, tx| close_wizard(s, tx),
                )),
        )
        .child(
            el().w_full()
                .scroll_x()
                .scroll_x_wheel(true)
                .child(row().gap(4.0).children(tabs)),
        )
        .child(ui::divider(p))
        .child(stage_el);

    if !w.status_message.is_empty() {
        card = card.child(
            text(w.status_message.clone())
                .font(ui::META)
                .color(p.muted)
                .wrap_anywhere(),
        );
    }
    Some(card)
}
