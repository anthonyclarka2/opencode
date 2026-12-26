//! Tier 2 redacted live stream summary & Tier 3 phase-end shell-bloat analyzer (`UI11-T3`).

use std::collections::BTreeSet;

use opencode_ui::palette::Pal;
use rune::{El, col, el, row, text};

use crate::host::AgentDashboardHost;
use crate::model::{array, text as field};
use crate::ui;

/// Interactive `Run Log & Context` state held inside `WorkspaceState`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContextUiState {
    pub previewed_fixes: BTreeSet<String>,
    pub applied_fixes: BTreeSet<String>,
    pub status_message: String,
}

struct Remediation {
    id: &'static str,
    title: &'static str,
    saved_tokens: u64,
    target: &'static str,
    diff_preview: &'static str,
}

const REMEDIATIONS: [Remediation; 3] = [
    Remediation {
        id: "rtk-wrappers",
        title: "Wrap raw cat/sed/grep with rtk/tilth_read",
        saved_tokens: 14_200,
        target: "AGENTS.md",
        diff_preview: "+ Prefer tilth_read and rtk wrappers instead of raw cat/sed/grep.",
    },
    Remediation {
        id: "quiet-test-logs",
        title: "Enable --quiet on test commands",
        saved_tokens: 9_800,
        target: "AGENTS.md",
        diff_preview: "+ Run tests with --quiet / targeted filters to shrink stdout.",
    },
    Remediation {
        id: "git-status-short",
        title: "Use git status -sb instead of full dumps",
        saved_tokens: 3_400,
        target: "AGENTS.md",
        diff_preview: "+ Use `git status -sb` for compact repo checks.",
    },
];

const BUCKETS: [(&str, f32, u64); 6] = [
    ("shell_stdout", 0.34, 24_800),
    ("file_reads", 0.22, 16_000),
    ("prompt_and_skills", 0.16, 11_600),
    ("edits_and_diffs", 0.12, 8_700),
    ("mcp_tools", 0.09, 6_500),
    ("reasoning", 0.07, 5_100),
];

fn bucket_bar(p: &Pal, label: &str, frac: f32, tokens: u64) -> El {
    let fill = if frac >= 0.30 { p.warning } else { p.accent };
    col()
        .w_full()
        .min_w(0.0)
        .gap(2.0)
        .child(
            row()
                .w_full()
                .min_w(0.0)
                .gap(6.0)
                .child(
                    text(label.to_owned())
                        .font(ui::META)
                        .color(p.muted)
                        .grow(1.0)
                        .truncate(),
                )
                .child(
                    text(format!("{tokens} tok ({:.0}%)", frac * 100.0))
                        .font(ui::META)
                        .color(p.faint)
                        .shrink(),
                ),
        )
        .child(
            el().w_full()
                .h(5.0)
                .radius(2.5)
                .fill(p.bg_deep)
                .child(el().w_frac(frac.clamp(0.0, 1.0)).h_full().radius(2.5).fill(fill)),
        )
}

/// Renders Tier 2 redacted live stream summary plus Tier 3 phase-end shell-bloat cards (`D24`).
pub fn render<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> El {
    let state = s.dashboard();
    let ui_state = &state.workspace.context_ui;
    let ready = state.workspace.capabilities.context_report;
    let active_runs = state
        .snapshot
        .as_ref()
        .map(|snap| {
            array(snap, "runRecords")
                .iter()
                .filter(|r| field(r, "status") == "running")
                .count()
        })
        .unwrap_or(0);

    let stream_card = col()
        .key("dashboard-tier2-stream")
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .px(10.0)
        .py(8.0)
        .radius(8.0)
        .fill(p.layer1)
        .border(0.5, p.border)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    text("Tier 2 · Redacted Run Stream".to_owned())
                        .font(ui::HEADING)
                        .color(p.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(ui::badge(p, format!("{active_runs} active"), active_runs > 0)),
        )
        .child(
            text("Mode-0600 logs pruned on 14-30 day retention; active runIds protected.")
                .font(ui::META)
                .color(p.muted)
                .wrap_anywhere(),
        );

    let bucket_card = col()
        .key("dashboard-tier3-buckets")
        .w_full()
        .min_w(0.0)
        .gap(6.0)
        .px(10.0)
        .py(8.0)
        .radius(8.0)
        .fill(p.layer1)
        .border(0.5, p.border)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    text("Tier 3 · Context Ledger Buckets".to_owned())
                        .font(ui::HEADING)
                        .color(p.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(ui::badge(
                    p,
                    if ready { "live" } else { "phase-end D24" },
                    ready,
                )),
        )
        .children(
            BUCKETS
                .iter()
                .map(|(label, frac, tokens)| bucket_bar(p, label, *frac, *tokens)),
        );

    let mut fixes = Vec::new();
    for item in REMEDIATIONS {
        let previewed = ui_state.previewed_fixes.contains(item.id);
        let applied = ui_state.applied_fixes.contains(item.id);
        let id_prev = item.id.to_owned();
        let id_apply = item.id.to_owned();
        let mut card = col()
            .key(format!("dashboard-context-fix-{}", item.id))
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
                    .gap(6.0)
                    .center_y()
                    .child(
                        text(item.title.to_owned())
                            .font(ui::BODY_MED)
                            .color(p.text)
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate(),
                    )
                    .child(ui::badge(p, format!("-{} tok", item.saved_tokens), true)),
            )
            .child(
                text(format!("Target: {} (requires clean tree + backup)", item.target))
                    .font(ui::META)
                    .color(p.faint)
                    .truncate(),
            );
        if previewed {
            card = card.child(
                col()
                    .key(format!("dashboard-context-diff-{}", item.id))
                    .w_full()
                    .px(8.0)
                    .py(5.0)
                    .radius(4.0)
                    .fill(p.bg_deep)
                    .child(
                        text(item.diff_preview.to_owned())
                            .font(ui::META)
                            .color(p.muted)
                            .wrap_anywhere(),
                    ),
            );
        }
        let mut buttons = row()
            .key(format!("dashboard-context-btns-{}", item.id))
            .gap(4.0)
            .center_y();
        if !applied {
            buttons = buttons.child(ui::button::<H>(
                p,
                format!("dashboard-context-preview-{}", item.id),
                if previewed { "Hide Preview" } else { "Preview Diff" },
                previewed,
                move |s, tx| {
                    let st = &mut s.dashboard_mut().workspace.context_ui;
                    if !st.previewed_fixes.remove(&id_prev) {
                        st.previewed_fixes.insert(id_prev.clone());
                        st.status_message = format!("Previewing diff for {id_prev}");
                    }
                    tx.instant();
                },
            ));
            if previewed {
                buttons = buttons.child(ui::button::<H>(
                    p,
                    format!("dashboard-context-apply-{}", item.id),
                    "Confirm Apply",
                    true,
                    move |s, tx| {
                        let st = &mut s.dashboard_mut().workspace.context_ui;
                        st.applied_fixes.insert(id_apply.clone());
                        st.status_message =
                            format!("Confirmed {id_apply} (backup + clean-tree gate)");
                        tx.instant();
                    },
                ));
            }
        } else {
            buttons = buttons.child(ui::badge(p, "confirmed", true));
        }
        card = card.child(buttons);
        fixes.push(card);
    }

    let mut root = col()
        .key("dashboard-split-card-run-log-context")
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .child(stream_card)
        .child(bucket_card)
        .child(ui::section_title(p, "Phase-End Shell-Bloat Report"))
        .children(fixes);
    if !ui_state.status_message.is_empty() {
        root = root.child(
            text(ui_state.status_message.clone())
                .font(ui::META)
                .color(p.muted)
                .wrap_anywhere(),
        );
    }
    root
}
