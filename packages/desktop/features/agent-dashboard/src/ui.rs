//! Shared styling and small Rune primitives for the dashboard.

use opencode_ui::palette::Pal;
use rune::{El, TextStyle, Tx, col, el, row, text};

use crate::host::AgentDashboardHost;

pub(crate) const TITLE: TextStyle = TextStyle::new(15.0, 600.0).lh(20.0).tracking(-0.1);
pub(crate) const HEADING: TextStyle = TextStyle::new(13.0, 560.0).lh(18.0).tracking(-0.04);
pub(crate) const BODY: TextStyle = TextStyle::new(13.0, 440.0).lh(20.0).tracking(-0.04);
pub(crate) const BODY_MED: TextStyle = TextStyle::new(13.0, 520.0).lh(20.0).tracking(-0.04);
pub(crate) const META: TextStyle = TextStyle::new(11.5, 450.0).lh(16.0);
pub(crate) const CODE: TextStyle = TextStyle::new(12.0, 440.0).lh(18.0).mono();

pub(crate) fn button<H: AgentDashboardHost + 'static>(
    p: &Pal,
    key: impl Into<String>,
    label: impl Into<String>,
    active: bool,
    on: impl Fn(&mut H, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let label = label.into();
    let a11y = label.clone();
    row()
        .key(key)
        .role("button")
        .label(a11y)
        .px(8.0)
        .py(4.0)
        .radius(6.0)
        .fill(if active { p.row_active } else { p.bg_deep })
        .border(0.5, if active { p.accent } else { p.border })
        .focusable(true)
        .hover(p.hover)
        .press(p.pressed)
        .on_press(move |s: &mut H, tx: &mut Tx| on(s, tx))
        .child(
            text(label)
                .font(META)
                .color(if active { p.text } else { p.muted })
                .truncate(),
        )
}

pub(crate) fn action_button<H: AgentDashboardHost + 'static>(
    p: &Pal,
    key: impl Into<String>,
    label: impl Into<String>,
    active: bool,
    enabled: bool,
    on: impl Fn(&mut H, &mut Tx) + 'static,
) -> El {
    let button = button::<H>(p, key, label, active, on);
    if enabled {
        button
    } else {
        button.disabled(true).opacity(0.45)
    }
}

pub(crate) fn badge(p: &Pal, label: impl Into<String>, active: bool) -> El {
    row()
        .px(6.0)
        .py(1.0)
        .radius(4.0)
        .fill(if active { p.accent } else { p.layer1 })
        .border(0.5, p.border)
        .child(
            text(label.into())
                .font(META)
                .color(if active { p.bg_base } else { p.muted })
                .truncate(),
        )
}

pub(crate) fn field_row(p: &Pal, label: &str, value: impl Into<String>) -> El {
    row()
        .w_full()
        .gap(8.0)
        .py(2.0)
        .child(
            text(label.to_owned())
                .font(META)
                .color(p.faint)
                .w(112.0)
                .shrink(),
        )
        .child(
            text(value.into())
                .font(BODY)
                .color(p.text)
                .grow(1.0)
                .min_w(0.0)
                .wrap_anywhere()
                .selectable(true),
        )
}

pub(crate) fn section_title(p: &Pal, label: &str) -> El {
    row()
        .w_full()
        .pt(10.0)
        .pb(4.0)
        .child(text(label.to_owned()).font(HEADING).color(p.muted))
}

pub(crate) fn block(p: &Pal, label: &str, content: &str, mono: bool) -> El {
    let style = if mono { CODE } else { BODY };
    let body = text(content.to_owned())
        .font(style)
        .color(p.text)
        .w_full()
        .min_w(0.0)
        .wrap_anywhere()
        .selectable(true);
    col()
        .w_full()
        .gap(4.0)
        .pt(8.0)
        .child(text(label.to_owned()).font(META).color(p.faint))
        .child(
            col()
                .w_full()
                .min_w(0.0)
                .px(10.0)
                .py(8.0)
                .radius(6.0)
                .fill(p.layer1)
                .border(0.5, p.border)
                .child(body),
        )
}

pub(crate) fn empty_state(p: &Pal, message: &str) -> El {
    col()
        .w_full()
        .grow(1.0)
        .py(18.0)
        .px(12.0)
        .justify_center()
        .child(
            text(message.to_owned())
                .font(BODY)
                .color(p.faint)
                .wrap_anywhere(),
        )
}

pub(crate) fn divider(p: &Pal) -> El {
    el().w_full().h(0.5).fill(p.border).a11y_hidden()
}
