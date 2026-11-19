use eframe::egui;

use super::models::{TrafficProtocol, TrafficSort};
use super::monitor::{TrafficAnalyzer, TrafficRunState};

pub(crate) fn show(ui: &mut egui::Ui, analyzer: &mut TrafficAnalyzer) {
    ui.heading("Traffic Analyzer");
    ui.label("Inspect active TCP connections and UDP endpoints reported by Windows.");
    ui.weak(
        "Connection tables show endpoints and process IDs; they do not measure bytes or bandwidth.",
    );
    ui.add_space(10.0);

    ui.horizontal(|ui| {
        if analyzer.is_active() {
            if ui.button("Cancel refresh").clicked() {
                analyzer.stop();
            }
        } else if ui.button("Refresh connections").clicked() {
            if let Err(error) = analyzer.refresh() {
                analyzer.status_message = Some(error);
            }
        }
        ui.label(format!("Status: {}", analyzer.state.label()));
        if let Some(snapshot) = &analyzer.snapshot {
            if let Some(captured_at) = snapshot.captured_at {
                let age = captured_at.elapsed().unwrap_or_default().as_secs();
                ui.weak(format!("Last refresh: {age}s ago"));
                if analyzer.is_stale(std::time::SystemTime::now()) {
                    ui.colored_label(egui::Color32::YELLOW, "Data is stale");
                }
            }
        }
    });
    if let Some(message) = &analyzer.status_message {
        ui.colored_label(egui::Color32::LIGHT_RED, message);
    }
    if let Some(snapshot) = &analyzer.snapshot {
        for warning in &snapshot.warnings {
            ui.colored_label(egui::Color32::YELLOW, warning);
        }
    }

    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.label("Process:");
        ui.add(
            egui::TextEdit::singleline(&mut analyzer.filter.process)
                .hint_text("process name")
                .desired_width(150.0),
        );
        ui.label("IP:");
        ui.add(
            egui::TextEdit::singleline(&mut analyzer.filter.ip)
                .hint_text("local or remote address")
                .desired_width(155.0),
        );
        ui.label("Port:");
        ui.add(
            egui::TextEdit::singleline(&mut analyzer.filter.port)
                .hint_text("exact port")
                .desired_width(80.0),
        );
        egui::ComboBox::from_label("Sort by")
            .selected_text(analyzer.filter.sort.label())
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut analyzer.filter.sort,
                    TrafficSort::Process,
                    TrafficSort::Process.label(),
                );
                ui.selectable_value(
                    &mut analyzer.filter.sort,
                    TrafficSort::ConnectionCount,
                    TrafficSort::ConnectionCount.label(),
                );
            });
    });

    let Some(snapshot) = &analyzer.snapshot else {
        ui.add_space(12.0);
        ui.weak("Refresh to enumerate local TCP and UDP activity.");
        return;
    };
    let visible = analyzer.filter.visible_entries(&snapshot.entries);
    let tcp_count = visible
        .iter()
        .filter(|entry| entry.protocol == TrafficProtocol::Tcp)
        .count();
    let udp_count = visible.len() - tcp_count;
    ui.label(format!(
        "Showing {} rows ({tcp_count} TCP, {udp_count} UDP)",
        visible.len()
    ));
    ui.add_space(6.0);

    let row_height = ui.text_style_height(&egui::TextStyle::Body).max(18.0);
    let mut counts = std::collections::HashMap::<u32, usize>::new();
    for entry in &snapshot.entries {
        *counts.entry(entry.process_id).or_default() += 1;
    }
    egui::ScrollArea::both().show_rows(ui, row_height, visible.len(), |ui, rows| {
        for row in rows {
            let entry = visible[row];
            ui.horizontal(|ui| {
                ui.add_sized([55.0, row_height], egui::Label::new(entry.protocol.label()));
                ui.add_sized(
                    [185.0, row_height],
                    egui::Label::new(format!("Local: {}", entry.local_endpoint())).truncate(),
                );
                ui.add_sized(
                    [185.0, row_height],
                    egui::Label::new(format!("Remote: {}", entry.remote_endpoint())).truncate(),
                );
                ui.add_sized(
                    [120.0, row_height],
                    egui::Label::new(format!(
                        "State: {}",
                        entry.tcp_state.map(|state| state.label()).unwrap_or("—")
                    )),
                );
                ui.add_sized(
                    [90.0, row_height],
                    egui::Label::new(format!("PID: {}", entry.process_id)),
                );
                ui.add_sized(
                    [230.0, row_height],
                    egui::Label::new(format!("Process: {}", entry.process_name.label())).truncate(),
                );
                ui.add_sized(
                    [100.0, row_height],
                    egui::Label::new(format!(
                        "PID rows: {}",
                        counts.get(&entry.process_id).copied().unwrap_or_default()
                    )),
                );
            });
        }
    });
    if snapshot.entries.is_empty() && snapshot.warnings.is_empty() {
        ui.weak("Windows returned no active TCP connections or UDP endpoints.");
    }
    if analyzer.state == TrafficRunState::Error && snapshot.entries.is_empty() {
        ui.weak("The previous snapshot remains available above if a refresh failed.");
    }
}
