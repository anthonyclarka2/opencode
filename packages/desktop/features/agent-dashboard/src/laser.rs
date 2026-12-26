//! Non-interactive GPU Manhattan laser trace overlay for dispatch and queue mutations (`UI8-T4`).
//!
//! Queries live element bounds via `rune::memo::window_layout_with` (`Cx::window_layout_with`),
//! routes an orthogonal path with rounded 90-degree turns along header and column gutters into one
//! clockwise perimeter loop around the target card, and animates a dashed stroke plus radial glow
//! over `workspace.laser_speed_ms`. Clears all path state to `0 B` upon completion or under
//! reduced motion.

use std::f32::consts::TAU;

use opencode_ui::palette::Pal;
use rune::shape::{Gradient, LineCap, LineJoin, Path, Shape, StrokeStyle};
use rune::{Color, El, Tx, el};

use crate::host::AgentDashboardHost;
use crate::state::State;

/// Corner radius in logical points for orthogonal 90-degree Manhattan turns.
const TURN_RADIUS: f32 = 6.0;
/// Radial glow radius at the leading laser head.
const HEAD_GLOW_RADIUS: f32 = 9.0;
/// Frame step (~60 Hz) used to schedule wakes until `start_clock + duration_secs`.
const FRAME_STEP_SECS: f64 = 1.0 / 60.0;

/// Active short-lived laser trace metadata stored in `WorkspaceState`.
///
/// Holds no retained `Path` or vertex buffers on `State`; geometry is built transiently per
/// active frame and cleared along with Rune's thread-local stroke scratch when flight completes.
#[derive(Clone, Debug, PartialEq)]
pub struct LaserFlight {
    pub source_key: String,
    pub target_key: String,
    pub start_clock: f64,
    pub duration_secs: f64,
}

fn quantize_rect(r: [f32; 4]) -> [i32; 4] {
    [
        r[0].round() as i32,
        r[1].round() as i32,
        r[2].round() as i32,
        r[3].round() as i32,
    ]
}

fn to_f32_rect(r: [i32; 4]) -> [f32; 4] {
    [r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32]
}

/// Heap bytes retained by `laser_flight` (`0` at rest and immediately after flight completion).
pub fn retained_path_bytes(state: &State) -> usize {
    state
        .workspace
        .laser_flight
        .as_ref()
        .map_or(0, |f| f.source_key.capacity() + f.target_key.capacity())
}

/// Starts a Manhattan laser trace from `source_key` to `target_key` for state-changing dispatch
/// and queue mutations (`Queue`, `Run`, `Run Next`, `Send to Top`, `Pause`).
///
/// Skips animation immediately when `workspace.laser_enabled` is `false` or host `reduced_motion`
/// is enabled.
pub fn trigger<H: AgentDashboardHost + 'static>(
    host: &mut H,
    tx: &mut Tx,
    source_key: impl Into<String>,
    target_key: impl Into<String>,
) {
    if !host.dashboard().workspace.laser_enabled || host.reduced_motion() {
        host.dashboard_mut().workspace.laser_flight = None;
        rune::shape::clear_stroke_scratch();
        return;
    }
    let start_clock = tx.clock();
    let speed_ms = host.dashboard().workspace.laser_speed_ms.clamp(100, 3_000);
    let duration_secs = f64::from(speed_ms) / 1_000.0;
    let end_clock = start_clock + duration_secs;
    host.dashboard_mut().workspace.laser_flight = Some(LaserFlight {
        source_key: source_key.into(),
        target_key: target_key.into(),
        start_clock,
        duration_secs,
    });
    tx.wake_at((start_clock + FRAME_STEP_SECS).min(end_clock));
    tx.instant();
}

/// Advances or retires the active laser flight on each kernel poll tick, freeing all buffers once
/// `duration_secs` elapses.
pub fn poll(host: &mut dyn AgentDashboardHost, tx: &mut Tx) -> bool {
    let Some((start_clock, duration_secs, enabled)) = host
        .dashboard_untracked()
        .workspace
        .laser_flight
        .as_ref()
        .map(|f| {
            (
                f.start_clock,
                f.duration_secs,
                host.dashboard_untracked().workspace.laser_enabled,
            )
        })
    else {
        return false;
    };
    let now = tx.clock();
    let end_clock = start_clock + duration_secs;
    if !enabled || host.reduced_motion() || !now.is_finite() || now >= end_clock {
        host.dashboard_mut().workspace.laser_flight = None;
        rune::shape::clear_stroke_scratch();
        tx.instant();
        return true;
    }
    tx.wake_at((now + FRAME_STEP_SECS).min(end_clock));
    false
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
}

fn push_waypoint(pts: &mut Vec<[f32; 2]>, p: [f32; 2]) {
    if !p[0].is_finite() || !p[1].is_finite() {
        return;
    }
    if let Some(&last) = pts.last()
        && dist(last, p) < 0.5
    {
        return;
    }
    if pts.len() >= 2 {
        let prev = pts[pts.len() - 2];
        let curr = pts[pts.len() - 1];
        let same_x = (prev[0] - curr[0]).abs() < 0.5 && (curr[0] - p[0]).abs() < 0.5;
        let same_y = (prev[1] - curr[1]).abs() < 0.5 && (curr[1] - p[1]).abs() < 0.5;
        if same_x || same_y {
            let dot =
                (curr[0] - prev[0]) * (p[0] - curr[0]) + (curr[1] - prev[1]) * (p[1] - curr[1]);
            if dot >= 0.0 {
                if let Some(last) = pts.last_mut() {
                    *last = p;
                }
                return;
            }
        }
    }
    pts.push(p);
}

fn rounded_orthogonal_path(pts: &[[f32; 2]]) -> Path {
    if pts.len() < 2 {
        return Path::new();
    }
    let mut path = Path::new().move_to(pts[0]);
    for i in 1..(pts.len() - 1) {
        let prev = pts[i - 1];
        let corner = pts[i];
        let next = pts[i + 1];
        let d1 = dist(prev, corner);
        let d2 = dist(corner, next);
        let r = TURN_RADIUS.min(d1 * 0.45).min(d2 * 0.45);
        if r < 1.0 || d1 < 1.0 || d2 < 1.0 {
            path = path.line_to(corner);
            continue;
        }
        let u1 = [(corner[0] - prev[0]) / d1, (corner[1] - prev[1]) / d1];
        let u2 = [(next[0] - corner[0]) / d2, (next[1] - corner[1]) / d2];
        let before = [corner[0] - u1[0] * r, corner[1] - u1[1] * r];
        let after = [corner[0] + u2[0] * r, corner[1] + u2[1] * r];
        path = path.line_to(before).quad_to(corner, after);
    }
    if let Some(&end) = pts.last() {
        path = path.line_to(end);
    }
    path
}

/// Builds an orthogonal Manhattan gutter route ending in one clockwise perimeter loop around `dst`.
pub fn build_manhattan_path(
    ws_size: [f32; 2],
    src: [f32; 4],
    dst: [f32; 4],
    divider_x: Option<f32>,
) -> Path {
    let ww = ws_size[0].max(32.0);
    let wh = ws_size[1].max(32.0);
    let clamp_x = |x: f32| x.clamp(3.0, (ww - 3.0).max(3.0));
    let clamp_y = |y: f32| y.clamp(3.0, (wh - 3.0).max(3.0));

    let src_cx = clamp_x(src[0] + src[2] * 0.5);
    let src_y = clamp_y(src[1] + src[3]);
    let header_gutter_y = clamp_y(src[1] + src[3] + 3.0);

    let dx0 = clamp_x(dst[0]);
    let dy0 = clamp_y(dst[1]);
    let dx1 = clamp_x(dst[0] + dst[2].max(16.0));
    let dy1 = clamp_y(dst[1] + dst[3].max(16.0));
    let dst_cy = (dy0 + dy1) * 0.5;

    let col_gutter_x = clamp_x(divider_x.unwrap_or(dx0 - 5.0).min(dx0 - 3.0));

    let mut pts = Vec::with_capacity(12);
    push_waypoint(&mut pts, [src_cx, src_y]);
    push_waypoint(&mut pts, [src_cx, header_gutter_y]);
    push_waypoint(&mut pts, [col_gutter_x, header_gutter_y]);
    push_waypoint(&mut pts, [col_gutter_x, dst_cy]);
    push_waypoint(&mut pts, [dx0, dst_cy]);
    // Single clockwise perimeter loop around the target card.
    push_waypoint(&mut pts, [dx0, dy0]);
    push_waypoint(&mut pts, [dx1, dy0]);
    push_waypoint(&mut pts, [dx1, dy1]);
    push_waypoint(&mut pts, [dx0, dy1]);
    push_waypoint(&mut pts, [dx0, dst_cy]);

    rounded_orthogonal_path(&pts)
}

/// Renders the non-interactive GPU Manhattan laser overlay pinned over `"dashboard-workspace"`.
pub fn overlay<H: AgentDashboardHost + 'static>(s: &H, p: &Pal) -> Option<El> {
    let state = s.dashboard();
    if !state.workspace.laser_enabled || s.reduced_motion() {
        return None;
    }
    let flight = state.workspace.laser_flight.as_ref()?;
    let now = s.clock();
    let progress = if flight.duration_secs > 0.0 && now.is_finite() {
        ((now - flight.start_clock) / flight.duration_secs).clamp(0.0, 1.0) as f32
    } else {
        1.0
    };

    let ws_raw = rune::memo::window_layout_with("dashboard-workspace", quantize_rect)
        .map(to_f32_rect)
        .unwrap_or([0.0, 0.0, 960.0, 560.0]);
    let [wx, wy, ww, wh] = ws_raw;
    if ww <= 4.0 || wh <= 4.0 {
        return None;
    }
    let to_local = |r: [i32; 4]| -> [f32; 4] {
        let rf = to_f32_rect(r);
        [rf[0] - wx, rf[1] - wy, rf[2], rf[3]]
    };

    let src_local = rune::memo::window_layout_with(&flight.source_key, quantize_rect)
        .map(to_local)
        .unwrap_or([180.0, 4.0, 56.0, 26.0]);
    let dst_local = rune::memo::window_layout_with(&flight.target_key, quantize_rect)
        .or_else(|| rune::memo::window_layout_with("dashboard-column-2", quantize_rect))
        .or_else(|| rune::memo::window_layout_with("dashboard-stage-bar", quantize_rect))
        .map(to_local)
        .unwrap_or([500.0, 92.0, 280.0, 44.0]);
    let divider_x = rune::memo::window_layout_with("dashboard-column-2", quantize_rect)
        .map(|r| (r[0] as f32) - wx);

    let path = build_manhattan_path([ww, wh], src_local, dst_local, divider_x);
    let total_len = path.length();
    if total_len <= 1.0 {
        return None;
    }

    let beam_len = (total_len * 0.34).clamp(48.0, 240.0);
    let head = progress * (total_len + beam_len);
    let tail = (head - beam_len).clamp(0.0, total_len);
    let head_clamped = head.clamp(0.0, total_len);
    let vis_len = (head_clamped - tail).max(0.5);

    let style = StrokeStyle::new()
        .with_cap(LineCap::Round)
        .with_join(LineJoin::Round)
        .with_dash_array([vis_len, total_len + beam_len + 64.0])
        .with_dash_offset(-tail);

    let mut shape = Shape::with_capacity(3)
        .stroke_path(&path, 1.25, LineCap::Round, p.accent.alpha(0.18))
        .stroke_path_styled(&path, 2.25, &style, p.accent);

    if head <= total_len + 6.0
        && let Some(sample) = path.sample_at(head_clamped)
    {
        let disc = Path::arc(sample.point, HEAD_GLOW_RADIUS, 0.0, TAU).close();
        let grad = Gradient::radial(
            sample.point,
            HEAD_GLOW_RADIUS,
            [
                (0.0, p.accent.alpha(0.85)),
                (0.45, p.accent.alpha(0.28)),
                (1.0, Color::TRANSPARENT),
            ],
        );
        shape = shape.fill_path_gradient(&disc, grad);
    }

    Some(
        el().key("dashboard-laser-overlay")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .inert()
            .a11y_hidden()
            .shape(shape),
    )
}
