use eframe::egui::{
    self, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};
use std::ops::RangeInclusive;

// ============================================================================
// 1. COLOR TOKENS — Primary Theme: EVA Visor High-Contrast Telemetry
// ============================================================================

/// True pitch black background (`#060709`)
pub const BG_CANVAS: Color32 = Color32::from_rgb(6, 7, 9);
/// Primary panel surface (`#0D1015`)
pub const BG_PANEL: Color32 = Color32::from_rgb(13, 16, 21);
/// Active row / button fill (`#161B23`)
pub const BG_ELEVATED: Color32 = Color32::from_rgb(22, 27, 35);
/// `1.0px` outer panel border only (`#242C38`)
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(36, 44, 56);
/// `1.0px` interactive hover/focus stroke (`#3E4C60`)
pub const BORDER_FOCUS: Color32 = Color32::from_rgb(62, 76, 96);
/// Pure white hero numbers & primary data (`#FFFFFF`)
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(255, 255, 255);
/// High-clarity ice silver sub-metric values (`#D4DEEB`)
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(212, 222, 235);
/// Visor-legible cool steel labels & units (`#8E9EB2`)
pub const TEXT_MUTED: Color32 = Color32::from_rgb(142, 158, 178);
/// High-visibility telemetry green (`#00E676`)
pub const STATUS_NOMINAL: Color32 = Color32::from_rgb(0, 230, 118);
/// High-visibility solar amber (`#FFB000`)
pub const STATUS_WARNING: Color32 = Color32::from_rgb(255, 176, 0);
/// High-visibility visor red (`#FF2E4C`)
pub const STATUS_CRITICAL: Color32 = Color32::from_rgb(255, 46, 76);
/// Primary view/nav mode cyan (`#00E5FF`)
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(0, 229, 255);
/// Alias for backwards compatibility with info telemetry accents (`#00E5FF`)
pub const ACCENT_INFO: Color32 = ACCENT_CYAN;

/// Macro Cycle Mode Tokens (Gloved / Dust-Storm Operation)
pub const CYCLE_VIEW_CYAN: Color32 = ACCENT_CYAN;
pub const CYCLE_INPUT_AMBER: Color32 = STATUS_WARNING;
pub const CYCLE_VITALS_GREEN: Color32 = STATUS_NOMINAL;
pub const CYCLE_ALERT_RED: Color32 = STATUS_CRITICAL;

/// Secondary Theme: EVA Daylight (Optional High-Contrast Light Mode)
pub mod daylight {
    use eframe::egui::Color32;

    pub const BG_CANVAS: Color32 = Color32::from_rgb(236, 235, 230); // #ECEBE6
    pub const BG_PANEL: Color32 = Color32::from_rgb(246, 245, 241); // #F6F5F1
    pub const BG_ELEVATED: Color32 = Color32::from_rgb(228, 226, 220); // #E4E2DC
    pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(208, 206, 198); // #D0CEC6
    pub const BORDER_FOCUS: Color32 = Color32::from_rgb(160, 158, 150);
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(24, 26, 28); // #181A1C
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(72, 76, 82); // #484C52
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(122, 126, 133); // #7A7E85
    pub const STATUS_NOMINAL: Color32 = Color32::from_rgb(26, 127, 55); // #1A7F37
    pub const STATUS_WARNING: Color32 = Color32::from_rgb(154, 103, 0); // #9A6700
    pub const STATUS_CRITICAL: Color32 = Color32::from_rgb(207, 34, 46); // #CF222E
    pub const ACCENT_CYAN: Color32 = Color32::from_rgb(0, 114, 178);
    pub const ACCENT_INFO: Color32 = ACCENT_CYAN;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    ZedObsidian,
    EvaDaylight,
}

/// Macro color-coded View / Input cycle states for low-visibility EVA surface & mission control operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CycleMode {
    /// Mode 0 / OVERVIEW (`VIEW`): Visor Cyan (`#00E5FF`)
    Overview,
    /// Mode 1 / TACTICAL INPUT (`INPUT` / `CONTROL`): Solar Amber (`#FFB000`)
    Input,
    /// Mode 2 / BIOMED & VITALS FOCUS (`VITALS`): Signal Emerald (`#00E676`)
    Vitals,
    /// Mode 3 / HAZARD & COMMS (`HAZARD` / `ALERT`): Alert Crimson (`#FF2E4C`)
    HazardAlert,
}

/// Maps each view/input cycle state to its unmistakable high-visibility beacon color.
pub const fn cycle_mode_color(mode: CycleMode) -> Color32 {
    match mode {
        CycleMode::Overview => CYCLE_VIEW_CYAN,
        CycleMode::Input => CYCLE_INPUT_AMBER,
        CycleMode::Vitals => CYCLE_VITALS_GREEN,
        CycleMode::HazardAlert => CYCLE_ALERT_RED,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelemetryStatus {
    Nominal,
    Warning,
    Critical,
    Info,
}

impl TelemetryStatus {
    pub const fn color(self) -> Color32 {
        match self {
            Self::Nominal => STATUS_NOMINAL,
            Self::Warning => STATUS_WARNING,
            Self::Critical => STATUS_CRITICAL,
            Self::Info => ACCENT_CYAN,
        }
    }

    /// Subtle 10% alpha background tint for compact status badges.
    pub fn badge_tint(self) -> Color32 {
        let c = self.color();
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 26)
    }
}

// ============================================================================
// 2. GLOBAL VISUALS & STYLE CONFIGURATION
// ============================================================================

/// Applies the EVA Visor high-contrast dark telemetry palette and spacing rules globally.
pub fn apply_theme(ctx: &egui::Context) {
    apply_theme_mode(ctx, ThemeMode::ZedObsidian);
}

/// Applies either EVA Visor Dark (`ThemeMode::ZedObsidian`) or EVA Daylight (`ThemeMode::EvaDaylight`).
pub fn apply_theme_mode(ctx: &egui::Context, mode: ThemeMode) {
    let (
        mut visuals,
        bg_canvas,
        bg_panel,
        bg_elevated,
        border_subtle,
        border_focus,
        text_primary,
        text_secondary,
        accent_cyan,
    ) = match mode {
        ThemeMode::ZedObsidian => (
            egui::Visuals::dark(),
            BG_CANVAS,
            BG_PANEL,
            BG_ELEVATED,
            BORDER_SUBTLE,
            BORDER_FOCUS,
            TEXT_PRIMARY,
            TEXT_SECONDARY,
            ACCENT_CYAN,
        ),
        ThemeMode::EvaDaylight => (
            egui::Visuals::light(),
            daylight::BG_CANVAS,
            daylight::BG_PANEL,
            daylight::BG_ELEVATED,
            daylight::BORDER_SUBTLE,
            daylight::BORDER_FOCUS,
            daylight::TEXT_PRIMARY,
            daylight::TEXT_SECONDARY,
            daylight::ACCENT_CYAN,
        ),
    };

    visuals.panel_fill = bg_canvas;
    visuals.window_fill = bg_panel;
    visuals.extreme_bg_color = bg_canvas;
    visuals.faint_bg_color = bg_elevated;
    visuals.override_text_color = Some(text_primary);
    visuals.window_corner_radius = CornerRadius::same(4);
    visuals.window_stroke = Stroke::new(1.0, border_subtle);

    visuals.widgets.noninteractive.bg_fill = bg_panel;
    visuals.widgets.noninteractive.weak_bg_fill = bg_panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, text_secondary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(4);

    visuals.widgets.inactive.bg_fill = bg_elevated;
    visuals.widgets.inactive.weak_bg_fill = bg_elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, border_subtle);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(4);

    visuals.widgets.hovered.bg_fill = bg_elevated;
    visuals.widgets.hovered.weak_bg_fill = bg_elevated;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, border_focus);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(4);

    visuals.widgets.active.bg_fill = bg_elevated;
    visuals.widgets.active.weak_bg_fill = bg_elevated;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, accent_cyan);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, text_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(4);

    visuals.widgets.open.bg_fill = bg_elevated;
    visuals.widgets.open.weak_bg_fill = bg_elevated;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, border_focus);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, text_primary);
    visuals.widgets.open.corner_radius = CornerRadius::same(4);

    visuals.selection.bg_fill =
        Color32::from_rgba_unmultiplied(accent_cyan.r(), accent_cyan.g(), accent_cyan.b(), 44);
    visuals.selection.stroke = Stroke::new(1.0, accent_cyan);

    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = Vec2::splat(8.0);
        style.spacing.window_margin = Margin::same(16);
        style.spacing.button_padding = Vec2::new(10.0, 6.0);
    });
}

// ============================================================================
// 3. REUSABLE TELEMETRY UI PRIMITIVES (Desktop Scale)
// ============================================================================

/// Standard structural quadrant/panel frame (`BG_PANEL` fill, `1.0px` `BORDER_SUBTLE` stroke,
/// `4px` corner rounding, `18px` desktop inner margin).
pub fn telemetry_panel_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(18))
}

/// Elevated surface group (`BG_ELEVATED` fill, no nested border clutter, `4px` rounding, `10px` inner margin).
pub fn elevated_card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(BG_ELEVATED)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(10))
}

/// Tier 1 — Panel / Section Header: left-aligned `11.0px` `TEXT_MUTED` proportional uppercase header
/// + right-aligned `6.0px` diameter semantic status dot.
pub fn section_header(ui: &mut egui::Ui, title: &str, status: TelemetryStatus) {
    let desired = Vec2::new(ui.available_width().max(40.0), 16.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.text(
            Pos2::new(rect.left(), rect.center().y),
            egui::Align2::LEFT_CENTER,
            title.to_uppercase(),
            FontId::proportional(11.0),
            TEXT_MUTED,
        );
        let dot_center = Pos2::new(rect.right() - 3.0, rect.center().y);
        painter.circle_filled(dot_center, 3.0, status.color());
    }
}

/// Tier 2 — Desktop Hero Telemetry Readout: renders large `44.0px` desktop monospace value in `TEXT_PRIMARY`
/// (or `STATUS_CRITICAL` / `STATUS_WARNING`) alongside a baseline-aligned `14.0px` `TEXT_MUTED` unit.
pub fn hero_metric(ui: &mut egui::Ui, value: &str, unit: &str, status: TelemetryStatus) {
    let value_color = if status == TelemetryStatus::Critical {
        STATUS_CRITICAL
    } else if status == TelemetryStatus::Warning {
        STATUS_WARNING
    } else {
        TEXT_PRIMARY
    };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let val_galley =
            ui.painter()
                .layout_no_wrap(value.to_string(), FontId::monospace(44.0), value_color);
        let unit_galley = ui.painter().layout_no_wrap(
            unit.to_uppercase(),
            FontId::proportional(14.0),
            TEXT_MUTED,
        );

        let total_w = if unit.is_empty() {
            val_galley.size().x
        } else {
            val_galley.size().x + 8.0 + unit_galley.size().x
        };
        let total_h = val_galley.size().y.max(44.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::hover());

        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let val_pos = Pos2::new(rect.left(), rect.top());
            painter.galley(val_pos, val_galley.clone(), value_color);

            if !unit.is_empty() {
                // Baseline-align the 14px unit next to the 44px monospace value
                let unit_pos = Pos2::new(
                    rect.left() + val_galley.size().x + 8.0,
                    (rect.bottom() - unit_galley.size().y - 6.0).max(rect.top()),
                );
                painter.galley(unit_pos, unit_galley, TEXT_MUTED);
            }
        }
    });
}

/// Tier 3 — Desktop Full-Width Sub-Metric Key/Value Cells:
/// Distributes columns evenly across the **full available width** using `ui.columns(items.len(), ...)`
/// with `11.0px` uppercase `TEXT_MUTED` labels above `16.0px` monospace `TEXT_PRIMARY` values.
pub fn sub_metric_grid(ui: &mut egui::Ui, items: &[(&str, &str)]) {
    if items.is_empty() {
        return;
    }

    ui.columns(items.len(), |cols| {
        for (idx, (label, value)) in items.iter().enumerate() {
            let col = &mut cols[idx];
            col.spacing_mut().item_spacing.y = 3.0;
            col.add(
                egui::Label::new(
                    egui::RichText::new(label.to_uppercase())
                        .font(FontId::proportional(11.0))
                        .color(TEXT_MUTED),
                )
                .truncate(),
            );
            col.add(
                egui::Label::new(
                    egui::RichText::new(*value)
                        .font(FontId::monospace(16.0))
                        .color(TEXT_PRIMARY),
                )
                .truncate(),
            );
        }
    });
}

/// Custom `6.0px`-tall desktop linear gauge replacing `egui::Slider` for telemetry readouts.
/// Draws a recessed `BG_ELEVATED` track, a subtle `STATUS_NOMINAL` (25% alpha) nominal zone band,
/// and a crisp `2.0px` vertical marker tick in `TEXT_PRIMARY` (or `STATUS_CRITICAL` on alarm).
pub fn telemetry_range_bar(
    ui: &mut egui::Ui,
    value_norm: f32,
    nominal_range: RangeInclusive<f32>,
    status: TelemetryStatus,
) {
    let desired = Vec2::new(ui.available_width().max(48.0), 14.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }

    let painter = ui.painter();
    let track_rect = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 6.0));

    // 1. Recessed 6.0px track
    painter.rect_filled(track_rect, CornerRadius::same(3), BG_ELEVATED);
    painter.rect_stroke(
        track_rect,
        CornerRadius::same(3),
        Stroke::new(1.0, BORDER_SUBTLE),
        StrokeKind::Inside,
    );

    // 2. Subtle nominal zone band (STATUS_NOMINAL at 25% alpha = 64)
    let nom_start = nominal_range.start().clamp(0.0, 1.0);
    let nom_end = nominal_range.end().clamp(nom_start, 1.0);
    if nom_end > nom_start {
        let band_rect = Rect::from_min_max(
            Pos2::new(
                track_rect.left() + track_rect.width() * nom_start,
                track_rect.top(),
            ),
            Pos2::new(
                track_rect.left() + track_rect.width() * nom_end,
                track_rect.bottom(),
            ),
        );
        let band_color = Color32::from_rgba_unmultiplied(
            STATUS_NOMINAL.r(),
            STATUS_NOMINAL.g(),
            STATUS_NOMINAL.b(),
            64,
        );
        painter.rect_filled(band_rect, CornerRadius::same(1), band_color);
    }

    // 3. Crisp 2.0px vertical marker tick
    let clamped_val = value_norm.clamp(0.0, 1.0);
    let marker_x = track_rect.left() + track_rect.width() * clamped_val;
    let marker_color = match status {
        TelemetryStatus::Critical => STATUS_CRITICAL,
        TelemetryStatus::Warning => STATUS_WARNING,
        TelemetryStatus::Nominal | TelemetryStatus::Info => TEXT_PRIMARY,
    };
    painter.line_segment(
        [
            Pos2::new(marker_x, track_rect.top() - 3.0),
            Pos2::new(marker_x, track_rect.bottom() + 3.0),
        ],
        Stroke::new(2.0, marker_color),
    );
}

/// Anchored corridor gauge with crisp min / nominal / max labels above the `6.0px` linear track.
pub fn labeled_telemetry_range_bar(
    ui: &mut egui::Ui,
    value_norm: f32,
    nominal_range: RangeInclusive<f32>,
    status: TelemetryStatus,
    min_label: &str,
    mid_label: &str,
    max_label: &str,
) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let label_w = ui.available_width().max(60.0);
        let (lbl_rect, _) = ui.allocate_exact_size(Vec2::new(label_w, 14.0), Sense::hover());
        if ui.is_rect_visible(lbl_rect) {
            let p = ui.painter();
            let font = FontId::monospace(10.0);
            p.text(
                lbl_rect.left_center(),
                egui::Align2::LEFT_CENTER,
                min_label,
                font.clone(),
                TEXT_MUTED,
            );
            p.text(
                lbl_rect.center(),
                egui::Align2::CENTER_CENTER,
                mid_label,
                font.clone(),
                TEXT_SECONDARY,
            );
            p.text(
                lbl_rect.right_center(),
                egui::Align2::RIGHT_CENTER,
                max_label,
                font,
                TEXT_MUTED,
            );
        }
        telemetry_range_bar(ui, value_norm, nominal_range, status);
    });
}

/// Compact status badge (`1.0px` border + subtle alpha tint) — never wraps a parent quadrant.
pub fn status_badge(ui: &mut egui::Ui, text: &str, status: TelemetryStatus) {
    let color = status.color();
    egui::Frame::NONE
        .fill(status.badge_tint())
        .stroke(Stroke::new(1.0, color))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(text.to_uppercase())
                    .font(FontId::monospace(11.0))
                    .color(color),
            );
        });
}
