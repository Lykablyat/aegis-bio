use crate::app::{
    CrewSummarySnapshot, HubApp, HubModule, HubScreen, HubUiSnapshot, MissionPhase, StressScenario,
};
use crate::calc;
use crate::icons;
use crate::theme::{
    self, ACCENT_CYAN, BG_CANVAS, BG_ELEVATED, BG_PANEL, BORDER_FOCUS, BORDER_SUBTLE, CycleMode,
    STATUS_CRITICAL, STATUS_NOMINAL, STATUS_WARNING, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
    TelemetryStatus, cycle_mode_color, elevated_card_frame, hero_metric,
    labeled_telemetry_range_bar, section_header, sub_metric_grid, telemetry_panel_frame,
};
use crate::ui_components::{self, CardTheme, StatusLevel, palette};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, Vec2,
};

// Re-export legacy palette aliases mapped to EVA Visor High-Contrast tokens
pub use palette::{
    BG_ACTIVE, BG_HOVER, BG_PRIMARY, INK_PRIMARY, OUTLINE_ALERT, OUTLINE_INPUT, OUTLINE_VIEW,
};

pub fn apply_mandated_visuals(ctx: &egui::Context) {
    theme::apply_theme(ctx);
}

/// Converts full role strings (`MISSION SPECIALIST`, `FLIGHT SURGEON`, etc.) into
/// compact 3-letter tactical flight codes (`CMD`, `PLT`, `MSP`, `FSG`, `PLD`, `ENG`).
fn role_code(role: &str) -> &'static str {
    let r = role.trim().to_ascii_uppercase();
    if r.contains("COMMANDER") || r == "CMD" {
        "CMD"
    } else if r.contains("PILOT") || r == "PLT" {
        "PLT"
    } else if r.contains("SURGEON") || r.contains("MED") || r == "FSG" {
        "FSG"
    } else if r.contains("PAYLOAD") || r == "PLD" {
        "PLD"
    } else if r.contains("ENGINEER") || r == "ENG" {
        "ENG"
    } else {
        "MSP"
    }
}

/// Formats multi-IP lists cleanly (`192.168.137.1 (+2)`) so IP strings never overflow status cards.
fn compact_ip_list(ips: &[String], fallback: &str) -> String {
    match ips.len() {
        0 => fallback.to_string(),
        1 => ips[0].clone(),
        n => format!("{} (+{})", ips[0], n - 1),
    }
}

/// Shortens long `LAST SYNC FRAME` strings (`AST-01 // DISCOVERY (192.168.1.128:61234)`)
/// into a crisp single-line summary (`AST-01 // DISC (192.168.1.128)`) that never clips.
fn compact_sync_frame(raw: &str) -> String {
    let mut s = raw
        .replace("DISCOVERY", "DISC")
        .replace("TELEMETRY", "TELEM")
        .replace("HEARTBEAT", "HB");
    if let (Some(open), Some(close)) = (s.find('('), s.find(')'))
        && close > open
    {
        let inside = &s[open + 1..close];
        if let Some((ip_only, _port)) = inside.split_once(':') {
            s = format!("{}({}){}", &s[..open], ip_only, &s[close + 1..]);
        }
    }
    if s.chars().count() > 28 {
        let truncated: String = s.chars().take(27).collect();
        format!("{truncated}\u{2026}")
    } else {
        s
    }
}

/// Maps the active `HubScreen` to its macro `CycleMode` and top-bar cycle button label (`180x28px`).
fn active_hub_cycle_mode(screen: HubScreen) -> (CycleMode, &'static str) {
    match screen {
        HubScreen::MainMenu => (CycleMode::Overview, "[ CYCLE VIEW : VIEW ]"),
        HubScreen::Module(HubModule::CrewVitalsMonitor) => {
            (CycleMode::Vitals, "[ CYCLE VIEW : VITALS ]")
        }
        HubScreen::Module(HubModule::PhaseAndStressControl) => {
            (CycleMode::Input, "[ CYCLE VIEW : INPUT ]")
        }
        HubScreen::Module(HubModule::MedicalAndIncidentLog) => {
            (CycleMode::HazardAlert, "[ CYCLE VIEW : ALERT ]")
        }
        HubScreen::Module(HubModule::FoodCatalogAndSync) => {
            (CycleMode::Overview, "[ CYCLE VIEW : SYNC ]")
        }
    }
}

pub fn render(ui: &mut egui::Ui, app: &mut HubApp) {
    ui.ctx().request_repaint();
    let time_sec = ui.input(|i| i.time);

    // 1. TOP TELEMETRY & FLAT TAB NAVIGATION STRIP (egui::Panel::top)
    egui::Panel::top("hub_status_header")
        .exact_size(92.0)
        .frame(egui::Frame::NONE.fill(BG_CANVAS).inner_margin(Margin {
            left: 16,
            right: 16,
            top: 10,
            bottom: 4,
        }))
        .show(ui, |ui| {
            // Integrated 38px top telemetry bar with Macro Cycle Mode color-coding + 2px peripheral strip
            render_top_telemetry_bar(ui, app);
            ui.add_space(6.0);

            // Flat Horizontal Tab Bar (zero individual bordered boxes; active tab has 2.0px bottom ACCENT_CYAN bar)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let avail_w = ui.available_width();
                let btn_w = ((avail_w - 24.0) / 5.0).max(120.0);
                let overview_active = app.screen == HubScreen::MainMenu;
                if nav_tab_button(
                    ui,
                    "TERMINAL MENU",
                    overview_active,
                    TelemetryStatus::Nominal,
                    btn_w,
                )
                .clicked()
                {
                    app.screen = HubScreen::MainMenu;
                }
                for module in [
                    HubModule::CrewVitalsMonitor,
                    HubModule::PhaseAndStressControl,
                    HubModule::MedicalAndIncidentLog,
                    HubModule::FoodCatalogAndSync,
                ] {
                    let active = app.screen == HubScreen::Module(module);
                    let status = module_status(module, &app.snapshot);
                    if nav_tab_button(ui, module.title(), active, status, btn_w).clicked() {
                        app.screen = HubScreen::Module(module);
                    }
                }
            });
        });

    // 2. BOTTOM STATUS BAR (egui::Panel::bottom)
    let owlt_total_sec = (app.snapshot.one_way_light_min * 60.0).round().max(1.0) as u64;
    let elapsed_cycle = (time_sec.max(0.0) as u64) % owlt_total_sec;
    let rem_sec = owlt_total_sec.saturating_sub(elapsed_cycle);
    let rem_mm = rem_sec / 60;
    let rem_ss = rem_sec % 60;

    egui::Panel::bottom("hub_status_footer")
        .exact_size(32.0)
        .frame(
            egui::Frame::NONE
                .fill(BG_PANEL)
                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                .inner_margin(Margin::symmetric(16, 5)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let (comp_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                let active_heading = app
                    .snapshot
                    .crew_summaries
                    .get(app.selected_crew_idx)
                    .map(|c| c.heading_deg)
                    .unwrap_or(38.0);
                icons::draw_compass_icon(
                    ui.painter(),
                    comp_rect.center(),
                    7.5,
                    ACCENT_CYAN,
                    active_heading,
                );
                ui.label(
                    RichText::new(format!("DB: {}", app.snapshot.db_path))
                        .font(FontId::monospace(11.0))
                        .color(TEXT_MUTED),
                );
                let host_ips = compact_ip_list(&app.snapshot.lan_local_ips, "127.0.0.1");
                ui.label(
                    RichText::new(format!(
                        "LAN {}  TCP:{}  UDP:{} ({})  CLIENTS:{}  RX:{}",
                        host_ips,
                        app.snapshot.lan_tcp_port,
                        app.snapshot.lan_discovery_port,
                        if app.snapshot.lan_discovery_ready {
                            "DISC ON"
                        } else {
                            "DISC OFF"
                        },
                        app.snapshot.connected_clients,
                        app.snapshot.packets_received
                    ))
                    .font(FontId::monospace(11.0))
                    .color(TEXT_SECONDARY),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "OWLT COUNTDOWN {:02}:{:02} ({:.2} MIN)",
                            rem_mm, rem_ss, app.snapshot.one_way_light_min
                        ))
                        .font(FontId::monospace(11.0))
                        .color(TEXT_MUTED),
                    );
                });
            });
        });

    // 3. LEFT SIDEBAR: CREW ROSTER (3-letter role codes + right-aligned BPM, zero nested boxes, 1px hairline separators)
    egui::Panel::left("hub_crew_sidebar")
        .exact_size(264.0)
        .frame(egui::Frame::NONE.fill(BG_CANVAS).inner_margin(Margin {
            left: 16,
            right: 8,
            top: 8,
            bottom: 12,
        }))
        .show(ui, |ui| {
            telemetry_panel_frame()
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let roster_status = if app.snapshot.alerts.health_danger
                                || app.snapshot.alerts.hazard_danger
                                || app.snapshot.alerts.hub_danger
                            {
                                TelemetryStatus::Critical
                            } else {
                                TelemetryStatus::Nominal
                            };
                            section_header(ui, "CREW ROSTER", roster_status);
                            ui.add_space(6.0);

                            let mut clicked_crew: Option<usize> = None;
                            let crew_count = app.snapshot.crew_summaries.len();
                            for (idx, crew) in app.snapshot.crew_summaries.iter().enumerate() {
                                let selected = app.selected_crew_idx == idx;
                                let alert = crew.alerts.health_danger
                                    || crew.alerts.hazard_danger
                                    || crew.alerts.hub_danger;
                                let dot_col = if alert {
                                    STATUS_CRITICAL
                                } else {
                                    STATUS_NOMINAL
                                };
                                let short_role = role_code(&crew.member.role);

                                let row_w = ui.available_width();
                                let (row_rect, resp) =
                                    ui.allocate_exact_size(Vec2::new(row_w, 38.0), Sense::click());
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }

                                // Zero Nested Box Clutter:
                                // Inactive rows are flat against sidebar; active row gets BG_ELEVATED fill + 3.0px left accent bar
                                if selected || resp.hovered() {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        CornerRadius::same(4),
                                        BG_ELEVATED,
                                    );
                                }
                                if selected {
                                    let bar_rect = Rect::from_min_max(
                                        row_rect.min,
                                        Pos2::new(row_rect.left() + 3.0, row_rect.bottom()),
                                    );
                                    ui.painter().rect_filled(
                                        bar_rect,
                                        CornerRadius::same(2),
                                        ACCENT_CYAN,
                                    );
                                }

                                let inner_rect = row_rect.shrink2(Vec2::new(10.0, 6.0));
                                ui.scope_builder(
                                    egui::UiBuilder::new().max_rect(inner_rect),
                                    |ui| {
                                        ui.horizontal_centered(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            let (dot_r, _) = ui.allocate_exact_size(
                                                Vec2::splat(8.0),
                                                Sense::hover(),
                                            );
                                            ui.painter().circle_filled(
                                                dot_r.center(),
                                                3.0,
                                                dot_col,
                                            );
                                            ui.label(
                                                RichText::new(&crew.member.astronaut_id)
                                                    .font(FontId::monospace(13.0))
                                                    .color(TEXT_PRIMARY),
                                            );
                                            ui.label(
                                                RichText::new(short_role)
                                                    .font(FontId::monospace(11.0))
                                                    .color(TEXT_MUTED),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{:.0} BPM",
                                                            crew.hr_bpm
                                                        ))
                                                        .font(FontId::monospace(13.0))
                                                        .color(if alert {
                                                            STATUS_CRITICAL
                                                        } else {
                                                            TEXT_SECONDARY
                                                        }),
                                                    );
                                                },
                                            );
                                        });
                                    },
                                );

                                // Subtle 1.0px bottom hairline separator between roster rows
                                if idx + 1 < crew_count {
                                    let line_y = row_rect.bottom() + 2.0;
                                    ui.painter().line_segment(
                                        [
                                            Pos2::new(row_rect.left() + 8.0, line_y),
                                            Pos2::new(row_rect.right() - 8.0, line_y),
                                        ],
                                        Stroke::new(1.0, Color32::from_rgb(20, 24, 31)),
                                    );
                                }

                                if resp.clicked() {
                                    clicked_crew = Some(idx);
                                }
                                ui.add_space(4.0);
                            }
                            if let Some(idx) = clicked_crew {
                                app.select_crew(idx);
                            }

                            ui.add_space(10.0);
                            section_header(ui, "MISSION PHASE", TelemetryStatus::Info);
                            ui.add_space(6.0);

                            for (i, phase) in [
                                MissionPhase::Launch,
                                MissionPhase::Orbit,
                                MissionPhase::Eva,
                                MissionPhase::Reentry,
                            ]
                            .iter()
                            .enumerate()
                            {
                                let selected = app.mission_phase == *phase;
                                let right_tag = if selected { "ACTIVE" } else { "" };
                                if ui_components::touch_button(
                                    ui,
                                    ("hub_phase_btn", i),
                                    32.0,
                                    phase.label(),
                                    right_tag,
                                    selected,
                                    CardTheme::INPUT,
                                )
                                .clicked()
                                {
                                    app.set_mission_phase(*phase);
                                }
                                ui.add_space(4.0);
                            }

                            ui.add_space(8.0);
                            let gain_u16 = app.stress_gain.round().clamp(25.0, 175.0) as u16;
                            if let Some(next_val) = ui_components::progress_slider(
                                ui,
                                42.0,
                                "STRESS GAIN",
                                gain_u16,
                                25,
                                175,
                                CardTheme::INPUT,
                            ) {
                                app.stress_gain = next_val as f32;
                            }
                        });
                });
        });

    // 4. CENTRAL PANEL (egui::CentralPanel)
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(BG_CANVAS).inner_margin(Margin {
            left: 8,
            right: 16,
            top: 8,
            bottom: 12,
        }))
        .show(ui, |ui| match app.screen {
            HubScreen::MainMenu => render_main_menu(ui, app, time_sec),
            HubScreen::Module(module) => {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match module {
                        HubModule::CrewVitalsMonitor => {
                            render_crew_vitals_module(ui, app, time_sec)
                        }
                        HubModule::PhaseAndStressControl => {
                            render_phase_and_stress_module(ui, app, time_sec)
                        }
                        HubModule::MedicalAndIncidentLog => {
                            render_medical_and_incident_module(ui, app)
                        }
                        HubModule::FoodCatalogAndSync => {
                            render_food_and_sync_module(ui, app, time_sec)
                        }
                    });
            }
        });
}

/// Integrated `38.0px` top telemetry & navigation bar with Macro Cycle Mode color-coding:
/// - Left: `ARES-1 | SOL 01 | 0.4G | MARS AU | OWLT` in `TEXT_MUTED`
/// - Center: High-visibility color-coded `[ CYCLE VIEW : ... ]` badge (`180x28px`, `2.0px` border, `25%` fill)
/// - Right: Hotspot toggle, LAN link indicator, and `6px` semantic status dot
/// - Bottom Edge: Continuous `2.0px` horizontal peripheral mode strip in `cycle_mode_color(mode)`
fn render_top_telemetry_bar(ui: &mut egui::Ui, app: &mut HubApp) {
    let bar_w = ui.available_width();
    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 38.0), Sense::hover());

    let (cycle_mode, cycle_label) = active_hub_cycle_mode(app.screen);
    let mode_color = cycle_mode_color(cycle_mode);

    let painter = ui.painter();
    painter.rect(
        bar_rect,
        CornerRadius::same(4),
        BG_PANEL,
        Stroke::new(1.0, BORDER_SUBTLE),
        StrokeKind::Inside,
    );

    // Peripheral Mode Strip: continuous 2.0px horizontal accent line along the bottom edge of the top bar
    painter.line_segment(
        [
            Pos2::new(bar_rect.left() + 2.0, bar_rect.bottom() - 1.0),
            Pos2::new(bar_rect.right() - 2.0, bar_rect.bottom() - 1.0),
        ],
        Stroke::new(2.0, mode_color),
    );

    let active_crew = app.snapshot.crew_summaries.get(app.selected_crew_idx);
    let sol = active_crew.map(|c| c.mission_day).unwrap_or(1);
    let gload = active_crew.map(|c| c.g_load).unwrap_or(0.38);
    let cy = bar_rect.center().y - 1.0;
    let mut cur_x = bar_rect.left() + 14.0;
    let font_t4 = FontId::monospace(11.0);

    for (idx, seg) in [
        "ARES-1".to_string(),
        format!("SOL {:02}", sol),
        format!("{:.1}G", gload),
        format!("MARS {:.2} AU", app.snapshot.distance_au),
        format!("OWLT {:.2}M", app.snapshot.one_way_light_min),
    ]
    .iter()
    .enumerate()
    {
        if idx > 0 {
            cur_x += 8.0;
            painter.line_segment(
                [Pos2::new(cur_x, cy - 6.0), Pos2::new(cur_x, cy + 6.0)],
                Stroke::new(1.0, BORDER_SUBTLE),
            );
            cur_x += 8.0;
        }
        let col = if idx == 0 { TEXT_SECONDARY } else { TEXT_MUTED };
        let g = painter.layout_no_wrap(seg.clone(), font_t4.clone(), col);
        painter.galley(Pos2::new(cur_x, cy - g.size().y * 0.5), g.clone(), col);
        cur_x += g.size().x;
    }

    // Center: High-Visibility Color-Coded [ CYCLE VIEW : ... ] badge (180x28px, 2.0px stroke, 25% fill)
    let cycle_rect =
        Rect::from_center_size(Pos2::new(bar_rect.center().x, cy), Vec2::new(180.0, 28.0));
    let cycle_resp = ui.interact(
        cycle_rect,
        ui.make_persistent_id("hub_top_cycle_view_btn"),
        Sense::click(),
    );
    if cycle_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fill_alpha = if cycle_resp.hovered() { 80 } else { 64 };
    let cycle_fill =
        Color32::from_rgba_unmultiplied(mode_color.r(), mode_color.g(), mode_color.b(), fill_alpha);
    ui.painter().rect(
        cycle_rect,
        CornerRadius::same(4),
        cycle_fill,
        Stroke::new(2.0, mode_color),
        StrokeKind::Inside,
    );
    ui.painter().text(
        cycle_rect.center(),
        Align2::CENTER_CENTER,
        cycle_label,
        FontId::monospace(11.0),
        TEXT_PRIMARY,
    );
    if cycle_resp.clicked() {
        app.screen = match app.screen {
            HubScreen::MainMenu => HubScreen::Module(HubModule::CrewVitalsMonitor),
            HubScreen::Module(HubModule::CrewVitalsMonitor) => {
                HubScreen::Module(HubModule::PhaseAndStressControl)
            }
            HubScreen::Module(HubModule::PhaseAndStressControl) => {
                HubScreen::Module(HubModule::MedicalAndIncidentLog)
            }
            HubScreen::Module(HubModule::MedicalAndIncidentLog) => {
                HubScreen::Module(HubModule::FoodCatalogAndSync)
            }
            HubScreen::Module(HubModule::FoodCatalogAndSync) => HubScreen::MainMenu,
        };
    }

    // Right: Hotspot button + LAN status + 6px status dot
    let hs = &app.snapshot.hotspot;
    let hs_lbl = if hs.transitioning {
        "[ HOTSPOT: ... ]"
    } else if hs.active {
        "[ HOTSPOT: ON ]"
    } else {
        "[ HOTSPOT: OFF ]"
    };
    let hs_rect = Rect::from_center_size(
        Pos2::new(bar_rect.right() - 220.0, cy),
        Vec2::new(118.0, 24.0),
    );
    let hs_resp = ui.interact(
        hs_rect,
        ui.make_persistent_id("hub_top_hotspot_btn"),
        Sense::click(),
    );
    if hs_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hs_border = if hs.active {
        STATUS_NOMINAL
    } else if hs_resp.hovered() {
        BORDER_FOCUS
    } else {
        BORDER_SUBTLE
    };
    ui.painter().rect(
        hs_rect,
        CornerRadius::same(4),
        BG_ELEVATED,
        Stroke::new(1.0, hs_border),
        StrokeKind::Inside,
    );
    ui.painter().text(
        hs_rect.center(),
        Align2::CENTER_CENTER,
        hs_lbl,
        FontId::monospace(11.0),
        if hs.active {
            STATUS_NOMINAL
        } else {
            TEXT_SECONDARY
        },
    );
    if hs_resp.clicked() {
        app.toggle_hotspot();
    }

    let sys_danger = app.snapshot.alerts.health_danger
        || app.snapshot.alerts.hazard_danger
        || app.snapshot.alerts.hub_danger;
    let sys_dot_col = if sys_danger {
        STATUS_CRITICAL
    } else if app.snapshot.lan_ready {
        STATUS_NOMINAL
    } else {
        STATUS_WARNING
    };
    let dot_pos = Pos2::new(bar_rect.right() - 14.0, cy);
    ui.painter().circle_filled(dot_pos, 3.0, sys_dot_col);
    let right_txt = if sys_danger {
        "CREW ALERT".to_string()
    } else if app.snapshot.lan_ready {
        format!(
            "LAN :{} ({} ON)",
            app.snapshot.lan_tcp_port, app.snapshot.connected_clients
        )
    } else {
        "LAN OFFLINE".to_string()
    };
    ui.painter().text(
        Pos2::new(dot_pos.x - 8.0, cy),
        Align2::RIGHT_CENTER,
        right_txt,
        FontId::monospace(11.0),
        if sys_danger {
            STATUS_CRITICAL
        } else {
            TEXT_SECONDARY
        },
    );
}

fn module_status(module: HubModule, snap: &HubUiSnapshot) -> TelemetryStatus {
    match module {
        HubModule::CrewVitalsMonitor => {
            if snap.alerts.health_danger || snap.alerts.hub_danger {
                TelemetryStatus::Critical
            } else {
                TelemetryStatus::Nominal
            }
        }
        HubModule::PhaseAndStressControl => {
            if snap.alerts.health_danger || snap.alerts.hazard_danger || snap.alerts.hub_danger {
                TelemetryStatus::Critical
            } else {
                TelemetryStatus::Warning
            }
        }
        HubModule::MedicalAndIncidentLog => {
            if snap.alerts.hazard_danger || snap.unacked_incidents > 0 {
                TelemetryStatus::Critical
            } else {
                TelemetryStatus::Nominal
            }
        }
        HubModule::FoodCatalogAndSync => {
            if snap.alerts.comms_danger {
                TelemetryStatus::Critical
            } else {
                TelemetryStatus::Nominal
            }
        }
    }
}

/// Sleek, flat horizontal navigation tab:
/// - No individual `1.0px` bordered box around inactive tabs.
/// - Active tab has `BG_ELEVATED` fill, a `2.0px` bottom accent bar (`ACCENT_CYAN`), and bright `TEXT_PRIMARY` label.
fn nav_tab_button(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    status: TelemetryStatus,
    min_w: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(min_w, 30.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    if active || resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(4), BG_ELEVATED);
    }
    if active {
        painter.line_segment(
            [
                Pos2::new(rect.left() + 4.0, rect.bottom() - 1.0),
                Pos2::new(rect.right() - 4.0, rect.bottom() - 1.0),
            ],
            Stroke::new(2.0, ACCENT_CYAN),
        );
    }
    painter.text(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(11.0),
        if active { TEXT_PRIMARY } else { TEXT_MUTED },
    );
    painter.circle_filled(
        Pos2::new(rect.right() - 10.0, rect.center().y),
        3.0,
        status.color(),
    );
    resp
}

/// Main `TERMINAL MENU` 2x2 Quadrant Overview:
/// True desktop telemetry density (`44.0px` hero readouts, full-width `ui.columns` sub-metric rows,
/// and bottom-anchored `6.0px` corridor range gauges with min/nominal/max labels).
fn render_main_menu(ui: &mut egui::Ui, app: &mut HubApp, time_sec: f64) {
    let rect = ui.available_rect_before_wrap();
    let active_crew = app.snapshot.crew_summaries.get(app.selected_crew_idx);

    let gap = 8.0;
    let col_w = ((rect.width() - gap) * 0.5).max(160.0);
    let row_h = ((rect.height() - gap) * 0.5).max(140.0);

    let tl_rect = Rect::from_min_size(rect.min, Vec2::new(col_w, row_h));
    let tr_rect = Rect::from_min_size(
        Pos2::new(rect.min.x + col_w + gap, rect.min.y),
        Vec2::new(col_w, row_h),
    );
    let bl_rect = Rect::from_min_size(
        Pos2::new(rect.min.x, rect.min.y + row_h + gap),
        Vec2::new(col_w, row_h),
    );
    let br_rect = Rect::from_min_size(
        Pos2::new(rect.min.x + col_w + gap, rect.min.y + row_h + gap),
        Vec2::new(col_w, row_h),
    );

    // Advance cursor
    ui.allocate_rect(rect, Sense::hover());

    // 1. TOP-LEFT QUADRANT: CREW VITALS MONITOR
    if render_hub_quadrant(ui, tl_rect, "hub_quad_vitals", |ui| {
        let status = module_status(HubModule::CrewVitalsMonitor, &app.snapshot);
        section_header(ui, HubModule::CrewVitalsMonitor.title(), status);
        ui.add_space(10.0);

        let hr_val = active_crew.map(|c| c.hr_bpm).unwrap_or(88.0);
        let hr_str = format!("{:.0}", hr_val);
        ui.horizontal(|ui| {
            let left_w = (ui.available_width() - 56.0).max(100.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 48.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    hero_metric(ui, &hr_str, "BPM", status);
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                draw_module_icon(
                    ui.painter(),
                    HubModule::CrewVitalsMonitor,
                    icon_r.center(),
                    20.0,
                    time_sec,
                    &app.snapshot,
                    app.selected_crew_idx,
                );
            });
        });

        ui.add_space(14.0);
        let crew_id = active_crew
            .map(|c| c.member.astronaut_id.as_str())
            .unwrap_or("AST-01");
        let sbp_str = active_crew
            .map(|c| format!("{:.0} mmHg", c.sbp_mmhg))
            .unwrap_or_else(|| "118 mmHg".to_string());
        let spo2_str = active_crew
            .map(|c| format!("{:.1}%", c.spo2_pct))
            .unwrap_or_else(|| "98.0%".to_string());
        let range_str = active_crew
            .map(|c| format!("{:.0} m", c.hub_distance_m))
            .unwrap_or_else(|| "222 m".to_string());
        sub_metric_grid(
            ui,
            &[
                ("ACTIVE CREW", crew_id),
                ("SYSTOLIC BP", &sbp_str),
                ("SPO2", &spo2_str),
                ("HUB RANGE", &range_str),
            ],
        );

        ui.add_space(12.0);
        let (hr_lo, hr_hi) = calc::phase_hr_corridor(app.mission_phase.label());
        let corr_str = format!("{:.0}-{:.0} BPM", hr_lo, hr_hi);
        let suit_str = active_crew
            .and_then(|c| c.suit_pressure_kpa)
            .map(|p| format!("{:.1} kPa", p))
            .unwrap_or_else(|| "29.6 kPa".to_string());
        let skin_str = active_crew
            .map(|c| format!("{:.1} C", c.skin_temp_c))
            .unwrap_or_else(|| "36.8 C".to_string());
        let lan_str = active_crew
            .map(|c| c.member.lan_status.as_str())
            .unwrap_or("ONLINE");
        sub_metric_grid(
            ui,
            &[
                ("PHASE CORRIDOR", &corr_str),
                ("SUIT PRESS", &suit_str),
                ("SKIN TEMP", &skin_str),
                ("SUIT LINK", lan_str),
            ],
        );

        let span = (hr_hi - hr_lo).max(1.0) as f32;
        let wing = span * 0.35;
        let full_lo = (hr_lo as f32 - wing).max(20.0);
        let full_hi = hr_hi as f32 + wing;
        let full_span = (full_hi - full_lo).max(1.0);
        let safe_start = ((hr_lo as f32 - full_lo) / full_span).clamp(0.0, 1.0);
        let safe_end = ((hr_hi as f32 - full_lo) / full_span).clamp(safe_start, 1.0);
        let hr_norm = ((hr_val as f32 - full_lo) / full_span).clamp(0.0, 1.0);
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            labeled_telemetry_range_bar(
                ui,
                hr_norm,
                safe_start..=safe_end,
                status,
                &format!("{:.0} BPM", full_lo),
                &format!("CORRIDOR {:.0}-{:.0} BPM", hr_lo, hr_hi),
                &format!("{:.0} BPM", full_hi),
            );
        });
    }) {
        app.screen = HubScreen::Module(HubModule::CrewVitalsMonitor);
    }

    // 2. TOP-RIGHT QUADRANT: PHASE & STRESS CONTROL
    if render_hub_quadrant(ui, tr_rect, "hub_quad_stress", |ui| {
        let status = module_status(HubModule::PhaseAndStressControl, &app.snapshot);
        section_header(ui, HubModule::PhaseAndStressControl.title(), status);
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            let left_w = (ui.available_width() - 56.0).max(100.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 48.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    hero_metric(
                        ui,
                        app.mission_phase.label(),
                        &format!("{:.0}% GAIN", app.stress_gain),
                        status,
                    );
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                draw_module_icon(
                    ui.painter(),
                    HubModule::PhaseAndStressControl,
                    icon_r.center(),
                    20.0,
                    time_sec,
                    &app.snapshot,
                    app.selected_crew_idx,
                );
            });
        });

        ui.add_space(14.0);
        let sans_str = active_crew.map(|c| c.sans_risk.as_str()).unwrap_or("LOW");
        let si_str = active_crew
            .map(|c| format!("{:.2}", c.shock_index))
            .unwrap_or_else(|| "0.72".to_string());
        let scope_str = if app.apply_phase_to_all {
            "ALL CREW"
        } else {
            "SELECTED"
        };
        let anom_str = active_crew
            .and_then(|c| c.active_anomaly)
            .map(|a| a.label())
            .unwrap_or("NOMINAL");
        sub_metric_grid(
            ui,
            &[
                ("SANS RISK", sans_str),
                ("SHOCK IDX", &si_str),
                ("SCOPE", scope_str),
                ("ANOMALY", anom_str),
            ],
        );

        ui.add_space(12.0);
        let rad_str = active_crew
            .map(|c| format!("{:.2} uSv/h", c.radiation_usv_hr))
            .unwrap_or_else(|| "0.42 uSv/h".to_string());
        let n2_str = active_crew
            .and_then(|c| c.blood_n2_idx)
            .map(|n| format!("{:.2}", n))
            .unwrap_or_else(|| "1.08".to_string());
        let gload_str = active_crew
            .map(|c| format!("{:.2} G", c.g_load))
            .unwrap_or_else(|| "0.38 G".to_string());
        let ortho_str = active_crew
            .map(|c| c.orthostatic_risk.as_str())
            .unwrap_or("LOW");
        sub_metric_grid(
            ui,
            &[
                ("RAD DOSIMETRY", &rad_str),
                ("N2 R-INDEX", &n2_str),
                ("G-LOAD", &gload_str),
                ("ORTHO RISK", ortho_str),
            ],
        );

        let gain_norm = ((app.stress_gain - 25.0) / 150.0).clamp(0.0, 1.0);
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            labeled_telemetry_range_bar(
                ui,
                gain_norm,
                0.0..=0.65,
                status,
                "25%",
                "NOMINAL 25-120%",
                "175%",
            );
        });
    }) {
        app.screen = HubScreen::Module(HubModule::PhaseAndStressControl);
    }

    // 3. BOTTOM-LEFT QUADRANT: MEDICAL & INCIDENT LOG
    if render_hub_quadrant(ui, bl_rect, "hub_quad_medical", |ui| {
        let status = module_status(HubModule::MedicalAndIncidentLog, &app.snapshot);
        section_header(ui, HubModule::MedicalAndIncidentLog.title(), status);
        ui.add_space(10.0);

        let inc_hero = if app.snapshot.unacked_incidents > 0 {
            format!("{} OPEN", app.snapshot.unacked_incidents)
        } else {
            "SAFE".to_string()
        };
        ui.horizontal(|ui| {
            let left_w = (ui.available_width() - 56.0).max(100.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 48.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    hero_metric(ui, &inc_hero, "INCIDENTS", status);
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                draw_module_icon(
                    ui.painter(),
                    HubModule::MedicalAndIncidentLog,
                    icon_r.center(),
                    20.0,
                    time_sec,
                    &app.snapshot,
                    app.selected_crew_idx,
                );
            });
        });

        ui.add_space(14.0);
        let total_inc_str = format!("{}", app.snapshot.surgeon_incidents.len());
        let lab_str = format!("{} reports", app.snapshot.lab_reports.len());
        let sleep_str = format!("{} rows", app.snapshot.sleep_summaries.len());
        let co2_str = active_crew
            .map(|c| format!("{:.0} ppm", c.cabin_co2_ppm))
            .unwrap_or_else(|| "1150 ppm".to_string());
        sub_metric_grid(
            ui,
            &[
                ("TOTAL LOGS", &total_inc_str),
                ("LAB REPORTS", &lab_str),
                ("ACTIGRAPHY", &sleep_str),
                ("CABIN CO2", &co2_str),
            ],
        );

        ui.add_space(12.0);
        let o2_str = active_crew
            .and_then(|c| c.cabin_o2_pct)
            .map(|o| format!("{:.1}%", o))
            .unwrap_or_else(|| "20.9%".to_string());
        let cab_p_str = active_crew
            .and_then(|c| c.cabin_pressure_kpa)
            .map(|p| format!("{:.1} kPa", p))
            .unwrap_or_else(|| "101.3 kPa".to_string());
        let research_str = format!("{} rows", app.snapshot.research_labs.len());
        let sans_hist_str = format!("{} sols", app.snapshot.sans_history.len());
        sub_metric_grid(
            ui,
            &[
                ("CABIN O2", &o2_str),
                ("CABIN PRESS", &cab_p_str),
                ("NASA OSD", &research_str),
                ("SANS SOLS", &sans_hist_str),
            ],
        );

        let co2_val = active_crew
            .map(|c| c.cabin_co2_ppm as f32)
            .unwrap_or(1150.0);
        let co2_norm = (co2_val / 4000.0).clamp(0.0, 1.0);
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            labeled_telemetry_range_bar(
                ui,
                co2_norm,
                0.0..=0.75,
                status,
                "400 PPM",
                "LIMIT <= 3000 PPM",
                "4000 PPM",
            );
        });
    }) {
        app.screen = HubScreen::Module(HubModule::MedicalAndIncidentLog);
    }

    // 4. BOTTOM-RIGHT QUADRANT: FOOD CATALOG & SYNC
    if render_hub_quadrant(ui, br_rect, "hub_quad_food_sync", |ui| {
        let status = module_status(HubModule::FoodCatalogAndSync, &app.snapshot);
        section_header(ui, HubModule::FoodCatalogAndSync.title(), status);
        ui.add_space(10.0);

        let sync_hero = if app.snapshot.lan_ready {
            "ONLINE"
        } else {
            "SEARCHING"
        };
        ui.horizontal(|ui| {
            let left_w = (ui.available_width() - 56.0).max(100.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 48.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    hero_metric(
                        ui,
                        sync_hero,
                        &format!("{} CLIENTS", app.snapshot.connected_clients),
                        status,
                    );
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                draw_module_icon(
                    ui.painter(),
                    HubModule::FoodCatalogAndSync,
                    icon_r.center(),
                    20.0,
                    time_sec,
                    &app.snapshot,
                    app.selected_crew_idx,
                );
            });
        });

        ui.add_space(14.0);
        let cat_str = format!("{} items", app.snapshot.food_catalog.len());
        let inp_str = format!("{} logs", app.snapshot.crew_inputs.len());
        let rx_str = format!("{} pkts", app.snapshot.packets_received);
        let eph_au_str = format!("{:.2} AU", app.snapshot.distance_au);
        sub_metric_grid(
            ui,
            &[
                ("ISS CATALOG", &cat_str),
                ("CREW LOGS", &inp_str),
                ("RX PACKETS", &rx_str),
                ("MARS DIST", &eph_au_str),
            ],
        );

        ui.add_space(12.0);
        let host_ip = compact_ip_list(&app.snapshot.lan_local_ips, "127.0.0.1");
        let owlt_str = format!("{:.2} min", app.snapshot.one_way_light_min);
        let hs_state = if app.snapshot.hotspot.active {
            "ACTIVE"
        } else {
            "STANDBY"
        };
        let last_sync = compact_sync_frame(&app.snapshot.last_packet_info);
        sub_metric_grid(
            ui,
            &[
                ("HOST LAN IP", &host_ip),
                ("OWLT DELAY", &owlt_str),
                ("HOTSPOT AP", hs_state),
                ("LAST FRAME", &last_sync),
            ],
        );

        let client_norm = (app.snapshot.connected_clients as f32 / 6.0).clamp(0.0, 1.0);
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            labeled_telemetry_range_bar(
                ui,
                client_norm,
                0.15..=1.0,
                status,
                "0 SUITS",
                "ROSTER CAP 6 SUITS",
                "6 SUITS",
            );
        });
    }) {
        app.screen = HubScreen::Module(HubModule::FoodCatalogAndSync);
    }
}

fn render_hub_quadrant(
    ui: &mut egui::Ui,
    rect: Rect,
    id_source: &'static str,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> bool {
    let resp = ui.interact(rect, ui.make_persistent_id(id_source), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let mut frame = telemetry_panel_frame();
    if resp.hovered() {
        frame = frame.stroke(Stroke::new(1.0, BORDER_FOCUS));
    }

    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        frame.show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            add_contents(ui);
        });
    });

    resp.clicked()
}

fn draw_module_icon(
    painter: &egui::Painter,
    module: HubModule,
    center: Pos2,
    radius: f32,
    time_sec: f64,
    snap: &HubUiSnapshot,
    selected_idx: usize,
) {
    match module {
        HubModule::CrewVitalsMonitor => {
            let bpm = snap
                .crew_summaries
                .get(selected_idx)
                .map(|c| c.hr_bpm.round().clamp(30.0, 240.0) as u16)
                .unwrap_or(88);
            let color = if snap.alerts.health_danger {
                STATUS_CRITICAL
            } else {
                TEXT_SECONDARY
            };
            icons::draw_heart_icon(painter, center, radius, color, bpm, time_sec, true);
        }
        HubModule::PhaseAndStressControl => {
            icons::draw_shield_icon(painter, center, radius, TEXT_SECONDARY);
        }
        HubModule::MedicalAndIncidentLog => {
            let color = if snap.alerts.hazard_danger || snap.unacked_incidents > 0 {
                STATUS_CRITICAL
            } else {
                TEXT_SECONDARY
            };
            icons::draw_hazard_icon(painter, center, radius, color);
        }
        HubModule::FoodCatalogAndSync => {
            icons::draw_nutrition_crate_icon(painter, center, radius, TEXT_SECONDARY);
        }
    }
}

/// Slim module header bar for detail views (redundant `[ RETURN TO TERMINAL MENU ]` button removed
/// because the flat top tab bar is persistently clickable directly above).
fn render_module_header_bar(ui: &mut egui::Ui, app: &mut HubApp, module: HubModule, time_sec: f64) {
    let status = module_status(module, &app.snapshot);
    telemetry_panel_frame()
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                draw_module_icon(
                    ui.painter(),
                    module,
                    icon_rect.center(),
                    12.0,
                    time_sec,
                    &app.snapshot,
                    app.selected_crew_idx,
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(module.title())
                        .font(FontId::proportional(14.0))
                        .color(TEXT_PRIMARY),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter()
                        .circle_filled(dot_r.center(), 3.0, status.color());
                    ui.add_space(6.0);
                    let status_lbl = match status {
                        TelemetryStatus::Critical => "CRITICAL ALERT",
                        TelemetryStatus::Warning => "CAUTION",
                        TelemetryStatus::Nominal | TelemetryStatus::Info => "NOMINAL",
                    };
                    ui.label(
                        RichText::new(status_lbl)
                            .font(FontId::monospace(11.0))
                            .color(status.color()),
                    );
                });
            });
        });
}

fn suit_zones_for_crew(crew: &CrewSummarySnapshot) -> [Color32; 5] {
    let helmet = if crew.spo2_pct < 92.0 || crew.tissue_o2_pct.is_some_and(|t| t < 85.0) {
        STATUS_CRITICAL
    } else {
        STATUS_NOMINAL
    };
    let torso = if crew.alerts.health_danger {
        STATUS_CRITICAL
    } else {
        STATUS_NOMINAL
    };
    let scrubber = if crew.cabin_co2_ppm > 3000.0 {
        STATUS_CRITICAL
    } else {
        STATUS_NOMINAL
    };
    let gloves = if crew
        .suit_pressure_kpa
        .is_some_and(|p| p < 25.0 && crew.member.active_phase_code == "EVA")
    {
        STATUS_CRITICAL
    } else {
        TEXT_SECONDARY
    };
    let shield = if crew.radiation_usv_hr > 50.0 {
        STATUS_CRITICAL
    } else {
        STATUS_NOMINAL
    };
    [helmet, torso, scrubber, gloves, shield]
}

// ============================================================================
// MODULE 1: CREW VITALS MONITOR
// ============================================================================
fn render_crew_vitals_module(ui: &mut egui::Ui, app: &mut HubApp, time_sec: f64) {
    render_module_header_bar(ui, app, HubModule::CrewVitalsMonitor, time_sec);
    ui.add_space(8.0);

    let Some(crew) = app
        .snapshot
        .crew_summaries
        .get(app.selected_crew_idx)
        .cloned()
    else {
        return;
    };

    let crew_status =
        if crew.alerts.health_danger || crew.alerts.hazard_danger || crew.alerts.hub_danger {
            TelemetryStatus::Critical
        } else {
            TelemetryStatus::Nominal
        };

    // Deep-dive selected crew bio-profile + compact 48x48px suit schematic + compass + HR corridor
    telemetry_panel_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        section_header(
            ui,
            &format!("{} // {}", crew.member.astronaut_id, crew.member.full_name),
            crew_status,
        );
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            let left_w = (ui.available_width() - 120.0).max(200.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 48.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    hero_metric(ui, &format!("{:.0}", crew.hr_bpm), "BPM", crew_status);
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui_components::suit_schematic(ui, 48.0, suit_zones_for_crew(&crew));
                ui.add_space(12.0);
                ui_components::compass_dial(
                    ui,
                    48.0,
                    crew.heading_deg,
                    crew.target_deg,
                    if crew.alerts.hub_danger {
                        STATUS_CRITICAL
                    } else {
                        ACCENT_CYAN
                    },
                );
            });
        });

        ui.add_space(6.0);
        let weight_str = format!(
            "{:.1} kg / {:.0} cm",
            crew.member.weight, crew.member.height
        );
        let age_sex_str = format!("{}y / {}", crew.member.age, crew.member.sex);
        let sleep_t_str = format!("{} min", crew.member.sleep_target_min);
        let seq_str = format!("#{}", crew.edge_seq_id);
        sub_metric_grid(
            ui,
            &[
                ("ROLE", &crew.member.role),
                ("PHASE", &crew.member.active_phase_code),
                ("LAN STATUS", &crew.member.lan_status),
                ("ANTHROPOMETRY", &weight_str),
                ("AGE / SEX", &age_sex_str),
                ("SLEEP TARGET", &sleep_t_str),
                ("EDGE SEQ", &seq_str),
            ],
        );

        ui.add_space(6.0);
        let (lo, hi) = calc::phase_hr_corridor(&crew.member.active_phase_code);
        ui_components::corridor_bar(
            ui,
            ui.available_width(),
            crew.hr_bpm as f32,
            lo as f32,
            hi as f32,
            crew_status.color(),
        );
    });

    ui.add_space(8.0);

    let kcal_sec = calc::calc_kcal_per_sec(
        crew.hr_bpm,
        crew.member.weight,
        crew.member.age as i32,
        &crew.member.sex,
    );
    let sweat_sec = calc::calc_sweat_ml_per_sec(kcal_sec * 60.0, crew.skin_temp_c);
    let (hr_lo, hr_hi) = calc::phase_hr_corridor(&crew.member.active_phase_code);
    let card_h = 72.0;

    // Row 1: Primary Cardiorespiratory & Decompression
    ui.columns(4, |c| {
        let hr_bad = crew.hr_bpm < hr_lo || crew.hr_bpm > hr_hi;
        ui_components::stat_card(
            &mut c[0],
            card_h,
            "HEART RATE & RESP",
            &format!("{:.0} BPM / {:.0} BRPM", crew.hr_bpm, crew.resp_brpm),
            if hr_bad {
                STATUS_CRITICAL
            } else {
                TEXT_PRIMARY
            },
            &format!("CORRIDOR {:.0}-{:.0} BPM", hr_lo, hr_hi),
            CardTheme::HEALTH,
        );

        let si_bad = crew.shock_index > 0.90;
        ui_components::stat_card(
            &mut c[1],
            card_h,
            "SYSTOLIC BP & SHOCK IDX",
            &format!("{:.0} MMHG / SI {:.2}", crew.sbp_mmhg, crew.shock_index),
            if si_bad {
                STATUS_CRITICAL
            } else {
                TEXT_PRIMARY
            },
            &format!("ORTHO RISK: {}", crew.orthostatic_risk),
            CardTheme::HEALTH,
        );

        let o2_bad = crew.spo2_pct < 92.0 || crew.tissue_o2_pct.is_some_and(|t| t < 85.0);
        ui_components::stat_card(
            &mut c[2],
            card_h,
            "SPO2 & TISSUE O2",
            &format!(
                "{:.1}% / {:.1}%",
                crew.spo2_pct,
                crew.tissue_o2_pct.unwrap_or(93.5)
            ),
            if o2_bad {
                STATUS_CRITICAL
            } else {
                TEXT_PRIMARY
            },
            "MIN SPO2 92% / TIS 85%",
            CardTheme::HEALTH,
        );

        let n2_val = crew.blood_n2_idx.unwrap_or(1.08);
        let n2_bad = n2_val > 1.50;
        ui_components::stat_card(
            &mut c[3],
            card_h,
            "BLOOD N2 R-VALUE & SANS",
            &format!("R={:.2} / {}", n2_val, crew.sans_risk),
            if n2_bad {
                STATUS_CRITICAL
            } else {
                TEXT_PRIMARY
            },
            &format!(
                "NA {:.0}MG / {:.0} KCAL",
                crew.daily_nutrition.sodium_mg_total, crew.daily_nutrition.kcal_total
            ),
            CardTheme::HEALTH,
        );
    });

    ui.add_space(8.0);

    // Row 2: Cabin Environment & Radiation
    ui.columns(4, |c| {
        let rad_bad = crew.radiation_usv_hr > 50.0;
        ui_components::stat_card(
            &mut c[0],
            card_h,
            "RADIATION DOSIMETRY",
            &format!("{:.2} uSv/h", crew.radiation_usv_hr),
            if rad_bad {
                STATUS_CRITICAL
            } else {
                TEXT_PRIMARY
            },
            "CEILING < 50.0 uSv/h",
            CardTheme::HAZARD,
        );

        let co2_bad = crew.cabin_co2_ppm > 3000.0 || crew.cabin_o2_pct.is_some_and(|o| o < 19.5);
        ui_components::stat_card(
            &mut c[1],
            card_h,
            "CABIN CO2 & O2",
            &format!(
                "{:.0} PPM / {:.1}%",
                crew.cabin_co2_ppm,
                crew.cabin_o2_pct.unwrap_or(20.9)
            ),
            if co2_bad {
                STATUS_CRITICAL
            } else {
                TEXT_PRIMARY
            },
            "CO2 < 3000 / O2 >= 19.5%",
            CardTheme::HUB,
        );

        ui_components::stat_card(
            &mut c[2],
            card_h,
            "CABIN TEMP & HUMIDITY",
            &format!(
                "{:.1} C / {:.0}% RH",
                crew.cabin_temp_c.unwrap_or(21.5),
                crew.cabin_humidity_pct.unwrap_or(44.0)
            ),
            TEXT_PRIMARY,
            "SHIRTSLEEVE NOMINAL",
            CardTheme::HUB,
        );

        ui_components::stat_card(
            &mut c[3],
            card_h,
            "CABIN PRESS & MOTION",
            &format!(
                "{:.1} KPA / {:.2} IDX",
                crew.cabin_pressure_kpa.unwrap_or(101.3),
                crew.cabin_motion_idx
            ),
            TEXT_PRIMARY,
            &format!("DAY {} TELEMETRY", crew.mission_day),
            CardTheme::HUB,
        );
    });

    ui.add_space(8.0);

    // Row 3: Suit, Kinematics & Metabolic Output
    ui.columns(4, |c| {
        let suit_p = crew.suit_pressure_kpa.unwrap_or(29.6);
        let suit_bad = crew.member.active_phase_code == "EVA" && suit_p < 25.0;
        ui_components::stat_card(
            &mut c[0],
            card_h,
            "SUIT PRESS & HUMIDITY",
            &format!(
                "{:.1} KPA / {:.0}%",
                suit_p,
                crew.suit_humidity_pct.unwrap_or(38.0)
            ),
            if suit_bad {
                STATUS_CRITICAL
            } else {
                TEXT_PRIMARY
            },
            &format!("EVA ELAPSED: {}S", crew.eva_elapsed_sec),
            CardTheme::HEALTH,
        );

        ui_components::stat_card(
            &mut c[1],
            card_h,
            "G-LOAD & IMU ACTIVITY",
            &format!("{:.2} G / {:.2} IMU", crew.g_load, crew.imu_activity_idx),
            TEXT_PRIMARY,
            &format!("SKIN TEMP: {:.1} C", crew.skin_temp_c),
            CardTheme::HEALTH,
        );

        ui_components::stat_card(
            &mut c[2],
            card_h,
            "METABOLIC & SWEAT LOSS",
            &format!("{:.3} KCAL/S / {:.3} ML/S", kcal_sec, sweat_sec),
            TEXT_PRIMARY,
            &format!(
                "{:.0} KCAL/HR / {:.0} ML/HR",
                kcal_sec * 3600.0,
                sweat_sec * 3600.0
            ),
            CardTheme::HEALTH,
        );

        let range_bad = crew.alerts.hub_danger;
        ui_components::stat_card(
            &mut c[3],
            card_h,
            "HUB RANGE & BEARING",
            &format!(
                "{:.0} M / {:03.0} DEG",
                crew.hub_distance_m, crew.heading_deg
            ),
            if range_bad {
                STATUS_CRITICAL
            } else {
                TEXT_PRIMARY
            },
            "SAFE RADIUS <= 1500 M",
            CardTheme::HUB,
        );
    });

    ui.add_space(8.0);

    // Full-Roster Side-by-Side Comparison Grid (Zero nested cell borders)
    telemetry_panel_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        section_header(ui, "FULL CREW ROSTER TELEMETRY COMPARISON", crew_status);
        ui.add_space(8.0);

        egui::Grid::new("roster_comparison_grid")
            .striped(true)
            .spacing(Vec2::new(12.0, 6.0))
            .show(ui, |ui| {
                for hdr in [
                    "CREW ID",
                    "CALLSIGN / ROLE",
                    "PHASE",
                    "HR (BPM)",
                    "SBP",
                    "SPO2 / TIS",
                    "N2 R-VAL",
                    "SHOCK / ORTHO",
                    "SANS",
                    "NA / KCAL",
                    "CO2 (PPM)",
                    "RAD (uSv/h)",
                    "SUIT KPA",
                    "RANGE (M)",
                    "STATUS",
                ] {
                    ui.label(
                        RichText::new(hdr)
                            .font(FontId::proportional(10.0))
                            .color(TEXT_MUTED),
                    );
                }
                ui.end_row();

                for (idx, cr) in app.snapshot.crew_summaries.iter().enumerate() {
                    let row_alert =
                        cr.alerts.health_danger || cr.alerts.hazard_danger || cr.alerts.hub_danger;
                    let col = if row_alert {
                        STATUS_CRITICAL
                    } else {
                        TEXT_PRIMARY
                    };
                    let selected = idx == app.selected_crew_idx;

                    let select_btn = egui::Button::new(
                        RichText::new(&cr.member.astronaut_id)
                            .font(FontId::monospace(12.0))
                            .color(if selected { ACCENT_CYAN } else { col }),
                    )
                    .fill(if selected {
                        BG_ELEVATED
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::NONE);
                    if ui.add(select_btn).clicked() {
                        app.selected_crew_idx = idx;
                    }

                    ui.label(
                        RichText::new(format!(
                            "{} ({})",
                            cr.member.full_name,
                            role_code(&cr.member.role)
                        ))
                        .font(FontId::proportional(12.0))
                        .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(&cr.member.active_phase_code)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.0}", cr.hr_bpm))
                            .font(FontId::monospace(12.0))
                            .color(col),
                    );
                    ui.label(
                        RichText::new(format!("{:.0}", cr.sbp_mmhg))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{:.1}% / {:.1}%",
                            cr.spo2_pct,
                            cr.tissue_o2_pct.unwrap_or(93.5)
                        ))
                        .font(FontId::monospace(12.0))
                        .color(col),
                    );
                    ui.label(
                        RichText::new(format!("{:.2}", cr.blood_n2_idx.unwrap_or(1.08)))
                            .font(FontId::monospace(12.0))
                            .color(col),
                    );
                    ui.label(
                        RichText::new(format!("{:.2} ({})", cr.shock_index, cr.orthostatic_risk))
                            .font(FontId::monospace(12.0))
                            .color(col),
                    );
                    ui.label(
                        RichText::new(&cr.sans_risk)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{:.0} / {:.0}",
                            cr.daily_nutrition.sodium_mg_total, cr.daily_nutrition.kcal_total
                        ))
                        .font(FontId::monospace(12.0))
                        .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.0}", cr.cabin_co2_ppm))
                            .font(FontId::monospace(12.0))
                            .color(col),
                    );
                    ui.label(
                        RichText::new(format!("{:.2}", cr.radiation_usv_hr))
                            .font(FontId::monospace(12.0))
                            .color(col),
                    );
                    ui.label(
                        RichText::new(format!("{:.1}", cr.suit_pressure_kpa.unwrap_or(29.6)))
                            .font(FontId::monospace(12.0))
                            .color(col),
                    );
                    ui.label(
                        RichText::new(format!("{:.0}", cr.hub_distance_m))
                            .font(FontId::monospace(12.0))
                            .color(col),
                    );
                    ui_components::status_badge(
                        ui,
                        if row_alert {
                            StatusLevel::Critical
                        } else {
                            StatusLevel::Nominal
                        },
                        if row_alert { "ALERT" } else { "NOMINAL" },
                    );
                    ui.end_row();
                }
            });
    });
}

// ============================================================================
// MODULE 2: PHASE & STRESS CONTROL
// ============================================================================
fn render_phase_and_stress_module(ui: &mut egui::Ui, app: &mut HubApp, time_sec: f64) {
    render_module_header_bar(ui, app, HubModule::PhaseAndStressControl, time_sec);
    ui.add_space(8.0);

    let any_alert = app.snapshot.alerts.health_danger
        || app.snapshot.alerts.hazard_danger
        || app.snapshot.alerts.hub_danger;
    let status = if any_alert {
        TelemetryStatus::Critical
    } else {
        TelemetryStatus::Nominal
    };

    telemetry_panel_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        section_header(ui, "FLIGHT PHASE & SCOPE CONFIGURATION", status);
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            let scope_label = if app.apply_phase_to_all {
                "[ TARGET SCOPE: ALL CREW ROSTER ]"
            } else {
                "[ TARGET SCOPE: SELECTED CREW ONLY ]"
            };
            let scope_btn = egui::Button::new(
                RichText::new(scope_label)
                    .font(FontId::monospace(11.0))
                    .color(TEXT_PRIMARY),
            )
            .min_size(Vec2::new(260.0, 28.0))
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0, BORDER_FOCUS))
            .corner_radius(CornerRadius::same(4));
            if ui.add(scope_btn).clicked() {
                app.apply_phase_to_all = !app.apply_phase_to_all;
            }
        });

        ui.add_space(8.0);
        ui.columns(4, |c| {
            for (i, phase) in [
                MissionPhase::Launch,
                MissionPhase::Orbit,
                MissionPhase::Eva,
                MissionPhase::Reentry,
            ]
            .iter()
            .enumerate()
            {
                let selected = app.mission_phase == *phase;
                let (lo, hi) = calc::phase_hr_corridor(phase.label());
                let tag = format!("{:.0}-{:.0} BPM", lo, hi);
                if ui_components::touch_button(
                    &mut c[i],
                    ("stress_mod_phase", i),
                    38.0,
                    phase.label(),
                    &tag,
                    selected,
                    CardTheme::INPUT,
                )
                .clicked()
                {
                    app.set_mission_phase(*phase);
                }
            }
        });

        ui.add_space(8.0);
        let gain_u16 = app.stress_gain.round().clamp(25.0, 175.0) as u16;
        if let Some(next_val) = ui_components::progress_slider(
            ui,
            44.0,
            "STRESS GAIN SCALER",
            gain_u16,
            25,
            175,
            CardTheme::INPUT,
        ) {
            app.stress_gain = next_val as f32;
        }
    });

    ui.add_space(8.0);

    // Anomaly Injection Matrix
    telemetry_panel_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        section_header(
            ui,
            "PHYSIOLOGICAL & ENVIRONMENTAL ANOMALY INJECTION",
            status,
        );
        ui.add_space(8.0);

        let scenarios = [
            StressScenario::TachycardiaSpike,
            StressScenario::HypoxiaDrop,
            StressScenario::SolarParticleRadiationSpike,
            StressScenario::CabinCo2ScrubbingFailure,
            StressScenario::SuitDecompressionN2Breach,
            StressScenario::HubRangeExcursion,
        ];

        let active_anom = app
            .snapshot
            .crew_summaries
            .get(app.selected_crew_idx)
            .and_then(|c| c.active_anomaly);

        ui.columns(2, |cols| {
            for (idx, scenario) in scenarios.iter().enumerate() {
                let col_ui = &mut cols[idx % 2];
                let is_active = active_anom == Some(*scenario);
                let right_tag = if is_active { "ACTIVE BREACH" } else { "INJECT" };
                if ui_components::touch_button(
                    col_ui,
                    ("inject_scenario_btn", idx),
                    38.0,
                    scenario.label(),
                    right_tag,
                    is_active,
                    CardTheme::INPUT,
                )
                .clicked()
                {
                    app.inject_stress_scenario(*scenario);
                }
                col_ui.add_space(6.0);
            }
        });

        ui.add_space(4.0);
        ui.columns(2, |cols| {
            if ui_components::touch_button(
                &mut cols[0],
                "reset_nominal_btn",
                40.0,
                "RESET TO NOMINAL DB TELEMETRY",
                "RESTORE SQLITE",
                false,
                CardTheme::HEALTH,
            )
            .clicked()
            {
                app.reset_to_nominal_telemetry();
            }

            if ui_components::touch_button(
                &mut cols[1],
                "log_incident_from_stress_btn",
                40.0,
                "LOG SURGEON INCIDENT FROM ACTIVE TELEMETRY",
                &format!("UNACKED: {}", app.snapshot.unacked_incidents),
                any_alert,
                CardTheme::INPUT,
            )
            .clicked()
            {
                app.log_active_alert_incident();
            }
        });
    });

    ui.add_space(8.0);

    // Live Safety Evaluation Readout Table
    telemetry_panel_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        section_header(
            ui,
            "REAL-TIME SAFETY EVALUATION & DERIVED RISK MATRIX",
            status,
        );
        ui.add_space(8.0);

        egui::Grid::new("safety_eval_matrix_grid")
            .striped(true)
            .spacing(Vec2::new(16.0, 6.0))
            .show(ui, |ui| {
                for hdr in [
                    "CREW",
                    "PHASE",
                    "ACTIVE ANOMALY",
                    "HR / CORRIDOR",
                    "SHOCK IDX",
                    "ORTHO RISK",
                    "SANS RISK",
                    "N2 R-VAL",
                    "HEALTH GATE",
                    "HAZARD GATE",
                    "RANGE GATE",
                ] {
                    ui.label(
                        RichText::new(hdr)
                            .font(FontId::proportional(10.0))
                            .color(TEXT_MUTED),
                    );
                }
                ui.end_row();

                for crew in &app.snapshot.crew_summaries {
                    let (lo, hi) = calc::phase_hr_corridor(&crew.member.active_phase_code);
                    let row_danger = crew.alerts.health_danger
                        || crew.alerts.hazard_danger
                        || crew.alerts.hub_danger;
                    let text_col = if row_danger {
                        STATUS_CRITICAL
                    } else {
                        TEXT_PRIMARY
                    };

                    ui.label(
                        RichText::new(&crew.member.astronaut_id)
                            .font(FontId::monospace(12.0))
                            .color(text_col),
                    );
                    ui.label(
                        RichText::new(&crew.member.active_phase_code)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(
                            crew.active_anomaly
                                .map(|a| a.label())
                                .unwrap_or("NOMINAL BASELINE"),
                        )
                        .font(FontId::monospace(12.0))
                        .color(text_col),
                    );
                    ui.label(
                        RichText::new(format!("{:.0} ({:.0}-{:.0})", crew.hr_bpm, lo, hi))
                            .font(FontId::monospace(12.0))
                            .color(text_col),
                    );
                    ui.label(
                        RichText::new(format!("{:.2}", crew.shock_index))
                            .font(FontId::monospace(12.0))
                            .color(text_col),
                    );
                    ui.label(
                        RichText::new(&crew.orthostatic_risk)
                            .font(FontId::monospace(12.0))
                            .color(text_col),
                    );
                    ui.label(
                        RichText::new(&crew.sans_risk)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.2}", crew.blood_n2_idx.unwrap_or(1.08)))
                            .font(FontId::monospace(12.0))
                            .color(text_col),
                    );
                    ui.label(
                        RichText::new(if crew.alerts.health_danger {
                            "BREACH"
                        } else {
                            "PASS"
                        })
                        .font(FontId::monospace(12.0))
                        .color(if crew.alerts.health_danger {
                            STATUS_CRITICAL
                        } else {
                            STATUS_NOMINAL
                        }),
                    );
                    ui.label(
                        RichText::new(if crew.alerts.hazard_danger {
                            "BREACH"
                        } else {
                            "PASS"
                        })
                        .font(FontId::monospace(12.0))
                        .color(if crew.alerts.hazard_danger {
                            STATUS_CRITICAL
                        } else {
                            STATUS_NOMINAL
                        }),
                    );
                    ui.label(
                        RichText::new(if crew.alerts.hub_danger {
                            "EXCURSION"
                        } else {
                            "IN RANGE"
                        })
                        .font(FontId::monospace(12.0))
                        .color(if crew.alerts.hub_danger {
                            STATUS_CRITICAL
                        } else {
                            STATUS_NOMINAL
                        }),
                    );
                    ui.end_row();
                }
            });
    });
}

// ============================================================================
// MODULE 3: MEDICAL & INCIDENT LOG
// ============================================================================
fn render_medical_and_incident_module(ui: &mut egui::Ui, app: &mut HubApp) {
    let time_sec = ui.input(|i| i.time);
    render_module_header_bar(ui, app, HubModule::MedicalAndIncidentLog, time_sec);
    ui.add_space(8.0);

    let inc_status = if app.snapshot.unacked_incidents > 0 {
        TelemetryStatus::Critical
    } else {
        TelemetryStatus::Nominal
    };
    let mut toggle_action: Option<(i64, bool)> = None;
    let mut log_new_incident = false;

    telemetry_panel_frame().show(ui, |ui| {
        let avail_w = ui.available_width();
        ui.set_min_width(avail_w);
        section_header(
            ui,
            &format!(
                "FLIGHT SURGEON INCIDENT LOG (UNACKNOWLEDGED: {})",
                app.snapshot.unacked_incidents
            ),
            inc_status,
        );
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            let add_btn = egui::Button::new(
                RichText::new("[ RECORD CURRENT TELEMETRY SNAPSHOT AS INCIDENT ]")
                    .font(FontId::monospace(11.0))
                    .color(TEXT_PRIMARY),
            )
            .min_size(Vec2::new(310.0, 28.0))
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0, BORDER_FOCUS))
            .corner_radius(CornerRadius::same(4));
            if ui.add(add_btn).clicked() {
                log_new_incident = true;
            }
        });
        ui.add_space(8.0);

        // Proportional column widths so the right-most `[ ACK ]` / `[ OK ]` action column never clips
        let w_id = 38.0;
        let w_crew = 58.0;
        let w_utc = 132.0;
        let w_haz = (avail_w * 0.13).clamp(90.0, 140.0);
        let w_inj = (avail_w * 0.21).clamp(130.0, 240.0);
        let w_med = (avail_w * 0.14).clamp(95.0, 160.0);
        let w_notes = (avail_w * 0.18).clamp(115.0, 210.0);
        let w_act = 86.0;

        let cell_trunc = |ui: &mut egui::Ui, w: f32, text: &str, font: FontId, color: Color32| {
            ui.allocate_ui_with_layout(
                Vec2::new(w, 22.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(text).font(font).color(color)).truncate(),
                    );
                },
            );
        };

        egui::Grid::new("surgeon_incidents_grid")
            .striped(true)
            .spacing(Vec2::new(10.0, 6.0))
            .show(ui, |ui| {
                for (hdr, w) in [
                    ("ID", w_id),
                    ("CREW", w_crew),
                    ("UTC TIMESTAMP", w_utc),
                    ("HAZARD TYPE", w_haz),
                    ("INJURY / CLINICAL", w_inj),
                    ("MEDICATION", w_med),
                    ("SURGEON NOTES", w_notes),
                    ("ACTION", w_act),
                ] {
                    cell_trunc(ui, w, hdr, FontId::proportional(10.0), TEXT_MUTED);
                }
                ui.end_row();

                for inc in &app.snapshot.surgeon_incidents {
                    let acked = inc.surgeon_ack != 0;
                    let col = if acked {
                        TEXT_SECONDARY
                    } else {
                        STATUS_CRITICAL
                    };

                    cell_trunc(
                        ui,
                        w_id,
                        &format!("#{}", inc.incident_id),
                        FontId::monospace(12.0),
                        col,
                    );
                    cell_trunc(ui, w_crew, &inc.astronaut_id, FontId::monospace(12.0), col);
                    cell_trunc(
                        ui,
                        w_utc,
                        &inc.created_at_utc,
                        FontId::monospace(11.0),
                        TEXT_SECONDARY,
                    );
                    cell_trunc(ui, w_haz, &inc.hazard_type, FontId::monospace(12.0), col);
                    cell_trunc(
                        ui,
                        w_inj,
                        inc.injury_details.as_deref().unwrap_or("-"),
                        FontId::proportional(12.0),
                        TEXT_PRIMARY,
                    );
                    cell_trunc(
                        ui,
                        w_med,
                        inc.medication_administered.as_deref().unwrap_or("-"),
                        FontId::proportional(12.0),
                        TEXT_SECONDARY,
                    );
                    cell_trunc(
                        ui,
                        w_notes,
                        inc.medical_notes.as_deref().unwrap_or("-"),
                        FontId::proportional(12.0),
                        TEXT_SECONDARY,
                    );

                    let btn_label = if acked { "[ DONE ]" } else { "[ ACK ]" };
                    let btn_border = if acked { BORDER_SUBTLE } else { STATUS_WARNING };
                    let act_btn = egui::Button::new(
                        RichText::new(btn_label)
                            .font(FontId::monospace(11.0))
                            .color(if acked {
                                TEXT_SECONDARY
                            } else {
                                STATUS_WARNING
                            }),
                    )
                    .min_size(Vec2::new(w_act, 24.0))
                    .fill(BG_ELEVATED)
                    .stroke(Stroke::new(1.0, btn_border))
                    .corner_radius(CornerRadius::same(4));
                    if ui.add(act_btn).clicked() {
                        toggle_action = Some((inc.incident_id, !acked));
                    }
                    ui.end_row();
                }
            });
    });

    if log_new_incident {
        app.log_active_alert_incident();
    }
    if let Some((inc_id, next_resolved)) = toggle_action {
        app.toggle_incident_resolved(inc_id, next_resolved);
    }

    ui.add_space(8.0);

    // 2. Batch Lab & Microbiome Reports (hub_lab_reports)
    telemetry_panel_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        section_header(
            ui,
            "BATCH IMMUNE & MICROBIOME LAB REPORTS (NASA OSD DATASETS)",
            TelemetryStatus::Nominal,
        );
        ui.add_space(8.0);

        egui::Grid::new("hub_lab_reports_grid")
            .striped(true)
            .spacing(Vec2::new(16.0, 6.0))
            .show(ui, |ui| {
                for hdr in [
                    "REPORT ID",
                    "SUBJECT / SURFACE",
                    "DATASET",
                    "DOMAIN",
                    "SAMPLE DATE",
                    "BIOMARKER",
                    "MEASURED VALUE",
                    "STATUS",
                ] {
                    ui.label(
                        RichText::new(hdr)
                            .font(FontId::proportional(10.0))
                            .color(TEXT_MUTED),
                    );
                }
                ui.end_row();

                for rep in &app.snapshot.lab_reports {
                    let elevated = rep.status_flag != "NOMINAL";
                    let col = if rep.status_flag == "CRITICAL" {
                        STATUS_CRITICAL
                    } else if elevated {
                        STATUS_WARNING
                    } else {
                        TEXT_PRIMARY
                    };

                    ui.label(
                        RichText::new(format!("LAB-{:02}", rep.report_id))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(rep.astronaut_id.as_deref().unwrap_or("CABIN SWAB"))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(&rep.source_dataset)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(&rep.domain)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(&rep.sample_date)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(&rep.biomarker_name)
                            .font(FontId::proportional(12.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.2} {}", rep.measured_value, rep.unit))
                            .font(FontId::monospace(12.0))
                            .color(col),
                    );
                    ui_components::status_badge(
                        ui,
                        match rep.status_flag.as_str() {
                            "CRITICAL" => StatusLevel::Critical,
                            "ELEVATED" => StatusLevel::Caution,
                            _ => StatusLevel::Nominal,
                        },
                        &rep.status_flag,
                    );
                    ui.end_row();
                }
            });
    });

    ui.add_space(8.0);

    // 2B. NASA Historical Reference & Research Datasets (Non-Live)
    telemetry_panel_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        section_header(
            ui,
            "NASA HISTORICAL REFERENCE & RESEARCH DATA (NON-LIVE)",
            TelemetryStatus::Info,
        );
        ui.add_space(6.0);

        let rad_n = app.snapshot.radlab_series.len();
        let (rad_avg, rad_max) = if rad_n > 0 {
            let sum: f64 = app
                .snapshot
                .radlab_series
                .iter()
                .map(|r| r.absorbed_dose_rate_ugy_hr)
                .sum();
            let mx = app
                .snapshot
                .radlab_series
                .iter()
                .map(|r| r.absorbed_dose_rate_ugy_hr)
                .fold(0.0_f64, f64::max);
            (sum / rad_n as f64, mx)
        } else {
            (0.0, 0.0)
        };

        let eda_n = app.snapshot.eda_environment.len();
        let eda_co2_avg = if eda_n > 0 {
            let vals: Vec<f64> = app
                .snapshot
                .eda_environment
                .iter()
                .filter_map(|e| e.co2_iss_ppm)
                .collect();
            if vals.is_empty() {
                0.0
            } else {
                vals.iter().sum::<f64>() / vals.len() as f64
            }
        } else {
            0.0
        };

        let rad_pts_str = format!("{} pts ({:.2}/{:.2} uGy/h)", rad_n, rad_avg, rad_max);
        let eda_pts_str = format!("{} pts ({:.0} ppm CO2)", eda_n, eda_co2_avg);
        let prov_str = format!("{} SHA256 files", app.snapshot.dataset_provenance.len());
        sub_metric_grid(
            ui,
            &[
                ("RADLAB 2013-01-01", &rad_pts_str),
                ("EDA RR-1 2014-09-25", &eda_pts_str),
                ("PROVENANCE", &prov_str),
            ],
        );
        ui.add_space(8.0);

        egui::Grid::new("nasa_research_obs_grid")
            .striped(true)
            .spacing(Vec2::new(14.0, 6.0))
            .show(ui, |ui| {
                for hdr in [
                    "STUDY",
                    "SUBJECT",
                    "TIMEPOINT",
                    "BIOMARKER",
                    "VALUE",
                    "REF RANGE",
                    "STATUS",
                ] {
                    ui.label(
                        RichText::new(hdr)
                            .font(FontId::proportional(10.0))
                            .color(TEXT_MUTED),
                    );
                }
                ui.end_row();

                for obs in app.snapshot.research_labs.iter().take(12) {
                    let col = match obs.status_flag.as_str() {
                        "ABOVE_REF" | "BELOW_REF" => STATUS_WARNING,
                        _ => TEXT_PRIMARY,
                    };
                    ui.label(
                        RichText::new(&obs.study_id)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(&obs.subject_code)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(&obs.timepoint)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(&obs.biomarker_name)
                            .font(FontId::proportional(12.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.2} {}", obs.measured_value, obs.unit))
                            .font(FontId::monospace(12.0))
                            .color(col),
                    );
                    let ref_txt = match (obs.ref_min, obs.ref_max) {
                        (Some(lo), Some(hi)) => format!("{lo:.1}..{hi:.1}"),
                        _ => "-".to_string(),
                    };
                    ui.label(
                        RichText::new(ref_txt)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(&obs.status_flag)
                            .font(FontId::monospace(12.0))
                            .color(col),
                    );
                    ui.end_row();
                }
            });
    });

    ui.add_space(8.0);

    // 3. Daily Sleep Actigraphy Summary
    telemetry_panel_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        section_header(
            ui,
            "DAILY SLEEP ACTIGRAPHY SUMMARY",
            TelemetryStatus::Nominal,
        );
        ui.add_space(8.0);

        egui::Grid::new("sleep_summary_grid")
            .striped(true)
            .spacing(Vec2::new(18.0, 6.0))
            .show(ui, |ui| {
                for hdr in [
                    "CREW ID",
                    "MISSION DAY",
                    "TOTAL SLEEP (MIN)",
                    "TARGET (MIN)",
                    "SLEEP EFFICIENCY",
                    "AWAKENINGS",
                    "COMPUTED AT UTC",
                ] {
                    ui.label(
                        RichText::new(hdr)
                            .font(FontId::proportional(10.0))
                            .color(TEXT_MUTED),
                    );
                }
                ui.end_row();

                for sl in &app.snapshot.sleep_summaries {
                    ui.label(
                        RichText::new(&sl.astronaut_id)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!("DAY {}", sl.mission_day))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.0} MIN", sl.total_sleep_min))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!("{} MIN", sl.target_sleep_min))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.1}%", sl.sleep_efficiency_pct.unwrap_or(90.0)))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!("{}", sl.awakenings.unwrap_or(1)))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(&sl.computed_at_utc)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_MUTED),
                    );
                    ui.end_row();
                }
            });
    });

    ui.add_space(8.0);

    // 4. Daily SANS & Osteoporosis Histories Side-by-Side
    ui.columns(2, |cols| {
        telemetry_panel_frame().show(&mut cols[0], |ui| {
            ui.set_min_width(ui.available_width());
            section_header(ui, "DAILY SANS RISK HISTORY", TelemetryStatus::Nominal);
            ui.add_space(8.0);
            egui::Grid::new("sans_history_grid")
                .striped(true)
                .spacing(Vec2::new(12.0, 6.0))
                .show(ui, |ui| {
                    for hdr in [
                        "CREW", "DAY", "NA (MG)", "AVG CO2", "MAX CO2", "SCORE", "RISK",
                    ] {
                        ui.label(
                            RichText::new(hdr)
                                .font(FontId::proportional(10.0))
                                .color(TEXT_MUTED),
                        );
                    }
                    ui.end_row();
                    for row in &app.snapshot.sans_history {
                        ui.label(
                            RichText::new(&row.astronaut_id)
                                .font(FontId::monospace(12.0))
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!("{}", row.mission_day))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!("{:.0}", row.sodium_mg_total))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!("{:.0}", row.avg_cabin_co2_ppm))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!("{:.0}", row.max_cabin_co2_ppm))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!("{:.1}", row.sans_score))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(&row.sans_risk)
                                .font(FontId::monospace(12.0))
                                .color(TEXT_PRIMARY),
                        );
                        ui.end_row();
                    }
                });
        });

        telemetry_panel_frame().show(&mut cols[1], |ui| {
            ui.set_min_width(ui.available_width());
            section_header(ui, "DAILY OSTEOPOROSIS HISTORY", TelemetryStatus::Nominal);
            ui.add_space(8.0);
            egui::Grid::new("osteo_history_grid")
                .striped(true)
                .spacing(Vec2::new(12.0, 6.0))
                .show(ui, |ui| {
                    for hdr in [
                        "CREW", "DAY", "EX IDX", "CA (MG)", "D3 (IU)", "PROT", "RISK",
                    ] {
                        ui.label(
                            RichText::new(hdr)
                                .font(FontId::proportional(10.0))
                                .color(TEXT_MUTED),
                        );
                    }
                    ui.end_row();
                    for row in &app.snapshot.osteo_history {
                        ui.label(
                            RichText::new(&row.astronaut_id)
                                .font(FontId::monospace(12.0))
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!("{}", row.mission_day))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!("{:.0}", row.exercise_load_idx))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!("{:.0}", row.calcium_mg_total))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!("{:.0}", row.vit_d3_iu_total))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!("{:.1}", row.protection_score))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(&row.osteo_risk)
                                .font(FontId::monospace(12.0))
                                .color(TEXT_PRIMARY),
                        );
                        ui.end_row();
                    }
                });
        });
    });
}

// ============================================================================
// MODULE 4: FOOD CATALOG & SYNC
// ============================================================================
fn render_food_and_sync_module(ui: &mut egui::Ui, app: &mut HubApp, time_sec: f64) {
    render_module_header_bar(ui, app, HubModule::FoodCatalogAndSync, time_sec);
    ui.add_space(8.0);

    // 1. LAN Sync Telemetry & Packet Injector
    let mut sim_pkt_clicked = false;
    let mut toggle_crew_sim_clicked = false;
    let lan_status = if app.snapshot.lan_ready {
        TelemetryStatus::Nominal
    } else {
        TelemetryStatus::Critical
    };

    telemetry_panel_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        section_header(ui, "HABITAT LAN TELEMETRY SERVER & BIOMON SYNC", lan_status);
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            let sim_btn = egui::Button::new(
                RichText::new("[ SIMULATE INBOUND BIOMON PACKET ]")
                    .font(FontId::monospace(11.0))
                    .color(TEXT_PRIMARY),
            )
            .min_size(Vec2::new(230.0, 28.0))
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0, BORDER_FOCUS))
            .corner_radius(CornerRadius::same(4));
            if ui.add(sim_btn).clicked() {
                sim_pkt_clicked = true;
            }

            let sim_toggle_btn = egui::Button::new(
                RichText::new(if app.crew_sim_enabled {
                    "[ 1HZ CREW SIM: ON ]"
                } else {
                    "[ 1HZ CREW SIM: PAUSED ]"
                })
                .font(FontId::monospace(11.0))
                .color(if app.crew_sim_enabled {
                    STATUS_NOMINAL
                } else {
                    TEXT_SECONDARY
                }),
            )
            .min_size(Vec2::new(170.0, 28.0))
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(
                1.0,
                if app.crew_sim_enabled {
                    STATUS_NOMINAL
                } else {
                    BORDER_SUBTLE
                },
            ))
            .corner_radius(CornerRadius::same(4));
            if ui.add(sim_toggle_btn).clicked() {
                toggle_crew_sim_clicked = true;
            }
        });
        ui.add_space(8.0);
        ui.columns(4, |c| {
            let fallback_bind = app.lan_server.bind_addr().to_string();
            let ips_str = compact_ip_list(&app.snapshot.lan_local_ips, &fallback_bind);
            let bind_sub = if app.snapshot.lan_ready {
                format!(
                    "TCP :{} / UDP :{} ({})",
                    app.snapshot.lan_tcp_port,
                    app.snapshot.lan_discovery_port,
                    if app.snapshot.lan_discovery_ready {
                        "ON"
                    } else {
                        "OFF"
                    }
                )
            } else {
                app.snapshot
                    .lan_error
                    .clone()
                    .unwrap_or_else(|| "BIND STATUS: OFFLINE".to_string())
            };
            ui_components::stat_card(
                &mut c[0],
                72.0,
                "HOST LAN IP(S)",
                &ips_str,
                TEXT_PRIMARY,
                &bind_sub,
                CardTheme::COMMS,
            );
            ui_components::stat_card(
                &mut c[1],
                72.0,
                "ACTIVE SUIT CLIENTS",
                &format!("{}", app.snapshot.connected_clients),
                TEXT_PRIMARY,
                "TCP STREAM SESSIONS",
                CardTheme::COMMS,
            );
            ui_components::stat_card(
                &mut c[2],
                72.0,
                "PACKETS RECEIVED",
                &format!("{}", app.snapshot.packets_received),
                TEXT_PRIMARY,
                "JSONL FRAMES",
                CardTheme::COMMS,
            );
            let sync_short = compact_sync_frame(&app.snapshot.last_packet_info);
            ui_components::stat_card(
                &mut c[3],
                72.0,
                "LAST SYNC FRAME",
                &sync_short,
                TEXT_PRIMARY,
                "REALTIME TELEMETRY QUEUE",
                CardTheme::COMMS,
            );
        });
    });

    if sim_pkt_clicked {
        app.simulate_inbound_biomon_packet();
    }
    if toggle_crew_sim_clicked {
        app.toggle_crew_sim();
    }

    ui.add_space(8.0);

    // 1B. Laptop Wi-Fi Hotspot & Firewall Access Point Controls
    let mut toggle_hotspot_clicked = false;
    let mut set_aegis_ssid_clicked = false;
    let mut allow_fw_clicked = false;
    let hs_status = if app.snapshot.hotspot.last_error.is_some() {
        TelemetryStatus::Critical
    } else if app.snapshot.hotspot.active && app.snapshot.hotspot.firewall_rule_ok {
        TelemetryStatus::Nominal
    } else {
        TelemetryStatus::Warning
    };

    telemetry_panel_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let hs = &app.snapshot.hotspot;
        section_header(
            ui,
            "LAPTOP WI-FI HOTSPOT & FIREWALL ACCESS POINT",
            hs_status,
        );
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            let hs_btn_lbl = if hs.transitioning {
                "[ UPDATING HOTSPOT... ]"
            } else if hs.active {
                "[ STOP HOTSPOT ]"
            } else {
                "[ START LAPTOP HOTSPOT ]"
            };
            let hs_btn = egui::Button::new(
                RichText::new(hs_btn_lbl)
                    .font(FontId::monospace(11.0))
                    .color(TEXT_PRIMARY),
            )
            .min_size(Vec2::new(180.0, 28.0))
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0, BORDER_FOCUS))
            .corner_radius(CornerRadius::same(4));
            if ui.add(hs_btn).clicked() {
                toggle_hotspot_clicked = true;
            }

            let ssid_btn = egui::Button::new(
                RichText::new("[ SET SSID: AEGIS-HUB ]")
                    .font(FontId::monospace(11.0))
                    .color(TEXT_PRIMARY),
            )
            .min_size(Vec2::new(160.0, 28.0))
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(4));
            if ui.add(ssid_btn).clicked() {
                set_aegis_ssid_clicked = true;
            }

            let fw_btn = egui::Button::new(
                RichText::new(if hs.firewall_rule_ok {
                    "[ FIREWALL: OPEN ]"
                } else {
                    "[ ALLOW FIREWALL PORTS ]"
                })
                .font(FontId::monospace(11.0))
                .color(if hs.firewall_rule_ok {
                    STATUS_NOMINAL
                } else {
                    STATUS_WARNING
                }),
            )
            .min_size(Vec2::new(175.0, 28.0))
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(
                1.0,
                if hs.firewall_rule_ok {
                    STATUS_NOMINAL
                } else {
                    BORDER_FOCUS
                },
            ))
            .corner_radius(CornerRadius::same(4));
            if ui.add(fw_btn).clicked() {
                allow_fw_clicked = true;
            }
        });
        ui.add_space(8.0);
        let fallback_ip = app
            .snapshot
            .lan_local_ips
            .first()
            .map(String::as_str)
            .unwrap_or("192.168.137.1");
        let gw_display = hs.gateway_ip.as_deref().unwrap_or(fallback_ip);
        let ssid_display = if hs.ssid.is_empty() {
            "AEGIS-HUB"
        } else {
            &hs.ssid
        };
        let pass_display = if hs.passphrase.is_empty() {
            "SEE WIN SETTINGS"
        } else {
            &hs.passphrase
        };
        ui.columns(4, |c| {
            ui_components::stat_card(
                &mut c[0],
                72.0,
                "HOTSPOT MODE",
                hs.mode.label(),
                if hs.active {
                    STATUS_NOMINAL
                } else {
                    TEXT_PRIMARY
                },
                &hs.status_text,
                CardTheme::COMMS,
            );
            ui_components::stat_card(
                &mut c[1],
                72.0,
                "WI-FI SSID",
                ssid_display,
                TEXT_PRIMARY,
                "DIRECT LAPTOP AP",
                CardTheme::COMMS,
            );
            ui_components::stat_card(
                &mut c[2],
                72.0,
                "WPA2 PASSWORD",
                pass_display,
                TEXT_PRIMARY,
                "CONNECT PHONES HERE",
                CardTheme::COMMS,
            );
            ui_components::stat_card(
                &mut c[3],
                72.0,
                "HOTSPOT HUB IP",
                gw_display,
                TEXT_PRIMARY,
                &format!(
                    "CLIENTS {}/{}  FW {}",
                    hs.client_count,
                    hs.max_clients,
                    if hs.firewall_rule_ok { "OPEN" } else { "CHECK" }
                ),
                CardTheme::COMMS,
            );
        });
        if let Some(ref err) = hs.last_error {
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("HOTSPOT NOTICE: {err}"))
                    .font(FontId::monospace(12.0))
                    .color(STATUS_CRITICAL),
            );
        }
    });

    if toggle_hotspot_clicked {
        app.toggle_hotspot();
    }
    if set_aegis_ssid_clicked {
        app.configure_aegis_hotspot();
    }
    if allow_fw_clicked {
        app.allow_firewall_ports();
    }

    ui.add_space(8.0);

    // 2. ISS Space Food Catalog Table
    let mut logged_food_id: Option<String> = None;
    let active_crew = app.snapshot.crew_summaries.get(app.selected_crew_idx);
    let crew_id_str = active_crew
        .map(|c| c.member.astronaut_id.as_str())
        .unwrap_or("AST-01");
    let crew_kcal_str = active_crew
        .map(|c| format!("{:.0} kcal", c.daily_nutrition.kcal_total))
        .unwrap_or_else(|| "0 kcal".to_string());
    let crew_na_str = active_crew
        .map(|c| format!("{:.0} mg", c.daily_nutrition.sodium_mg_total))
        .unwrap_or_else(|| "0 mg".to_string());
    let crew_fl_str = active_crew
        .map(|c| format!("{:.0} mL", c.daily_nutrition.fluid_ml_total))
        .unwrap_or_else(|| "0 mL".to_string());

    telemetry_panel_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        section_header(
            ui,
            "ISS SPACE FOOD & HYDRATION CATALOG (ALL NUTRITIONAL COLUMNS)",
            TelemetryStatus::Nominal,
        );
        ui.add_space(6.0);
        elevated_card_frame().show(ui, |ui| {
            sub_metric_grid(
                ui,
                &[
                    ("ACTIVE CREW", crew_id_str),
                    ("TODAY KCAL", &crew_kcal_str),
                    ("TODAY SODIUM", &crew_na_str),
                    ("TODAY FLUID", &crew_fl_str),
                ],
            );
        });
        ui.add_space(8.0);

        egui::Grid::new("iss_food_catalog_grid")
            .striped(true)
            .spacing(Vec2::new(14.0, 6.0))
            .show(ui, |ui| {
                for hdr in [
                    "FOOD ID",
                    "ITEM NAME",
                    "CATEGORY",
                    "KCAL",
                    "PROTEIN (G)",
                    "SODIUM (MG)",
                    "POTASSIUM (MG)",
                    "CALCIUM (MG)",
                    "VIT D3 (IU)",
                    "FLUID (ML)",
                    "LOW NA",
                    "LOG MEAL",
                ] {
                    ui.label(
                        RichText::new(hdr)
                            .font(FontId::proportional(10.0))
                            .color(TEXT_MUTED),
                    );
                }
                ui.end_row();

                for item in &app.snapshot.food_catalog {
                    ui.label(
                        RichText::new(&item.food_id)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(&item.item_name)
                            .font(FontId::proportional(12.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(&item.category)
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.0}", item.kcal))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.1}", item.protein_g))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.0}", item.sodium_mg))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.0}", item.potassium_mg))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.0}", item.calcium_mg))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.0}", item.vit_d3_iu))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("{:.0}", item.fluid_ml))
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(if item.is_low_sodium != 0 {
                            "YES (SANS SAFE)"
                        } else {
                            "NO (HIGH NA)"
                        })
                        .font(FontId::monospace(11.0))
                        .color(if item.is_low_sodium != 0 {
                            STATUS_NOMINAL
                        } else {
                            STATUS_WARNING
                        }),
                    );
                    let log_btn = egui::Button::new(
                        RichText::new("[ LOG 100% ]")
                            .font(FontId::monospace(11.0))
                            .color(TEXT_PRIMARY),
                    )
                    .fill(BG_ELEVATED)
                    .stroke(Stroke::new(1.0, BORDER_FOCUS))
                    .corner_radius(CornerRadius::same(4));
                    if ui.add(log_btn).clicked() {
                        logged_food_id = Some(item.food_id.clone());
                    }
                    ui.end_row();
                }
            });
    });

    if let Some(food_id) = logged_food_id {
        app.log_quick_meal_for_selected_crew(&food_id, 100);
    }

    ui.add_space(8.0);

    // 3. Synced Crew Manual Input History & Mission Ephemeris Table
    ui.columns(2, |cols| {
        telemetry_panel_frame().show(&mut cols[0], |ui| {
            ui.set_min_width(ui.available_width());
            section_header(ui, "SYNCED CREW INPUT HISTORY", TelemetryStatus::Nominal);
            ui.add_space(8.0);
            egui::Grid::new("crew_input_history_grid")
                .striped(true)
                .spacing(Vec2::new(12.0, 6.0))
                .show(ui, |ui| {
                    for hdr in ["CREW", "DAY", "TYPE", "REF", "PCT", "NOTES"] {
                        ui.label(
                            RichText::new(hdr)
                                .font(FontId::proportional(10.0))
                                .color(TEXT_MUTED),
                        );
                    }
                    ui.end_row();
                    for rec in &app.snapshot.crew_inputs {
                        ui.label(
                            RichText::new(&rec.astronaut_id)
                                .font(FontId::monospace(12.0))
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!("D{}", rec.mission_day))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(&rec.input_type)
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(rec.reference_code.as_deref().unwrap_or("-"))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(
                                rec.consumption_pct
                                    .map(|p| format!("{}%", p))
                                    .unwrap_or_else(|| "-".to_string()),
                            )
                            .font(FontId::monospace(12.0))
                            .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(rec.notes.as_deref().unwrap_or("-"))
                                .font(FontId::proportional(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.end_row();
                    }
                });
        });

        telemetry_panel_frame().show(&mut cols[1], |ui| {
            ui.set_min_width(ui.available_width());
            section_header(
                ui,
                "EARTH-MARS EPHEMERIS & LIVE OWLT",
                TelemetryStatus::Info,
            );
            ui.add_space(6.0);

            let t_frac = ((time_sec * 0.05).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            let start_au = app
                .snapshot
                .ephemeris_all
                .first()
                .map(|e| e.distance_au)
                .unwrap_or(1.42);
            let end_au = app
                .snapshot
                .ephemeris_all
                .get(1)
                .map(|e| e.distance_au)
                .unwrap_or(1.43);
            let (live_au, live_owlt) = calc::interpolate_ephemeris(start_au, end_au, t_frac);

            let live_au_str = format!("{:.4} AU", live_au);
            let live_owlt_str = format!("{:.3} min", live_owlt);
            sub_metric_grid(
                ui,
                &[
                    ("INTERPOLATED DISTANCE", &live_au_str),
                    ("ONE-WAY LIGHT DELAY", &live_owlt_str),
                ],
            );
            ui.add_space(6.0);

            egui::Grid::new("ephemeris_all_grid")
                .striped(true)
                .spacing(Vec2::new(14.0, 6.0))
                .show(ui, |ui| {
                    for hdr in ["DATE", "DAY", "DIST (AU)", "OWLT (MIN)", "SOLAR CONJ"] {
                        ui.label(
                            RichText::new(hdr)
                                .font(FontId::proportional(10.0))
                                .color(TEXT_MUTED),
                        );
                    }
                    ui.end_row();

                    for (idx, ep) in app.snapshot.ephemeris_all.iter().enumerate() {
                        let conj = ep.distance_au > 2.35;
                        ui.label(
                            RichText::new(&ep.mission_date)
                                .font(FontId::monospace(12.0))
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!("DAY {}", idx + 1))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!("{:.3} AU", ep.distance_au))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!("{:.2} MIN", ep.one_way_light_min))
                                .font(FontId::monospace(12.0))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(if conj { "CONJUNCTION" } else { "NOMINAL LINK" })
                                .font(FontId::monospace(11.0))
                                .color(if conj {
                                    STATUS_CRITICAL
                                } else {
                                    STATUS_NOMINAL
                                }),
                        );
                        ui.end_row();
                    }
                });
        });
    });
}
