//! AEGIS-BIO UI Component Kit (`biomon-mobile` — Astronaut Suit Arm Tablet).
//!
//! Enforces `DESIGN RULES TO FOLLOW.md` (EVA Visor High-Contrast Telemetry Edition):
//! - Centralized tokens from `crate::theme`
//! - Zero nested box clutter (sub-cards use `BG_ELEVATED` surface shift without `1px` box strokes)
//! - `1.25px` vector strokes (`TEXT_SECONDARY` + semantic signal accents)
//! - Custom `4.0px` linear range gauges (`telemetry_range_bar`)

use crate::theme::{
    ACCENT_CYAN, BG_ELEVATED, BG_PANEL, BORDER_FOCUS, BORDER_SUBTLE, STATUS_CRITICAL,
    STATUS_NOMINAL, STATUS_WARNING, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, TelemetryStatus,
    telemetry_range_bar,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId,
    Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};

pub mod palette {
    use crate::theme;
    use eframe::egui::Color32;

    pub const BG_PRIMARY: Color32 = theme::BG_CANVAS;
    pub const BG_HOVER: Color32 = theme::BG_ELEVATED;
    pub const BG_ACTIVE: Color32 = theme::BG_ELEVATED;
    pub const TRACK_BG: Color32 = theme::BG_ELEVATED;

    pub const INK_PRIMARY: Color32 = theme::TEXT_PRIMARY;
    pub const OUTLINE_VIEW: Color32 = theme::ACCENT_CYAN;
    pub const OUTLINE_INPUT: Color32 = theme::STATUS_WARNING;
    pub const OUTLINE_ALERT: Color32 = theme::STATUS_CRITICAL;

    pub const NOMINAL: Color32 = theme::STATUS_NOMINAL;
    pub const CAUTION: Color32 = theme::STATUS_WARNING;
    pub const CRITICAL: Color32 = theme::STATUS_CRITICAL;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StatusLevel {
    Nominal,
    Caution,
    Critical,
}

impl From<StatusLevel> for TelemetryStatus {
    fn from(level: StatusLevel) -> Self {
        match level {
            StatusLevel::Nominal => TelemetryStatus::Nominal,
            StatusLevel::Caution => TelemetryStatus::Warning,
            StatusLevel::Critical => TelemetryStatus::Critical,
        }
    }
}

#[derive(Clone, Copy)]
pub struct CardTheme {
    pub bg: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub stroke_width: f32,
}

impl CardTheme {
    pub const VIEW: Self = Self {
        bg: BG_ELEVATED,
        hover: BG_ELEVATED,
        border: BORDER_SUBTLE,
        accent: ACCENT_CYAN,
        stroke_width: 1.0,
    };

    pub const INPUT: Self = Self {
        bg: BG_ELEVATED,
        hover: BG_ELEVATED,
        border: BORDER_SUBTLE,
        accent: STATUS_WARNING,
        stroke_width: 1.0,
    };

    pub const ALERT: Self = Self {
        bg: BG_ELEVATED,
        hover: BG_ELEVATED,
        border: BORDER_SUBTLE,
        accent: STATUS_CRITICAL,
        stroke_width: 1.0,
    };

    pub fn for_mobile(is_input: bool, is_alert: bool) -> Self {
        if is_alert {
            Self::ALERT
        } else if is_input {
            Self::INPUT
        } else {
            Self::VIEW
        }
    }
}

pub fn install_aerospace_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let try_load = |path: &str| std::fs::read(path).ok().map(FontData::from_owned);

    if let Some(data) = try_load("C:\\Windows\\Fonts\\seguisb.ttf")
        .or_else(|| try_load("C:\\Windows\\Fonts\\segoeui.ttf"))
    {
        fonts.font_data.insert("segoe_sb".into(), data.into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe_sb".into());
        fonts
            .families
            .entry(FontFamily::Name("heading".into()))
            .or_default()
            .insert(0, "segoe_sb".into());
    }
    if let Some(data) = try_load("C:\\Windows\\Fonts\\CascadiaMono.ttf")
        .or_else(|| try_load("C:\\Windows\\Fonts\\consola.ttf"))
    {
        fonts.font_data.insert("aero_mono".into(), data.into());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "aero_mono".into());
    }
    ctx.set_fonts(fonts);
}

pub fn heading_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// Telemetry sub-cell for mobile detail views (`BG_ELEVATED` surface without nested box borders,
/// `10px` `TEXT_MUTED` proportional label above `13px`–`17px` monospace value).
pub fn stat_card(
    ui: &mut Ui,
    height: f32,
    label: &str,
    value: &str,
    val_color: Color32,
    _theme: CardTheme,
) {
    let h = height.max(34.0);
    let w = ui.available_width().max(48.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), BG_ELEVATED);

    let inner = rect.shrink2(Vec2::new(8.0, 5.0));
    let val_sz = (inner.height() * 0.42).clamp(13.0, 17.0);

    p.text(
        inner.left_top(),
        Align2::LEFT_TOP,
        label.to_uppercase(),
        FontId::proportional(10.0),
        TEXT_MUTED,
    );
    p.text(
        Pos2::new(inner.left(), inner.bottom()),
        Align2::LEFT_BOTTOM,
        value,
        FontId::monospace(val_sz),
        val_color,
    );
}

/// Interactive telemetry control button: flat surface when inactive, `3.0px` left accent bar
/// + `BG_ELEVATED` fill when selected (zero nested box clutter).
#[allow(clippy::too_many_arguments)]
pub fn touch_button(
    ui: &mut Ui,
    ctx: &egui::Context,
    anim_key: impl std::hash::Hash + std::fmt::Debug,
    min_size: Vec2,
    left: &str,
    right: &str,
    selected: bool,
    theme: CardTheme,
) -> egui::Response {
    let desired = Vec2::new(min_size.x.max(48.0), min_size.y.max(30.0));
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let anim_id = ui.make_persistent_id(anim_key);
    let h_t = ctx.animate_bool_with_time(anim_id, resp.hovered(), 0.08);
    let accent = theme.accent;
    let bg = if selected {
        BG_ELEVATED
    } else {
        lerp_color(BG_PANEL, BG_ELEVATED, 0.55 + 0.45 * h_t)
    };

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), bg);
    if selected {
        let bar = Rect::from_min_max(rect.min, Pos2::new(rect.left() + 3.0, rect.bottom()));
        p.rect_filled(bar, CornerRadius::same(2), accent);
    } else if resp.hovered() {
        p.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, BORDER_FOCUS),
            StrokeKind::Inside,
        );
    }

    let inset = 10.0;
    let left_color = if selected {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    let right_color = if selected { accent } else { TEXT_PRIMARY };

    if right.is_empty() {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            left,
            FontId::proportional(12.0),
            left_color,
        );
    } else {
        p.text(
            Pos2::new(rect.left() + inset, rect.center().y),
            Align2::LEFT_CENTER,
            left,
            FontId::proportional(11.0),
            left_color,
        );
        p.text(
            Pos2::new(rect.right() - inset, rect.center().y),
            Align2::RIGHT_CENTER,
            right,
            FontId::monospace(12.0),
            right_color,
        );
    }
    resp
}

/// Compact semantic status indicator (`6.0px` filled status dot + `11.0px` monospace status label).
pub fn status_badge(ui: &mut Ui, level: StatusLevel, label: &str) {
    let status = TelemetryStatus::from(level);
    let col = status.color();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 3.0, col);
        ui.label(
            RichText::new(label.to_uppercase())
                .font(FontId::monospace(11.0))
                .color(col),
        );
    });
}

/// Safe corridor bar drawn directly via `Painter` (`4.0px` recessed track, `STATUS_NOMINAL` 25% alpha band,
/// `2.0px` crisp vertical position marker).
pub fn paint_corridor_bar(
    p: &Painter,
    rect: Rect,
    val: f32,
    lo: f32,
    hi: f32,
    _marker_col: Color32,
) {
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 4.0));
    p.rect_filled(track, CornerRadius::same(2), BG_ELEVATED);
    p.rect_stroke(
        track,
        CornerRadius::same(2),
        Stroke::new(1.0, BORDER_SUBTLE),
        StrokeKind::Inside,
    );

    let safe_rect = Rect::from_min_size(
        Pos2::new(track.left() + track.width() * 0.18, track.top()),
        Vec2::new(track.width() * 0.64, 4.0),
    );
    let band_col = Color32::from_rgba_unmultiplied(
        STATUS_NOMINAL.r(),
        STATUS_NOMINAL.g(),
        STATUS_NOMINAL.b(),
        64,
    );
    p.rect_filled(safe_rect, CornerRadius::same(1), band_col);

    let span = (hi - lo).max(1.0);
    let wing = span * (0.18 / 0.64);
    let full_lo = lo - wing;
    let full_hi = hi + wing;
    let norm = ((val - full_lo) / (full_hi - full_lo).max(1.0)).clamp(0.02, 0.98);
    let marker_x = track.left() + track.width() * norm;
    let out_of_corridor = val < lo || val > hi;
    let effective_col = if out_of_corridor {
        STATUS_CRITICAL
    } else {
        TEXT_PRIMARY
    };
    p.line_segment(
        [
            Pos2::new(marker_x, track.top() - 2.0),
            Pos2::new(marker_x, track.bottom() + 2.0),
        ],
        Stroke::new(2.0, effective_col),
    );
}

pub fn corridor_bar(ui: &mut Ui, _width: f32, val: f32, lo: f32, hi: f32, _marker_col: Color32) {
    let span = (hi - lo).max(1.0);
    let wing = span * (0.18 / 0.64);
    let full_lo = lo - wing;
    let full_hi = hi + wing;
    let norm = ((val - full_lo) / (full_hi - full_lo).max(1.0)).clamp(0.0, 1.0);
    let status = if val < lo || val > hi {
        TelemetryStatus::Critical
    } else {
        TelemetryStatus::Nominal
    };
    telemetry_range_bar(ui, norm, 0.18..=0.82, status);
}

/// 4-bar telemetry signal strength icon (`1.25px` stroke, compact `32x32px` mobile gauge).
pub fn paint_signal_bars(p: &Painter, rect: Rect, online: bool, alert: bool) {
    let size = rect.width().min(rect.height());
    let s = size / 30.0;
    let active = if online { 4 } else { 1 };
    let col = if alert || !online {
        STATUS_CRITICAL
    } else {
        STATUS_NOMINAL
    };
    for i in 0..4 {
        let h = (6.0 + (i as f32) * 5.0) * s;
        let x = rect.left() + 2.0 * s + (i as f32) * 7.0 * s;
        let bar = Rect::from_min_size(
            Pos2::new(x, rect.bottom() - 3.0 * s - h),
            Vec2::new(4.2 * s, h),
        );
        if i < active {
            p.rect_filled(bar, CornerRadius::same(1), col);
        } else {
            p.rect_stroke(
                bar,
                CornerRadius::same(1),
                Stroke::new(1.25, TEXT_SECONDARY),
                StrokeKind::Inside,
            );
        }
    }
}

pub fn signal_bars(ui: &mut Ui, size: f32, online: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size.min(32.0)), Sense::hover());
    paint_signal_bars(ui.painter(), rect, online, !online);
}

/// Rotating vector compass dial (`1.25px` stroke weight, `TEXT_SECONDARY` ring).
pub fn paint_compass_dial(
    p: &Painter,
    rect: Rect,
    heading_deg: f32,
    target_deg: f32,
    color: Color32,
) {
    let size = rect.width().min(rect.height());
    let s = size / 68.0;
    let c = rect.center();
    let r = size * 0.44;

    p.circle(c, r, BG_PANEL, Stroke::new(1.25, TEXT_SECONDARY));
    for k in 0..12 {
        let ang = (k as f32) * (std::f32::consts::TAU / 12.0);
        let d = Vec2::new(ang.sin(), -ang.cos());
        let len = if k % 3 == 0 { 6.0 * s } else { 3.0 * s };
        let tick_col = if k == 0 { ACCENT_CYAN } else { TEXT_SECONDARY };
        p.line_segment([c + d * (r - len), c + d * r], Stroke::new(1.25, tick_col));
    }

    let rel = (target_deg - heading_deg).to_radians();
    let dir = Vec2::new(rel.sin(), -rel.cos());
    let tip = c + dir * (r * 0.72);
    let perp = Vec2::new(-dir.y, dir.x);
    p.line_segment([c - dir * (r * 0.25), tip], Stroke::new(1.25, color));
    p.add(egui::Shape::convex_polygon(
        vec![
            tip,
            tip - dir * (7.0 * s) + perp * (4.0 * s),
            tip - dir * (7.0 * s) - perp * (4.0 * s),
        ],
        color,
        Stroke::new(1.25, color),
    ));
    p.circle_filled(c, 2.0, TEXT_PRIMARY);
}

pub fn compass_dial(ui: &mut Ui, size: f32, heading_deg: f32, target_deg: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size.min(32.0)), Sense::hover());
    paint_compass_dial(ui.painter(), rect, heading_deg, target_deg, color);
}

/// 5-zone procedural vector spacesuit diagram (`[helmet, torso, scrubber, gloves, shield]`, `1.25px` strokes).
pub fn paint_suit_schematic(p: &Painter, rect: Rect, zone_colors: [Color32; 5]) {
    let height = rect.height();
    let s = height / 130.0;
    let cx = rect.center().x;
    let top = rect.top() + 8.0 * s;

    p.circle_stroke(rect.center(), 54.0 * s, Stroke::new(1.25, zone_colors[4]));
    let pack = Rect::from_min_size(
        Pos2::new(cx - 28.0 * s, top + 34.0 * s),
        Vec2::new(10.0 * s, 38.0 * s),
    );
    p.rect(
        pack,
        CornerRadius::same(2),
        BG_ELEVATED,
        Stroke::new(1.25, zone_colors[2]),
        StrokeKind::Inside,
    );

    let head_c = Pos2::new(cx, top + 17.0 * s);
    p.circle(
        head_c,
        15.0 * s,
        BG_PANEL,
        Stroke::new(1.25, zone_colors[0]),
    );
    p.rect_stroke(
        Rect::from_center_size(
            Pos2::new(cx + 2.0 * s, head_c.y),
            Vec2::new(16.0 * s, 9.5 * s),
        ),
        CornerRadius::same(2),
        Stroke::new(1.25, zone_colors[0]),
        StrokeKind::Inside,
    );

    let torso = Rect::from_min_size(
        Pos2::new(cx - 16.0 * s, top + 35.0 * s),
        Vec2::new(32.0 * s, 40.0 * s),
    );
    p.rect(
        torso,
        CornerRadius::same(3),
        BG_ELEVATED,
        Stroke::new(1.25, zone_colors[1]),
        StrokeKind::Inside,
    );
    p.circle_filled(torso.center(), (3.0 * s).max(2.0), zone_colors[1]);

    for sign in [-1.0_f32, 1.0_f32] {
        let shoulder = Pos2::new(
            if sign < 0.0 {
                torso.left()
            } else {
                torso.right()
            },
            torso.top() + 5.0 * s,
        );
        let hand = Pos2::new(shoulder.x + sign * 12.0 * s, torso.top() + 30.0 * s);
        p.line_segment([shoulder, hand], Stroke::new(1.25, zone_colors[1]));
        p.circle_stroke(hand, (3.5 * s).max(2.0), Stroke::new(1.25, zone_colors[3]));
        p.line_segment(
            [
                Pos2::new(cx + sign * 8.0 * s, torso.bottom()),
                Pos2::new(cx + sign * 10.0 * s, torso.bottom() + 34.0 * s),
            ],
            Stroke::new(1.25, zone_colors[1]),
        );
    }
}

pub fn suit_schematic(ui: &mut Ui, height: f32, zone_colors: [Color32; 5]) {
    let clamped_h = height.min(32.0);
    let s = clamped_h / 130.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(115.0 * s, clamped_h), Sense::hover());
    paint_suit_schematic(ui.painter(), rect, zone_colors);
}
