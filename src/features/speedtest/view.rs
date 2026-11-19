use eframe::egui::{self, Color32};
use egui_plot::{Line, Plot, PlotPoints};

use super::models::{SpeedStatus, TransferDirection};
use super::monitor::SpeedTest;

const THROUGHPUT_COLOR: Color32 = Color32::from_rgb(56, 189, 248);
const PRIVACY_URL: &str = "https://www.measurementlab.net/privacy/";
const AUP_URL: &str = "https://www.measurementlab.net/aup/";

pub(crate) fn show(ui: &mut egui::Ui, test: &mut SpeedTest) {
    ui.heading("Speed Test");
    ui.label("Run a bounded, single-stream M-Lab NDT7 download or upload test.");
    ui.add_space(12.0);

    ui.group(|ui| {
        ui.label("M-Lab publishes measurement results that include your public IP address.");
        ui.horizontal(|ui| {
            ui.hyperlink_to("Privacy policy", PRIVACY_URL);
            ui.label("·");
            ui.hyperlink_to("Acceptable use policy", AUP_URL);
        });
        ui.checkbox(
            &mut test.user_consent,
            "I understand and consent to sending this test to M-Lab.",
        );
    });
    ui.add_space(10.0);

    ui.horizontal(|ui| {
        direction_button(ui, test, TransferDirection::Download);
        direction_button(ui, test, TransferDirection::Upload);
        if test.is_active() {
            if ui.button("Stop").clicked() {
                test.stop();
            }
        } else if matches!(test.status, SpeedStatus::Stopped | SpeedStatus::Completed) {
            ui.weak("Resume starts a new bounded test.");
        }
    });
    ui.label(format!("Status: {}", test.status.label()));
    if let Some(message) = &test.status_message {
        ui.colored_label(Color32::LIGHT_RED, message);
    }
    if let Some(host) = &test.server_host {
        ui.label(format!("Test server: {host}"));
    }

    ui.add_space(8.0);
    let throughput = test.throughput();
    ui.columns(3, |columns| {
        columns[0].label(format!(
            "Current throughput: {}",
            format_rate(throughput.bits_per_second)
        ));
        columns[1].label(format!(
            "Transferred: {}",
            format_bytes(throughput.total_bytes)
        ));
        columns[2].label(format!(
            "Direction: {}",
            test.direction.map_or("—", TransferDirection::label)
        ));
    });
    ui.columns(2, |columns| {
        columns[0].label(format!(
            "Baseline latency: {}",
            format_latency(test.baseline_latency)
        ));
        columns[1].label(format!(
            "Loaded latency: {}",
            format_latency(test.loaded_latency())
        ));
    });
    throughput_chart(ui, test);
}

fn direction_button(ui: &mut egui::Ui, test: &mut SpeedTest, direction: TransferDirection) {
    let label = if test.direction == Some(direction)
        && matches!(test.status, SpeedStatus::Stopped | SpeedStatus::Completed)
    {
        format!("Resume {}", direction.label())
    } else {
        format!("Start {}", direction.label())
    };
    if ui
        .add_enabled(test.can_start(), egui::Button::new(label))
        .clicked()
    {
        test.start(direction);
    }
}

fn throughput_chart(ui: &mut egui::Ui, test: &SpeedTest) {
    let mut points = Vec::new();
    for (index, sample) in test.samples.iter().enumerate() {
        let window_start = sample.elapsed.saturating_sub(super::models::RATE_WINDOW);
        let first = test
            .samples
            .iter()
            .take(index + 1)
            .find(|candidate| candidate.elapsed >= window_start);
        if let Some(first) = first {
            let seconds = sample.elapsed.saturating_sub(first.elapsed).as_secs_f64();
            let bytes = sample.total_bytes.saturating_sub(first.total_bytes);
            if seconds > 0.0 {
                points.push([
                    sample.elapsed.as_secs_f64(),
                    bytes as f64 * 8.0 / seconds / 1_000_000.0,
                ]);
            }
        }
    }
    if points.is_empty() {
        ui.weak("Throughput will appear after transfer data arrives.");
        return;
    }
    Plot::new("speedtest-throughput")
        .height(190.0)
        .x_axis_label("Elapsed time (s)")
        .y_axis_label("Throughput (Mbps)")
        .include_y(0.0)
        .show(ui, |plot_ui| {
            if points.len() >= 2 {
                plot_ui.line(
                    Line::new("Throughput", PlotPoints::from(points))
                        .color(THROUGHPUT_COLOR)
                        .width(2.0),
                );
            }
        });
}

fn format_rate(rate: Option<f64>) -> String {
    rate.map_or_else(
        || "—".to_owned(),
        |rate| format!("{:.2} Mbps", rate / 1_000_000.0),
    )
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1_000.0 && unit < UNITS.len() - 1 {
        value /= 1_000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {} ({bytes} B)", UNITS[unit])
    }
}

fn format_latency(latency: Option<std::time::Duration>) -> String {
    latency.map_or_else(
        || "Unavailable".to_owned(),
        |latency| format!("{:.1} ms", latency.as_secs_f64() * 1_000.0),
    )
}
