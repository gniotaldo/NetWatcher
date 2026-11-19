use std::time::Instant;

use eframe::egui::{self, Color32};
use egui_plot::{Line, Plot, PlotPoints, Points};

use crate::shared::models::FeatureStatus;

use super::calculations::{PingMetrics, summarize};
use super::models::{
    PingSample, PingTargetState, ProbeOutcome, TargetId, TargetKind, TargetStatus,
};
use super::monitor::PingMonitor;

const RTT_LINE_COLOR: Color32 = Color32::from_rgb(56, 189, 248);

pub(crate) fn show(ui: &mut egui::Ui, monitor: &mut PingMonitor) {
    ui.heading("Ping Monitor");
    ui.label("Monitor latency, jitter, and packet loss for independent targets.");
    ui.add_space(12.0);

    ui.horizontal(|ui| {
        match monitor.status {
            FeatureStatus::Running => {
                if ui.button("Stop monitoring").clicked() {
                    monitor.stop();
                }
            }
            FeatureStatus::Stopping => {
                ui.add_enabled(false, egui::Button::new("Stopping…"));
            }
            _ => {
                if ui
                    .add_enabled(monitor.can_start(), egui::Button::new("Start monitoring"))
                    .clicked()
                {
                    monitor.start();
                }
            }
        }
        ui.label(format!("Status: {}", monitor.status.label()));
    });

    ui.horizontal(|ui| {
        let input = ui.add(
            egui::TextEdit::singleline(&mut monitor.input)
                .hint_text("IP address or hostname")
                .desired_width(280.0),
        );
        let pressed_enter =
            input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if ui.button("Add target").clicked() || pressed_enter {
            if let Err(message) = monitor.add_target() {
                monitor.status_message = Some(message);
            }
        }
    });
    ui.weak("Up to 16 targets. Hostnames use the first address returned by the Windows system resolver for this session.");
    if let Some(message) = &monitor.status_message {
        ui.colored_label(Color32::LIGHT_RED, message);
    }
    ui.add_space(8.0);

    let mut remove_target = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        for state in &monitor.targets {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.heading(&state.target.label);
                    ui.weak(target_kind_label(&state.target.kind));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Remove").clicked() {
                            remove_target = Some(state.target.id);
                        }
                    });
                });

                let status = state.effective_status(Instant::now());
                ui.label(format!("{} · {}", status.label(), resolved_address(state)));
                if let TargetStatus::Error(message) = &status {
                    ui.colored_label(Color32::LIGHT_RED, message);
                }

                let metrics = summarize(&state.samples);
                metric_rows(ui, &metrics, &status);
                rtt_chart(ui, state, state.target.id);
            });
            ui.add_space(8.0);
        }
        if monitor.targets.is_empty() {
            ui.weak("Add a target to begin monitoring.");
        }
    });

    if let Some(target_id) = remove_target {
        monitor.remove_target(target_id);
    }
}

fn target_kind_label(kind: &TargetKind) -> &'static str {
    match kind {
        TargetKind::DefaultGateway => "Default gateway",
        TargetKind::IpAddress(_) => "IP address",
        TargetKind::Hostname(_) => "Hostname",
    }
}

fn resolved_address(state: &PingTargetState) -> String {
    state.resolved_address.map_or_else(
        || "Address pending".to_owned(),
        |address| address.to_string(),
    )
}

fn metric_rows(ui: &mut egui::Ui, metrics: &PingMetrics, status: &TargetStatus) {
    let current = match status {
        TargetStatus::TimedOut => "Timed out".to_owned(),
        TargetStatus::Unreachable => "Unreachable".to_owned(),
        TargetStatus::Stale => "Stale".to_owned(),
        TargetStatus::Error(_) => "Unavailable".to_owned(),
        TargetStatus::Resolving => "Resolving".to_owned(),
        TargetStatus::Stopping => "Stopping".to_owned(),
        TargetStatus::Idle => "—".to_owned(),
        TargetStatus::Running => format_duration(metrics.current_rtt),
    };

    ui.columns(3, |columns| {
        columns[0].label(format!("Current RTT: {current}"));
        columns[1].label(format!("Minimum: {}", format_duration(metrics.min_rtt)));
        columns[2].label(format!("Maximum: {}", format_duration(metrics.max_rtt)));
    });
    ui.columns(3, |columns| {
        columns[0].label(format!("Average: {}", format_duration(metrics.average_rtt)));
        columns[1].label(format!("Jitter: {}", format_duration(metrics.jitter)));
        columns[2].label(format!(
            "Packet loss: {}",
            metrics
                .packet_loss_percent
                .map_or_else(|| "—".to_owned(), |loss| format!("{loss:.0}%"))
        ));
    });
}

fn format_duration(duration: Option<std::time::Duration>) -> String {
    duration.map_or_else(
        || "—".to_owned(),
        |duration| format!("{:.1} ms", duration.as_secs_f64() * 1_000.0),
    )
}

fn rtt_chart(ui: &mut egui::Ui, state: &PingTargetState, target_id: TargetId) {
    let segments = successful_segments(&state.samples);
    if segments.is_empty() {
        ui.weak("Waiting for successful replies. No sample readings are shown.");
        return;
    }

    Plot::new(format!("ping-rtt-{}", target_id.0))
        .height(150.0)
        .x_axis_label("Recent probes")
        .y_axis_label("RTT (ms)")
        .include_y(0.0)
        .show(ui, |plot_ui| {
            for (segment_id, points) in segments.into_iter().enumerate() {
                if points.len() >= 2 {
                    plot_ui.line(
                        Line::new("RTT", PlotPoints::from(points))
                            .id(segment_id)
                            .color(RTT_LINE_COLOR)
                            .width(2.0),
                    );
                } else if let Some(point) = points.first() {
                    plot_ui.points(
                        Points::new("RTT", PlotPoints::from(vec![*point]))
                            .id(segment_id)
                            .color(RTT_LINE_COLOR)
                            .radius(3.0),
                    );
                }
            }
        });
}

fn successful_segments(samples: &std::collections::VecDeque<PingSample>) -> Vec<Vec<[f64; 2]>> {
    let mut segments = Vec::new();
    let mut current = Vec::new();
    for (index, sample) in samples.iter().enumerate() {
        match &sample.outcome {
            ProbeOutcome::Success(rtt) => {
                current.push([index as f64, rtt.as_secs_f64() * 1_000.0]);
            }
            ProbeOutcome::Timeout | ProbeOutcome::Unreachable | ProbeOutcome::Error(_) => {
                if !current.is_empty() {
                    segments.push(std::mem::take(&mut current));
                }
            }
        }
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
}
