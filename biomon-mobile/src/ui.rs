use crate::app::{AppMode, BiomonApp, QuadrantId, Screen};
use crate::calc;
use crate::icons;
use crate::net::ConnectionState;
use crate::theme::{
    self, ACCENT_CYAN, BG_CANVAS, BG_ELEVATED, BG_PANEL, BORDER_FOCUS, BORDER_SUBTLE, CycleMode,
    STATUS_CRITICAL, STATUS_NOMINAL, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, TelemetryStatus,
    cycle_mode_color, elevated_card_frame, hero_metric, section_header, status_badge,
    sub_metric_grid, telemetry_panel_frame, telemetry_range_bar,
};
use crate::ui_components::{self, CardTheme, palette};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Id, Layout, Margin,
    Order, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

// Re-export legacy palette aliases mapped to EVA Visor High-Contrast tokens
pub use palette::{
    BG_ACTIVE, BG_HOVER, BG_PRIMARY, INK_PRIMARY, OUTLINE_ALERT, OUTLINE_INPUT, OUTLINE_VIEW,
};

const CENTER_HUB_DIAMETER: f32 = 84.0;
const CENTER_HUB_RADIUS: f32 = CENTER_HUB_DIAMETER * 0.5;
const CENTER_HUB_CUTOUT_RING: f32 = 5.0;
const CENTER_CORNER_CLEARANCE: f32 = 40.0;

pub fn apply_mandated_visuals(ctx: &egui::Context) {
    theme::apply_theme(ctx);
}

pub fn render(ui: &mut egui::Ui, app: &mut BiomonApp) {
    ui.ctx().request_repaint();

    // Compact Mobile Safe Budget:
    // Outer viewport margin: Margin { left: 6, right: 6, top: 24, bottom: 6 }
    // Quadrant gap: 6.0px (item_spacing = Vec2::splat(6.0))
    let safe_margin = Margin {
        left: 6,
        right: 6,
        top: 24,
        bottom: 6,
    };

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(BG_CANVAS).inner_margin(safe_margin))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            render_top_telemetry_bar(ui, app);
            match app.screen {
                Screen::MainHud => render_main_hud(ui, app),
                Screen::Detail(quadrant) => render_detail_screen(ui, app, quadrant),
            }
        });
}

/// Maps the current `BiomonApp` mode, screen, and alert state to its macro `CycleMode`
/// and short high-contrast label for the center gloved-hand button.
fn active_cycle_mode(app: &BiomonApp) -> (CycleMode, &'static str) {
    let snap = &app.snapshot;
    let any_alert =
        snap.alerts.health_danger || snap.alerts.hazard_danger || snap.alerts.hub_danger;
    match (app.mode, app.screen) {
        (AppMode::InputMode, _) => (CycleMode::Input, "INPUT"),
        (AppMode::ViewMode, _) if any_alert => (CycleMode::HazardAlert, "ALERT"),
        (AppMode::ViewMode, Screen::Detail(QuadrantId::HealthAndSuit)) => {
            (CycleMode::Vitals, "VITALS")
        }
        (
            AppMode::ViewMode,
            Screen::Detail(QuadrantId::HazardAndEnv | QuadrantId::CommsAndDisplay),
        ) => (CycleMode::HazardAlert, "HAZARD"),
        (AppMode::ViewMode, _) => (CycleMode::Overview, "VIEW"),
    }
}

fn lerp_with_panel(mode_col: Color32, weight: f32) -> Color32 {
    let t = weight.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| -> u8 { (a as f32 * (1.0 - t) + b as f32 * t).round() as u8 };
    Color32::from_rgb(
        mix(BG_PANEL.r(), mode_col.r()),
        mix(BG_PANEL.g(), mode_col.g()),
        mix(BG_PANEL.b(), mode_col.b()),
    )
}

/// Slim `30.0px` top status bar (zero cycle button inside the top bar):
/// - Left: `ARES-1 • SOL 01 • 0.2G` in `TEXT_MUTED` / `TEXT_SECONDARY`
/// - Right: `AST-01 • 14:46:29` + `6.0px` semantic status dot
/// - Bottom Edge: Continuous `2.0px` full-width mode accent strip in `cycle_mode_color(mode)`
fn render_top_telemetry_bar(ui: &mut egui::Ui, app: &mut BiomonApp) {
    let bar_w = ui.available_width();
    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 30.0), Sense::hover());

    let (cycle_mode, _) = active_cycle_mode(app);
    let mode_color = cycle_mode_color(cycle_mode);

    let painter = ui.painter();
    painter.rect(
        bar_rect,
        CornerRadius::same(4),
        BG_PANEL,
        Stroke::new(1.0, BORDER_SUBTLE),
        StrokeKind::Inside,
    );

    // Continuous 2.0px full-width bottom mode accent line
    painter.line_segment(
        [
            Pos2::new(bar_rect.left() + 2.0, bar_rect.bottom() - 1.0),
            Pos2::new(bar_rect.right() - 2.0, bar_rect.bottom() - 1.0),
        ],
        Stroke::new(2.0, mode_color),
    );

    let snap = &app.snapshot;
    let cy = bar_rect.center().y - 1.0;
    let left_x = bar_rect.left() + 10.0;

    let left_label = format!(
        "{}  •  SOL {:02}  •  {:.1}G",
        snap.callsign.to_uppercase(),
        snap.mission_day,
        snap.g_load
    );
    painter.text(
        Pos2::new(left_x, cy),
        Align2::LEFT_CENTER,
        left_label,
        FontId::monospace(11.0),
        TEXT_SECONDARY,
    );

    // Right: Link heartbeat & UTC timestamp with 6.0px semantic status dot
    let online = snap.comms_state == ConnectionState::Online;
    let link_status = if online {
        TelemetryStatus::Nominal
    } else if app.lan_client.is_manual_blackout() {
        TelemetryStatus::Warning
    } else {
        TelemetryStatus::Critical
    };
    let utc_short = snap
        .recorded_at_utc
        .split('T')
        .nth(1)
        .unwrap_or(&snap.recorded_at_utc)
        .trim_end_matches('Z');
    let right_label = format!("{}  •  {}", snap.astronaut_id, utc_short);
    let dot_pos = Pos2::new(bar_rect.right() - 12.0, cy);
    painter.circle_filled(dot_pos, 3.0, link_status.color());
    painter.text(
        Pos2::new(dot_pos.x - 8.0, cy),
        Align2::RIGHT_CENTER,
        right_label,
        FontId::monospace(11.0),
        TEXT_MUTED,
    );
}

fn render_main_hud(ui: &mut egui::Ui, app: &mut BiomonApp) {
    let avail = ui.available_rect_before_wrap();
    let gap = 6.0;
    let col_w = ((avail.width() - gap) * 0.5).max(120.0);
    // Strict height budget: (available_height - 6.0) / 2.0
    let row_h = ((avail.height() - gap) * 0.5).max(96.0);

    let tl_rect = Rect::from_min_size(avail.min, Vec2::new(col_w, row_h));
    let tr_rect = Rect::from_min_size(
        Pos2::new(avail.min.x + col_w + gap, avail.min.y),
        Vec2::new(col_w, row_h),
    );
    let bl_rect = Rect::from_min_size(
        Pos2::new(avail.min.x, avail.min.y + row_h + gap),
        Vec2::new(col_w, row_h),
    );
    let br_rect = Rect::from_min_size(
        Pos2::new(avail.min.x + col_w + gap, avail.min.y + row_h + gap),
        Vec2::new(col_w, row_h),
    );

    // Exact geometric center intersection of the 4 quadrants
    let hub_center = Pos2::new(
        avail.min.x + col_w + gap * 0.5,
        avail.min.y + row_h + gap * 0.5,
    );
    let pointer_in_center_circle = ui.input(|i| {
        i.pointer
            .interact_pos()
            .is_some_and(|p| p.distance(hub_center) <= CENTER_HUB_RADIUS + CENTER_HUB_CUTOUT_RING)
    });

    // Advance cursor past the 2x2 grid
    ui.allocate_rect(avail, Sense::hover());

    // Render all 4 quadrants using telemetry_panel_frame() and inner corner clearance
    if render_quadrant_panel(
        ui,
        tl_rect,
        "quad_tl_health",
        pointer_in_center_circle,
        |ui| {
            render_health_quadrant(ui, app);
        },
    ) {
        app.screen = Screen::Detail(QuadrantId::HealthAndSuit);
    }

    if render_quadrant_panel(ui, tr_rect, "quad_tr_hub", pointer_in_center_circle, |ui| {
        render_hub_quadrant(ui, app);
    }) {
        app.screen = Screen::Detail(QuadrantId::HubAndNav);
    }

    if render_quadrant_panel(
        ui,
        bl_rect,
        "quad_bl_comms",
        pointer_in_center_circle,
        |ui| {
            render_comms_quadrant(ui, app);
        },
    ) {
        app.screen = Screen::Detail(QuadrantId::CommsAndDisplay);
    }

    if render_quadrant_panel(
        ui,
        br_rect,
        "quad_br_hazard",
        pointer_in_center_circle,
        |ui| {
            render_hazard_quadrant(ui, app);
        },
    ) {
        app.screen = Screen::Detail(QuadrantId::HazardAndEnv);
    }

    // Gloved-hand Circular Center Cycle Button (`diameter: 84.0px`) at the exact center intersection
    render_center_cycle_hub(ui.ctx(), app, hub_center);
}

fn render_center_cycle_hub(ctx: &egui::Context, app: &mut BiomonApp, center: Pos2) {
    let (cycle_mode, mode_name) = active_cycle_mode(app);
    let mode_color = cycle_mode_color(cycle_mode);
    let total_r = CENTER_HUB_RADIUS + CENTER_HUB_CUTOUT_RING;
    let overlay_origin = Pos2::new(center.x - total_r, center.y - total_r);

    egui::Area::new(Id::unique("center_cycle_hub"))
        .order(Order::Foreground)
        .fixed_pos(overlay_origin)
        .show(ctx, |ui| {
            let (area_rect, _) = ui.allocate_exact_size(Vec2::splat(total_r * 2.0), Sense::hover());
            let c = area_rect.center();
            let hit_rect = Rect::from_center_size(c, Vec2::splat(CENTER_HUB_DIAMETER));
            let resp = ui.interact(
                hit_rect,
                ui.make_persistent_id("center_cycle_hub_btn"),
                Sense::click(),
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }

            let painter = ui.painter();
            // Outer 5.0px ring in BG_CANVAS (#060709) for crisp optical cutout across the 4 quadrant borders
            painter.circle_filled(c, total_r, BG_CANVAS);

            // Dark high-contrast interior (BG_PANEL tinted with 20% of the active mode color; 26% on hover)
            let tint_weight = if resp.hovered() { 0.26 } else { 0.20 };
            let interior_col = lerp_with_panel(mode_color, tint_weight);
            painter.circle_filled(c, CENTER_HUB_RADIUS, interior_col);

            // Bold 3.0px stroke in active cycle mode color
            painter.circle_stroke(c, CENTER_HUB_RADIUS - 1.5, Stroke::new(3.0, mode_color));

            // Two stacked centered lines inside the circle: "CYCLE" (10px TEXT_MUTED) + active mode name (14px bold)
            painter.text(
                Pos2::new(c.x, c.y - 9.0),
                Align2::CENTER_CENTER,
                "CYCLE",
                FontId::proportional(10.0),
                TEXT_MUTED,
            );
            painter.text(
                Pos2::new(c.x, c.y + 8.0),
                Align2::CENTER_CENTER,
                mode_name,
                FontId::monospace(14.0),
                mode_color,
            );

            if resp.clicked() {
                app.mode.toggle();
            }
        });
}

fn render_quadrant_panel(
    ui: &mut egui::Ui,
    rect: Rect,
    id_source: &'static str,
    pointer_in_center_circle: bool,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> bool {
    let resp = ui.interact(rect, ui.make_persistent_id(id_source), Sense::click());
    if resp.hovered() && !pointer_in_center_circle {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let mut frame = telemetry_panel_frame();
    if resp.hovered() && !pointer_in_center_circle {
        frame = frame.stroke(Stroke::new(1.0, BORDER_FOCUS));
    }

    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        frame.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.set_min_size(ui.available_size());
            add_contents(ui);
        });
    });

    resp.clicked() && !pointer_in_center_circle
}

// 1. TOP-LEFT QUADRANT: HEALTH & SUIT (Inner corner = bottom-right -> reserve right clearance on bottom bar)
fn render_health_quadrant(ui: &mut egui::Ui, app: &BiomonApp) {
    let snap = &app.snapshot;
    let health_status = if snap.alerts.health_danger {
        TelemetryStatus::Critical
    } else if snap.shock_index >= 0.85 {
        TelemetryStatus::Warning
    } else {
        TelemetryStatus::Nominal
    };

    section_header(ui, "HEALTH & SUIT", health_status);

    let suit_p = snap.suit_pressure_kpa.unwrap_or(29.6);
    let suit_col = if suit_p >= 25.0 {
        STATUS_NOMINAL
    } else {
        STATUS_CRITICAL
    };
    let co2_col = if snap.cabin_co2_ppm > 3000.0 {
        STATUS_CRITICAL
    } else {
        STATUS_NOMINAL
    };

    ui.horizontal(|ui| {
        let left_w = (ui.available_width() - 40.0).max(80.0);
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, 28.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                hero_metric(ui, &format!("{:.0}", snap.hr_bpm), "BPM", health_status);
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui_components::suit_schematic(
                ui,
                28.0,
                [TEXT_SECONDARY, suit_col, co2_col, TEXT_SECONDARY, suit_col],
            );
        });
    });

    let sbp_str = format!("{:.0} mmHg", snap.sbp_mmhg);
    let spo2_str = format!("{:.0}%", snap.spo2_pct);
    let press_str = format!("{:.1} kPa", suit_p);
    sub_metric_grid(
        ui,
        &[
            ("SBP", &sbp_str),
            ("SPO2", &spo2_str),
            ("SUIT PRESS", &press_str),
        ],
    );

    let sweat_str = format!("{:.0} mL/h", snap.sweat_ml_per_sec * 3600.0);
    let si_str = format!("{:.2}", snap.shock_index);
    let ortho_str = snap.orthostatic_risk;
    let bottom_row_w = (ui.available_width() - CENTER_CORNER_CLEARANCE).max(120.0);
    ui.allocate_ui(Vec2::new(bottom_row_w, 25.0), |ui| {
        sub_metric_grid(
            ui,
            &[
                ("SWEAT RATE", &sweat_str),
                ("SHOCK IDX", &si_str),
                ("ORTHO RISK", ortho_str),
            ],
        );
    });

    // Bottom: Custom 4px linear range gauge with corner clearance for the 84px center circle
    let (hr_lo, hr_hi) = calc::phase_hr_corridor(&snap.active_phase);
    let span = (hr_hi - hr_lo).max(1.0) as f32;
    let wing = span * (0.18 / 0.64);
    let full_lo = (hr_lo as f32) - wing;
    let full_hi = (hr_hi as f32) + wing;
    let norm = ((snap.hr_bpm as f32 - full_lo) / (full_hi - full_lo).max(1.0)).clamp(0.0, 1.0);
    let bar_w = (ui.available_width() - CENTER_CORNER_CLEARANCE).max(80.0);
    ui.allocate_ui(Vec2::new(bar_w, 8.0), |ui| {
        telemetry_range_bar(ui, norm, 0.18..=0.82, health_status);
    });
}

// 2. TOP-RIGHT QUADRANT: HUB & NAV (Inner corner = bottom-left -> reserve left clearance on bottom rows)
fn render_hub_quadrant(ui: &mut egui::Ui, app: &BiomonApp) {
    let snap = &app.snapshot;
    let hub_status = if snap.alerts.hub_danger {
        TelemetryStatus::Critical
    } else if snap.hub_distance_m > 1000 {
        TelemetryStatus::Warning
    } else {
        TelemetryStatus::Nominal
    };

    section_header(ui, "HUB & NAV", hub_status);

    ui.horizontal(|ui| {
        let left_w = (ui.available_width() - 40.0).max(80.0);
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, 28.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                hero_metric(ui, &format!("{}", snap.hub_distance_m), "M", hub_status);
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let compass_col = if snap.alerts.hub_danger {
                STATUS_CRITICAL
            } else {
                ACCENT_CYAN
            };
            ui_components::compass_dial(
                ui,
                28.0,
                snap.heading_deg,
                snap.target_bearing_deg,
                compass_col,
            );
        });
    });

    let hdg_str = format!("{:03.0}° {}", snap.heading_deg, snap.cardinal_heading());
    let brg_str = format!("{:03.0}°", snap.target_bearing_deg);
    let phase_str = snap.active_phase.clone();
    sub_metric_grid(
        ui,
        &[
            ("HEADING", &hdg_str),
            ("BEARING", &brg_str),
            ("PHASE", &phase_str),
        ],
    );

    let eva_str = format!(
        "{:02}:{:02}",
        snap.eva_elapsed_sec / 60,
        snap.eva_elapsed_sec % 60
    );
    let imu_str = format!("{:.2} idx", snap.imu_activity_idx);
    let cab_t_str = format!("{:.1} C", snap.cabin_temp_c.unwrap_or(21.5));
    ui.horizontal(|ui| {
        ui.add_space(CENTER_CORNER_CLEARANCE);
        let rem_w = ui.available_width().max(120.0);
        ui.allocate_ui(Vec2::new(rem_w, 25.0), |ui| {
            sub_metric_grid(
                ui,
                &[
                    ("EVA ELAPSED", &eva_str),
                    ("IMU MOTION", &imu_str),
                    ("HAB TEMP", &cab_t_str),
                ],
            );
        });
    });

    let range_norm = (snap.hub_distance_m as f32 / 1500.0).clamp(0.0, 1.0);
    ui.horizontal(|ui| {
        ui.add_space(CENTER_CORNER_CLEARANCE);
        let rem_w = ui.available_width().max(80.0);
        ui.allocate_ui(Vec2::new(rem_w, 8.0), |ui| {
            telemetry_range_bar(ui, range_norm, 0.0..=0.67, hub_status);
        });
    });
}

// 3. BOTTOM-LEFT QUADRANT: COMMS (Inner corner = top-right -> reserve right clearance on header & hero rows)
fn render_comms_quadrant(ui: &mut egui::Ui, app: &BiomonApp) {
    let snap = &app.snapshot;
    let online = snap.comms_state == ConnectionState::Online;
    let comms_status = if online {
        TelemetryStatus::Nominal
    } else if app.lan_client.is_manual_blackout() {
        TelemetryStatus::Warning
    } else {
        TelemetryStatus::Critical
    };

    let top_clear_w = (ui.available_width() - CENTER_CORNER_CLEARANCE).max(120.0);
    ui.allocate_ui(Vec2::new(top_clear_w, 14.0), |ui| {
        section_header(ui, "COMMS", comms_status);
    });

    let comms_status_label = if online {
        "ONLINE"
    } else if app.lan_client.is_manual_blackout() {
        "BLACKOUT"
    } else if app.hub_endpoint.starts_with("ROSTER FULL") {
        "FULL"
    } else if app.hub_endpoint.starts_with("SEARCHING") {
        "SEARCHING"
    } else {
        "OFFLINE"
    };

    let slot_unit = if app.hub_endpoint.starts_with("SEARCHING") && !online {
        "AUTO"
    } else {
        snap.astronaut_id.as_str()
    };

    ui.allocate_ui(Vec2::new(top_clear_w, 28.0), |ui| {
        ui.horizontal(|ui| {
            let left_w = (ui.available_width() - 36.0).max(80.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 28.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    hero_metric(ui, comms_status_label, slot_unit, comms_status);
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui_components::signal_bars(ui, 28.0, online);
            });
        });
    });

    let delay_str = format!("{:04.1} min", snap.one_way_light_min);
    let dist_str = format!("{:.2} AU", snap.earth_mars_au);
    let slot_str = snap.astronaut_id.clone();
    sub_metric_grid(
        ui,
        &[
            ("LIGHT DELAY", &delay_str),
            ("EPHEMERIS", &dist_str),
            ("CREW SLOT", &slot_str),
        ],
    );

    let queue_str = format!("{} rec", snap.unsynced.total());
    let tx_str = format!("{} pkts", app.lan_client.frames_sent());
    let link_ep = if online { "HUB LINKED" } else { "SCANNING" };
    sub_metric_grid(
        ui,
        &[
            ("WAL QUEUE", &queue_str),
            ("TX FRAMES", &tx_str),
            ("LINK STATE", link_ep),
        ],
    );

    let owlt_norm = ((snap.one_way_light_min as f32 - 3.0) / 20.0).clamp(0.0, 1.0);
    telemetry_range_bar(ui, owlt_norm, 0.0..=0.75, comms_status);
}

// 4. BOTTOM-RIGHT QUADRANT: HAZARD & ENV (Inner corner = top-left -> reserve left clearance on header & hero rows)
fn render_hazard_quadrant(ui: &mut egui::Ui, app: &BiomonApp) {
    let snap = &app.snapshot;
    let hazard_alert = snap.alerts.hazard_danger;
    let hazard_status = if hazard_alert {
        TelemetryStatus::Critical
    } else if snap.cabin_co2_ppm > 2000.0 || snap.radiation_usv_hr > 20.0 {
        TelemetryStatus::Warning
    } else {
        TelemetryStatus::Nominal
    };

    ui.horizontal(|ui| {
        ui.add_space(CENTER_CORNER_CLEARANCE);
        let rem_w = ui.available_width().max(120.0);
        ui.allocate_ui(Vec2::new(rem_w, 14.0), |ui| {
            section_header(ui, "HAZARD & ENV", hazard_status);
        });
    });

    let hazard_label = if hazard_alert { "ALERT" } else { "SAFE" };
    let rad_unit = format!("{:.1} uSv/h", snap.radiation_usv_hr);

    ui.horizontal(|ui| {
        ui.add_space(CENTER_CORNER_CLEARANCE);
        let rem_w = ui.available_width().max(120.0);
        ui.allocate_ui(Vec2::new(rem_w, 28.0), |ui| {
            ui.horizontal(|ui| {
                let left_w = (ui.available_width() - 36.0).max(80.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 28.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        hero_metric(ui, hazard_label, &rad_unit, hazard_status);
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                    let icon_col = if hazard_alert {
                        STATUS_CRITICAL
                    } else {
                        TEXT_SECONDARY
                    };
                    icons::draw_hazard_icon(ui.painter(), icon_rect.center(), 12.5, icon_col);
                });
            });
        });
    });

    let co2_str = format!("{:.0} ppm", snap.cabin_co2_ppm);
    let o2_str = format!("{:.1}%", snap.cabin_o2_pct.unwrap_or(20.9));
    let sans_str = snap
        .sans_state
        .as_ref()
        .map(|s| s.sans_risk.as_str())
        .unwrap_or("LOW")
        .to_string();
    sub_metric_grid(
        ui,
        &[
            ("CABIN CO2", &co2_str),
            ("CABIN O2", &o2_str),
            ("SANS RISK", &sans_str),
        ],
    );

    let rad_str = format!("{:.2} uSv/h", snap.radiation_usv_hr);
    let n2_str = format!("{:.2}", snap.blood_n2_idx.unwrap_or(1.08));
    let cab_p_str = format!("{:.1} kPa", snap.cabin_pressure_kpa.unwrap_or(101.3));
    sub_metric_grid(
        ui,
        &[
            ("RAD FLUX", &rad_str),
            ("N2 R-INDEX", &n2_str),
            ("CABIN PRESS", &cab_p_str),
        ],
    );

    let rad_norm = (snap.radiation_usv_hr as f32 / 60.0).clamp(0.0, 1.0);
    telemetry_range_bar(ui, rad_norm, 0.0..=0.83, hazard_status);
}

// ============================================================================
// DETAIL SCREENS (`1.0px` outer panel border only, zero nested box clutter)
// ============================================================================

fn render_detail_screen(ui: &mut egui::Ui, app: &mut BiomonApp, quadrant: QuadrantId) {
    let is_alert = match quadrant {
        QuadrantId::HealthAndSuit => app.snapshot.alerts.health_danger,
        QuadrantId::HubAndNav => app.snapshot.alerts.hub_danger,
        QuadrantId::CommsAndDisplay => app.snapshot.alerts.comms_danger,
        QuadrantId::HazardAndEnv => app.snapshot.alerts.hazard_danger,
    };
    let status = if is_alert {
        TelemetryStatus::Critical
    } else {
        TelemetryStatus::Nominal
    };
    let theme = CardTheme::for_mobile(app.mode == AppMode::InputMode, is_alert);
    let (cycle_mode, mode_name) = active_cycle_mode(app);
    let mode_color = cycle_mode_color(cycle_mode);
    let ctx = ui.ctx().clone();

    telemetry_panel_frame().show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        section_header(ui, quadrant.title(), status);
        ui.add_space(4.0);

        let total_h = ui.available_height();
        let footer_h = 34.0;
        let body_h = (total_h - footer_h - 6.0).max(80.0);

        ui.allocate_ui(Vec2::new(ui.available_width(), body_h), |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match quadrant {
                    QuadrantId::HealthAndSuit => render_health_detail(ui, app, theme, is_alert),
                    QuadrantId::HubAndNav => render_hub_nav_detail(ui, app, theme, is_alert),
                    QuadrantId::CommsAndDisplay => render_comms_detail(ui, app, theme, is_alert),
                    QuadrantId::HazardAndEnv => render_hazard_detail(ui, app, theme, is_alert),
                });
        });

        ui.add_space(4.0);
        // Bottom action strip inside Detail view: [ CYCLE : MODE ] + [ < RETURN TO HUD ]
        ui.columns(2, |cols| {
            let w0 = cols[0].available_width();
            let (cycle_rect, cycle_resp) =
                cols[0].allocate_exact_size(Vec2::new(w0, footer_h), Sense::click());
            if cycle_resp.hovered() {
                cols[0].ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let fill = lerp_with_panel(mode_color, if cycle_resp.hovered() { 0.28 } else { 0.20 });
            cols[0].painter().rect(
                cycle_rect,
                CornerRadius::same(4),
                fill,
                Stroke::new(2.0, mode_color),
                StrokeKind::Inside,
            );
            cols[0].painter().text(
                cycle_rect.center(),
                Align2::CENTER_CENTER,
                format!("CYCLE MODE : {mode_name}"),
                FontId::monospace(12.0),
                mode_color,
            );
            if cycle_resp.clicked() {
                app.mode.toggle();
            }

            let w1 = cols[1].available_width();
            if ui_components::touch_button(
                &mut cols[1],
                &ctx,
                ("detail_return_btn", quadrant as u8),
                Vec2::new(w1, footer_h),
                "[ < RETURN TO HUD ]",
                "",
                false,
                theme,
            )
            .clicked()
            {
                app.screen = Screen::MainHud;
            }
        });
    });
}

fn render_health_detail(ui: &mut egui::Ui, app: &mut BiomonApp, theme: CardTheme, is_alert: bool) {
    let ctx = ui.ctx().clone();
    if app.mode == AppMode::ViewMode {
        let snap = &app.snapshot;
        let val_col = if is_alert {
            STATUS_CRITICAL
        } else {
            TEXT_PRIMARY
        };
        let avail_w = ui.available_width();
        let avail_h = ui.available_height();
        let narrow = avail_w < 540.0;
        let gap = 6.0;

        let cards: [(&str, String, Color32); 8] = [
            ("HEART RATE", format!("{:.0} BPM", snap.hr_bpm), val_col),
            (
                "CUFF SBP / RESP",
                format!("{:.0} mmHg / {:.0}", snap.sbp_mmhg, snap.resp_brpm),
                TEXT_PRIMARY,
            ),
            (
                "SPO2 / TISSUE O2",
                format!(
                    "{:.0}% / {:.0}%",
                    snap.spo2_pct,
                    snap.tissue_o2_pct.unwrap_or(93.5)
                ),
                val_col,
            ),
            (
                "N2 R-IDX / SHOCK",
                format!(
                    "{:.2} / {:.2}",
                    snap.blood_n2_idx.unwrap_or(1.08),
                    snap.shock_index
                ),
                val_col,
            ),
            (
                "SUIT PRESS / HUMID",
                format!(
                    "{:.1} kPa / {:.0}%",
                    snap.suit_pressure_kpa.unwrap_or(29.6),
                    snap.suit_humidity_pct.unwrap_or(38.0)
                ),
                TEXT_PRIMARY,
            ),
            (
                "SKIN / BURN RATE",
                format!(
                    "{:.1} C / {:.0} kcal/h",
                    snap.skin_temp_c,
                    snap.kcal_per_sec * 3600.0
                ),
                TEXT_PRIMARY,
            ),
            (
                "SWEAT / FLUID BAL",
                format!(
                    "{:.0} mL / {:.0} mL",
                    snap.daily_physio.sweat_loss_ml_total, snap.daily_nutrition.fluid_ml_total
                ),
                if (snap.daily_physio.sweat_loss_ml_total - snap.daily_nutrition.fluid_ml_total)
                    > 1500.0
                {
                    STATUS_CRITICAL
                } else {
                    TEXT_PRIMARY
                },
            ),
            (
                "OSTEO / ORTHO",
                format!(
                    "{} / {}",
                    snap.osteo_state
                        .as_ref()
                        .map(|o| o.osteo_risk.as_str())
                        .unwrap_or("LOW"),
                    snap.orthostatic_risk
                ),
                TEXT_PRIMARY,
            ),
        ];

        let cols_per_row = if narrow { 2 } else { 4 };
        let card_rows = 8 / cols_per_row;
        let top_frac = if narrow { 0.58 } else { 0.52 };
        let row_h = ((avail_h * top_frac - gap * (card_rows as f32)) / card_rows as f32).max(36.0);

        for row_idx in 0..card_rows {
            let start = row_idx * cols_per_row;
            ui.columns(cols_per_row, |cols| {
                for c in 0..cols_per_row {
                    let (lbl, val, col) = &cards[start + c];
                    ui_components::stat_card(&mut cols[c], row_h, lbl, val, *col, theme);
                }
            });
            ui.add_space(gap);
        }

        let (lo, hi) = calc::phase_hr_corridor(&snap.active_phase);
        elevated_card_frame().show(ui, |ui| {
            let eva_str = format!(
                "{:02}:{:02}",
                snap.eva_elapsed_sec / 60,
                snap.eva_elapsed_sec % 60
            );
            let corr_str = format!("{:.0}-{:.0} BPM", lo, hi);
            let kcal_str = format!(
                "{:.0}/{:.0} kcal",
                snap.daily_nutrition.kcal_total, snap.daily_physio.kcal_burned_total
            );
            let na_ca_str = format!(
                "{:.0} Na / {:.0} Ca mg",
                snap.daily_nutrition.sodium_mg_total, snap.daily_nutrition.calcium_mg_total
            );
            sub_metric_grid(
                ui,
                &[
                    ("PHASE CORRIDOR", &corr_str),
                    ("EVA ELAPSED", &eva_str),
                    ("SOL ENERGY", &kcal_str),
                    ("ELECTROLYTES", &na_ca_str),
                ],
            );
            ui.add_space(4.0);
            ui_components::corridor_bar(
                ui,
                ui.available_width(),
                snap.hr_bpm as f32,
                lo as f32,
                hi as f32,
                val_col,
            );
        });
    } else {
        let avail_w = ui.available_width();
        let avail_h = ui.available_height();
        let narrow = avail_w < 540.0;
        let gap = 6.0;
        let food_count = app.snapshot.food_cache.len();
        let selected_idx = app.selected_food_idx.min(food_count.saturating_sub(1));

        let food_cols = if narrow { 2 } else { 3 };
        let food_rows = food_count.max(1).div_ceil(food_cols);
        let portion_rows = if narrow { 2 } else { 1 };
        let total_rows = (food_rows + portion_rows + 2) as f32;
        let btn_h = ((avail_h - gap * (total_rows + 2.0)) / total_rows).clamp(32.0, 52.0);

        ui.horizontal(|ui| {
            status_badge(ui, &app.status_banner, TelemetryStatus::Info);
        });
        ui.add_space(4.0);

        let foods: Vec<(usize, String, String)> = app
            .snapshot
            .food_cache
            .iter()
            .enumerate()
            .map(|(idx, f)| {
                let short_name = f
                    .item_name
                    .split_whitespace()
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" ");
                (
                    idx,
                    format!("{} {}", f.food_id, short_name),
                    format!("{:.0} kcal  {:.0} Na", f.kcal, f.sodium_mg),
                )
            })
            .collect();

        for chunk in foods.chunks(food_cols) {
            ui.columns(food_cols, |cols| {
                for (c, (idx, left, right)) in chunk.iter().enumerate() {
                    let w = cols[c].available_width();
                    if ui_components::touch_button(
                        &mut cols[c],
                        &ctx,
                        ("food_select", *idx),
                        Vec2::new(w, btn_h),
                        left,
                        right,
                        selected_idx == *idx,
                        CardTheme::INPUT,
                    )
                    .clicked()
                    {
                        app.selected_food_idx = *idx;
                    }
                }
            });
            ui.add_space(gap);
        }

        let pcts = [100_u8, 50, 25, 0];
        if narrow {
            for r in 0..2 {
                ui.columns(2, |cols| {
                    for c in 0..2 {
                        let pct = pcts[r * 2 + c];
                        let w = cols[c].available_width();
                        let label = format!("PORTION {}%", pct);
                        if ui_components::touch_button(
                            &mut cols[c],
                            &ctx,
                            ("meal_pct_btn", pct),
                            Vec2::new(w, btn_h),
                            &label,
                            "",
                            app.selected_meal_pct == pct,
                            CardTheme::INPUT,
                        )
                        .clicked()
                        {
                            app.selected_meal_pct = pct;
                        }
                    }
                });
                ui.add_space(gap);
            }
        } else {
            ui.columns(4, |cols| {
                for (i, pct) in pcts.iter().enumerate() {
                    let w = cols[i].available_width();
                    let label = format!("PORTION {}%", pct);
                    if ui_components::touch_button(
                        &mut cols[i],
                        &ctx,
                        ("meal_pct_btn", *pct),
                        Vec2::new(w, btn_h),
                        &label,
                        "",
                        app.selected_meal_pct == *pct,
                        CardTheme::INPUT,
                    )
                    .clicked()
                    {
                        app.selected_meal_pct = *pct;
                    }
                }
            });
            ui.add_space(gap);
        }

        ui.columns(3, |cols| {
            let w0 = cols[0].available_width();
            if ui_components::touch_button(
                &mut cols[0],
                &ctx,
                "commit_meal_log",
                Vec2::new(w0, btn_h),
                if narrow {
                    "LOG MEAL"
                } else {
                    "LOG SELECTED MEAL"
                },
                &format!("{}%", app.selected_meal_pct),
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.log_selected_meal();
            }

            let w1 = cols[1].available_width();
            if ui_components::touch_button(
                &mut cols[1],
                &ctx,
                "commit_fluid_log",
                Vec2::new(w1, btn_h),
                "+250ML POUCH",
                "FLUID",
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.log_hydration_pouch();
            }

            let w2 = cols[2].available_width();
            if ui_components::touch_button(
                &mut cols[2],
                &ctx,
                "commit_exercise_log",
                Vec2::new(w2, btn_h),
                "+15M EXERCISE",
                "ARED",
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.log_exercise_session("ARED-15M", "15M ARED RESISTANCE");
            }
        });
        ui.add_space(gap);

        let in_burn_str = format!(
            "{:.0}/{:.0} kcal",
            app.snapshot.daily_nutrition.kcal_total, app.snapshot.daily_physio.kcal_burned_total
        );
        let na_str = format!("{:.0} mg", app.snapshot.daily_nutrition.sodium_mg_total);
        let fluid_str = format!("{:.0} mL", app.snapshot.daily_nutrition.fluid_ml_total);
        let recent_txt = if app.snapshot.recent_inputs.is_empty() {
            "NO LOGS".to_string()
        } else {
            app.snapshot
                .recent_inputs
                .iter()
                .take(2)
                .map(|inp| {
                    format!(
                        "{} ({}%)",
                        inp.reference_code.as_deref().unwrap_or(&inp.input_type),
                        inp.consumption_pct.unwrap_or(100)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        };

        elevated_card_frame().show(ui, |ui| {
            sub_metric_grid(
                ui,
                &[
                    ("INTAKE / BURN", &in_burn_str),
                    ("SODIUM", &na_str),
                    ("FLUID", &fluid_str),
                    ("RECENT WAL", &recent_txt),
                ],
            );
        });
    }
}

fn render_hub_nav_detail(ui: &mut egui::Ui, app: &mut BiomonApp, theme: CardTheme, is_alert: bool) {
    let ctx = ui.ctx().clone();
    let val_col = if is_alert {
        STATUS_CRITICAL
    } else {
        TEXT_PRIMARY
    };
    let avail_w = ui.available_width();
    let avail_h = ui.available_height();
    let narrow = avail_w < 540.0;
    let gap = 6.0;
    let top_h = ((avail_h - gap * 4.0) / if narrow { 5.0 } else { 3.5 }).clamp(36.0, 58.0);

    let nav_cards: [(&str, String, Color32); 4] = [
        (
            "HABITAT RANGE",
            format!("{} M", app.snapshot.hub_distance_m),
            val_col,
        ),
        (
            "HEADING / CARDINAL",
            format!(
                "{:03.0}° {}",
                app.snapshot.heading_deg,
                app.snapshot.cardinal_heading()
            ),
            TEXT_PRIMARY,
        ),
        (
            "PHASE / MISSION SOL",
            format!(
                "{} / SOL {:02}",
                app.snapshot.active_phase, app.snapshot.mission_day
            ),
            TEXT_PRIMARY,
        ),
        (
            "G-LOAD / IMU ACT",
            format!(
                "{:.2} G / {:.2}",
                app.snapshot.g_load, app.snapshot.imu_activity_idx
            ),
            TEXT_PRIMARY,
        ),
    ];

    if narrow {
        for r in 0..2 {
            ui.columns(2, |cols| {
                for c in 0..2 {
                    let (lbl, val, col) = &nav_cards[r * 2 + c];
                    ui_components::stat_card(&mut cols[c], top_h, lbl, val, *col, theme);
                }
            });
            ui.add_space(gap);
        }
    } else {
        ui.columns(4, |cols| {
            for c in 0..4 {
                let (lbl, val, col) = &nav_cards[c];
                ui_components::stat_card(&mut cols[c], top_h, lbl, val, *col, theme);
            }
        });
        ui.add_space(gap);
    }

    if app.mode == AppMode::ViewMode {
        elevated_card_frame().show(ui, |ui| {
            let profile_str = format!(
                "{} ({:.0}kg {:.0}cm)",
                app.snapshot.callsign, app.snapshot.weight_kg, app.snapshot.height_cm
            );
            let cabin_str = format!(
                "{:.2} / {:.1} C",
                app.snapshot.cabin_motion_idx,
                app.snapshot.cabin_temp_c.unwrap_or(21.5)
            );
            let eph_str = format!(
                "{:.2} AU ({:04.1}m)",
                app.snapshot.earth_mars_au, app.snapshot.one_way_light_min
            );
            let seq_str = format!("#{}", app.snapshot.seq_id);
            sub_metric_grid(
                ui,
                &[
                    ("CREW PROFILE", &profile_str),
                    ("MOTION / TEMP", &cabin_str),
                    ("EPHEMERIS", &eph_str),
                    ("TELEMETRY SEQ", &seq_str),
                ],
            );
        });
    } else {
        let phases = ["LAUNCH", "ORBIT", "EVA", "REENTRY"];
        if narrow {
            for r in 0..2 {
                ui.columns(2, |cols| {
                    for c in 0..2 {
                        let phase = phases[r * 2 + c];
                        let w = cols[c].available_width();
                        let active = app.snapshot.active_phase.eq_ignore_ascii_case(phase);
                        if ui_components::touch_button(
                            &mut cols[c],
                            &ctx,
                            ("nav_phase_btn", phase),
                            Vec2::new(w, top_h),
                            phase,
                            if active { "ACTIVE" } else { "" },
                            active,
                            CardTheme::INPUT,
                        )
                        .clicked()
                        {
                            app.set_mission_phase(phase);
                        }
                    }
                });
                ui.add_space(gap);
            }
        } else {
            ui.columns(4, |cols| {
                for (i, phase) in phases.iter().enumerate() {
                    let w = cols[i].available_width();
                    let active = app.snapshot.active_phase.eq_ignore_ascii_case(phase);
                    if ui_components::touch_button(
                        &mut cols[i],
                        &ctx,
                        ("nav_phase_btn", *phase),
                        Vec2::new(w, top_h),
                        phase,
                        if active { "ACTIVE" } else { "" },
                        active,
                        CardTheme::INPUT,
                    )
                    .clicked()
                    {
                        app.set_mission_phase(phase);
                    }
                }
            });
            ui.add_space(gap);
        }

        ui.columns(4, |cols| {
            let w0 = cols[0].available_width();
            if ui_components::touch_button(
                &mut cols[0],
                &ctx,
                "nav_hdg_left",
                Vec2::new(w0, top_h),
                "HDG -45°",
                "",
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.snapshot.heading_deg = (app.snapshot.heading_deg - 45.0).rem_euclid(360.0);
            }

            let w1 = cols[1].available_width();
            if ui_components::touch_button(
                &mut cols[1],
                &ctx,
                "nav_hdg_right",
                Vec2::new(w1, top_h),
                "HDG +45°",
                "",
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.snapshot.heading_deg = (app.snapshot.heading_deg + 45.0).rem_euclid(360.0);
            }

            let w2 = cols[2].available_width();
            if ui_components::touch_button(
                &mut cols[2],
                &ctx,
                "nav_range_plus",
                Vec2::new(w2, top_h),
                "RANGE +250M",
                "",
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.snapshot.hub_distance_m = (app.snapshot.hub_distance_m + 250).min(3000);
                app.snapshot.recompute_derived();
            }

            let w3 = cols[3].available_width();
            if ui_components::touch_button(
                &mut cols[3],
                &ctx,
                "nav_range_home",
                Vec2::new(w3, top_h),
                "HUB 222M",
                "",
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.snapshot.hub_distance_m = 222;
                app.snapshot.recompute_derived();
            }
        });
    }
}

fn render_comms_detail(ui: &mut egui::Ui, app: &mut BiomonApp, theme: CardTheme, is_alert: bool) {
    let ctx = ui.ctx().clone();
    let val_col = if is_alert {
        STATUS_CRITICAL
    } else {
        TEXT_PRIMARY
    };
    let avail_w = ui.available_width();
    let avail_h = ui.available_height();
    let narrow = avail_w < 540.0;
    let gap = 6.0;
    let row_h = ((avail_h - gap * 5.0) / if narrow { 7.0 } else { 5.0 }).clamp(34.0, 52.0);

    let link_status_label = if app.snapshot.comms_state == ConnectionState::Online {
        "ONLINE"
    } else if app.lan_client.is_manual_blackout() {
        "BLACKOUT"
    } else if app.hub_endpoint.starts_with("ROSTER FULL") {
        "ROSTER FULL"
    } else if app.hub_endpoint.starts_with("SEARCHING") {
        "SEARCHING"
    } else {
        "OFFLINE"
    };

    let top_cards: [(&str, String, Color32); 4] = [
        ("SURFACE LAN LINK", link_status_label.to_string(), val_col),
        ("HUB ENDPOINT", app.hub_endpoint.clone(), TEXT_PRIMARY),
        (
            "CREW SLOT / QUEUE",
            format!(
                "{} ({})  {} rec",
                app.snapshot.astronaut_id,
                app.snapshot.callsign,
                app.snapshot.unsynced.total()
            ),
            TEXT_PRIMARY,
        ),
        (
            "ONE-WAY LIGHT DELAY",
            format!("{:04.1} MIN", app.snapshot.one_way_light_min),
            TEXT_PRIMARY,
        ),
    ];

    if narrow {
        for r in 0..2 {
            ui.columns(2, |cols| {
                for c in 0..2 {
                    let (lbl, val, col) = &top_cards[r * 2 + c];
                    ui_components::stat_card(&mut cols[c], row_h, lbl, val, *col, theme);
                }
            });
            ui.add_space(gap);
        }
    } else {
        ui.columns(4, |cols| {
            for c in 0..4 {
                let (lbl, val, col) = &top_cards[c];
                ui_components::stat_card(&mut cols[c], row_h, lbl, val, *col, theme);
            }
        });
        ui.add_space(gap);
    }

    let tel_str = format!("{} frames", app.snapshot.unsynced.telemetry_frames);
    let slp_str = format!("{} epochs", app.snapshot.unsynced.sleep_epochs);
    let dly_str = format!("{} rows", app.snapshot.unsynced.daily_states);
    let latest_input_str = app
        .snapshot
        .recent_inputs
        .first()
        .map(|inp| {
            format!(
                "{} {} ({}%)",
                inp.input_type,
                inp.reference_code.as_deref().unwrap_or("-"),
                inp.consumption_pct.unwrap_or(100)
            )
        })
        .unwrap_or_else(|| "QUEUE EMPTY".to_string());

    elevated_card_frame().show(ui, |ui| {
        sub_metric_grid(
            ui,
            &[
                ("RING BUFFER", &tel_str),
                ("SLEEP QUEUE", &slp_str),
                ("DAILY QUEUE", &dly_str),
                ("LATEST LOG", &latest_input_str),
            ],
        );
    });

    ui.add_space(gap);

    if app.mode == AppMode::ViewMode {
        ui.columns(2, |cols| {
            ui_components::stat_card(
                &mut cols[0],
                row_h,
                "EARTH–MARS DISTANCE",
                &format!("{:.3} AU", app.snapshot.earth_mars_au),
                TEXT_PRIMARY,
                theme,
            );
            ui_components::stat_card(
                &mut cols[1],
                row_h,
                "FRAMES TRANSMITTED",
                &format!("{} PKTS", app.lan_client.frames_sent()),
                TEXT_PRIMARY,
                theme,
            );
        });
    } else {
        ui.columns(4, |cols| {
            let w0 = cols[0].available_width();
            if ui_components::touch_button(
                &mut cols[0],
                &ctx,
                "comms_flush_btn",
                Vec2::new(w0, row_h),
                "FLUSH & SYNC",
                &format!("{} REC", app.snapshot.unsynced.total()),
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.sync_queued_packets();
            }

            let w1 = cols[1].available_width();
            let manual_blackout = app.lan_client.is_manual_blackout();
            let toggle_lbl = if manual_blackout {
                "RESTORE LAN"
            } else {
                "BLACKOUT"
            };
            if ui_components::touch_button(
                &mut cols[1],
                &ctx,
                "comms_toggle_link",
                Vec2::new(w1, row_h),
                toggle_lbl,
                "",
                manual_blackout,
                CardTheme::INPUT,
            )
            .clicked()
            {
                let new_state = app.lan_client.toggle_connection_state();
                app.snapshot.comms_state = new_state;
                app.snapshot.recompute_derived();
                app.status_banner = format!("LAN STATE: {}", new_state.label());
            }

            let w2 = cols[2].available_width();
            if ui_components::touch_button(
                &mut cols[2],
                &ctx,
                "comms_rescan_btn",
                Vec2::new(w2, row_h),
                "RESCAN LAN",
                if app.hub_endpoint.starts_with("SEARCHING") {
                    "SCANNING"
                } else {
                    "PROBE"
                },
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.rescan_lan();
            }

            let w3 = cols[3].available_width();
            if ui_components::touch_button(
                &mut cols[3],
                &ctx,
                "comms_crew_cycle_btn",
                Vec2::new(w3, row_h),
                "CREW ID",
                &format!("{} ({})", app.snapshot.astronaut_id, app.snapshot.callsign),
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.cycle_crew_identity();
            }
        });

        ui.add_space(gap);

        ui.columns(3, |cols| {
            let w0 = cols[0].available_width();
            if ui_components::touch_button(
                &mut cols[0],
                &ctx,
                "comms_sim_scenario_btn",
                Vec2::new(w0, row_h),
                "SIM SCENARIO",
                app.sim.scenario.label(),
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.cycle_sim_scenario();
            }

            let w1 = cols[1].available_width();
            if ui_components::touch_button(
                &mut cols[1],
                &ctx,
                "comms_sim_toggle_btn",
                Vec2::new(w1, row_h),
                if app.sim.enabled {
                    "1HZ SIM: ON"
                } else {
                    "1HZ SIM: OFF"
                },
                app.sim.scenario.label(),
                app.sim.enabled,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.toggle_sim_enabled();
            }

            ui_components::stat_card(
                &mut cols[2],
                row_h,
                "FRAMES TRANSMITTED",
                &format!("{} PKTS", app.lan_client.frames_sent()),
                TEXT_PRIMARY,
                theme,
            );
        });

        ui.add_space(gap);

        let is_hotspot_preset =
            app.lan_client.hub_override().as_deref() == Some("192.168.137.1:7878");
        let is_auto = app.lan_client.hub_override().is_none();
        ui.columns(4, |cols| {
            let w0 = cols[0].available_width();
            if ui_components::touch_button(
                &mut cols[0],
                &ctx,
                "comms_hotspot_preset",
                Vec2::new(w0, row_h),
                "HOTSPOT AP",
                "192.168.137.1",
                is_hotspot_preset,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.toggle_hotspot_preset();
            }

            let w1 = cols[1].available_width();
            cols[1].allocate_ui_with_layout(
                Vec2::new(w1, row_h),
                Layout::left_to_right(Align::Center),
                |ui| {
                    egui::Frame::NONE
                        .fill(BG_ELEVATED)
                        .stroke(Stroke::new(1.0, BORDER_FOCUS))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.set_min_size(Vec2::new(
                                (w1 - 18.0).max(60.0),
                                (row_h - 12.0).max(20.0),
                            ));
                            ui.add(
                                egui::TextEdit::singleline(&mut app.hub_addr_input)
                                    .hint_text("192.168.137.1:7878")
                                    .frame(egui::Frame::NONE)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(13.0, FontFamily::Monospace))
                                    .text_color(TEXT_PRIMARY),
                            );
                        });
                },
            );

            let w2 = cols[2].available_width();
            if ui_components::touch_button(
                &mut cols[2],
                &ctx,
                "comms_connect_ip",
                Vec2::new(w2, row_h),
                "CONNECT IP",
                "MANUAL",
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                let v = app.hub_addr_input.clone();
                app.apply_hub_override(Some(&v));
            }

            let w3 = cols[3].available_width();
            if ui_components::touch_button(
                &mut cols[3],
                &ctx,
                "comms_auto_lan",
                Vec2::new(w3, row_h),
                "AUTO LAN",
                "SCAN",
                is_auto,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.apply_hub_override(None);
            }
        });
    }
}

fn render_directive_card(ui: &mut egui::Ui, directive: &str, is_alert: bool) {
    elevated_card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(
            egui::RichText::new("ACTIVE PROTOCOL DIRECTIVE")
                .font(FontId::proportional(10.0))
                .color(TEXT_MUTED),
        );
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(directive)
                    .font(FontId::monospace(13.0))
                    .color(if is_alert {
                        STATUS_CRITICAL
                    } else {
                        TEXT_PRIMARY
                    }),
            )
            .wrap(),
        );
    });
}

fn render_hazard_detail(ui: &mut egui::Ui, app: &mut BiomonApp, theme: CardTheme, is_alert: bool) {
    let ctx = ui.ctx().clone();
    let val_col = if is_alert {
        STATUS_CRITICAL
    } else {
        TEXT_PRIMARY
    };
    let avail_w = ui.available_width();
    let avail_h = ui.available_height();
    let narrow = avail_w < 540.0;
    let gap = 6.0;
    let row_h = ((avail_h - gap * 5.0) / if narrow { 6.0 } else { 4.5 }).clamp(34.0, 52.0);

    let sans_str = app
        .snapshot
        .sans_state
        .as_ref()
        .map(|s| format!("{} ({:.0})", s.sans_risk, s.sans_score))
        .unwrap_or_else(|| "LOW (24)".to_string());

    let top_cards: [(&str, String, Color32); 4] = [
        (
            "RADIATION FLUX",
            format!("{:.2} uSv/h", app.snapshot.radiation_usv_hr),
            val_col,
        ),
        (
            "CABIN CO2 / O2",
            format!(
                "{:.0} ppm / {:.1}%",
                app.snapshot.cabin_co2_ppm,
                app.snapshot.cabin_o2_pct.unwrap_or(20.9)
            ),
            val_col,
        ),
        (
            "CABIN PRESS / HUMID",
            format!(
                "{:.1} kPa / {:.0}%",
                app.snapshot.cabin_pressure_kpa.unwrap_or(101.3),
                app.snapshot.cabin_humidity_pct.unwrap_or(44.0)
            ),
            TEXT_PRIMARY,
        ),
        ("SANS RISK TIER", sans_str, TEXT_PRIMARY),
    ];

    if narrow {
        for r in 0..2 {
            ui.columns(2, |cols| {
                for c in 0..2 {
                    let (lbl, val, col) = &top_cards[r * 2 + c];
                    ui_components::stat_card(&mut cols[c], row_h, lbl, val, *col, theme);
                }
            });
            ui.add_space(gap);
        }
    } else {
        ui.columns(4, |cols| {
            for c in 0..4 {
                let (lbl, val, col) = &top_cards[c];
                ui_components::stat_card(&mut cols[c], row_h, lbl, val, *col, theme);
            }
        });
        ui.add_space(gap);
    }

    let proto_count = app.snapshot.protocols.len();
    let sel_idx = app.selected_protocol_idx.min(proto_count.saturating_sub(1));
    let unack = app
        .snapshot
        .local_alerts
        .iter()
        .filter(|a| a.acknowledged == 0)
        .count();

    if app.mode == AppMode::ViewMode {
        if let Some(proto) = app.snapshot.protocols.get(sel_idx).cloned() {
            elevated_card_frame().show(ui, |ui| {
                let r_str = format!("{:.2}", app.snapshot.blood_n2_idx.unwrap_or(1.08));
                let open_str = format!("{} open", unack);
                sub_metric_grid(
                    ui,
                    &[
                        ("PROTOCOL ID", &proto.protocol_id),
                        ("APPLICABLE PHASE", &proto.applicable_phase),
                        ("HAZARD CATEGORY", &proto.hazard_category),
                        ("N2 R-INDEX", &r_str),
                        ("LOCAL ALERTS", &open_str),
                    ],
                );
            });
            ui.add_space(gap);
            render_directive_card(ui, &proto.immediate_action, is_alert);
        }
        return;
    }

    let proto_cats: Vec<(usize, String)> = app
        .snapshot
        .protocols
        .iter()
        .enumerate()
        .map(|(i, p)| (i, p.hazard_category.clone()))
        .collect();

    if !proto_cats.is_empty() {
        ui.columns(proto_cats.len(), |cols| {
            for (i, cat) in &proto_cats {
                let w = cols[*i].available_width();
                if ui_components::touch_button(
                    &mut cols[*i],
                    &ctx,
                    ("proto_sel_btn", *i),
                    Vec2::new(w, row_h),
                    cat,
                    "",
                    sel_idx == *i,
                    CardTheme::INPUT,
                )
                .clicked()
                {
                    app.selected_protocol_idx = *i;
                }
            }
        });
    }

    ui.add_space(gap);

    if let Some(proto) = app.snapshot.protocols.get(sel_idx).cloned() {
        ui.columns(3, |cols| {
            ui_components::stat_card(
                &mut cols[0],
                row_h,
                &format!("{} ({})", proto.protocol_id, proto.applicable_phase),
                &proto.hazard_category,
                TEXT_PRIMARY,
                theme,
            );

            let w1 = cols[1].available_width();
            if ui_components::touch_button(
                &mut cols[1],
                &ctx,
                "prebreathe_step_btn",
                Vec2::new(w1, row_h),
                "O2 PREBREATHE +10M",
                &format!("R={:.2}", app.snapshot.blood_n2_idx.unwrap_or(1.08)),
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.step_prebreathe_washout(600.0);
            }

            let w2 = cols[2].available_width();
            if ui_components::touch_button(
                &mut cols[2],
                &ctx,
                "ack_local_alerts_btn",
                Vec2::new(w2, row_h),
                "ACK LOCAL ALERTS",
                &format!("{} OPEN", unack),
                unack > 0,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.acknowledge_alerts();
            }
        });

        ui.add_space(gap);
        ui.columns(2, |cols| {
            let w0 = cols[0].available_width();
            if ui_components::touch_button(
                &mut cols[0],
                &ctx,
                "hazard_sim_scenario_btn",
                Vec2::new(w0, row_h),
                "SIM SCENARIO",
                app.sim.scenario.label(),
                false,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.cycle_sim_scenario();
            }

            let w1 = cols[1].available_width();
            if ui_components::touch_button(
                &mut cols[1],
                &ctx,
                "hazard_sim_toggle_btn",
                Vec2::new(w1, row_h),
                "1HZ BIO SIM",
                if app.sim.enabled { "RUNNING" } else { "PAUSED" },
                app.sim.enabled,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.toggle_sim_enabled();
            }
        });

        ui.add_space(gap);
        render_directive_card(ui, &proto.immediate_action, is_alert);
    }
}
