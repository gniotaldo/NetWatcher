use eframe::egui::{self, Color32};

use super::models::{DnsRecordType, QueryState, ResolverId};
use super::monitor::DnsAnalyzer;

pub(crate) fn show(ui: &mut egui::Ui, analyzer: &mut DnsAnalyzer) {
    ui.heading("DNS Analyzer");
    ui.label("Compare DNS answers from your configured resolver and selected public resolvers.");
    ui.add_space(8.0);
    ui.weak("Queries use unencrypted DNS over UDP/TCP on port 53. Windows VPN split-DNS and managed DoH policies are not reproduced.");
    ui.add_space(10.0);

    ui.horizontal(|ui| {
        ui.label("Domain:");
        ui.add(
            egui::TextEdit::singleline(&mut analyzer.domain)
                .hint_text("example.com")
                .desired_width(250.0),
        );
        egui::ComboBox::from_label("Record type")
            .selected_text(analyzer.record_type.label())
            .show_ui(ui, |ui| {
                for record_type in DnsRecordType::ALL {
                    ui.selectable_value(
                        &mut analyzer.record_type,
                        record_type,
                        record_type.label(),
                    );
                }
            });
    });

    ui.horizontal_wrapped(|ui| {
        resolver_checkbox(ui, analyzer, ResolverId::WindowsSystem);
        resolver_checkbox(ui, analyzer, ResolverId::Google);
        resolver_checkbox(ui, analyzer, ResolverId::Cloudflare);
        resolver_checkbox(ui, analyzer, ResolverId::Quad9);
        resolver_checkbox(ui, analyzer, ResolverId::Custom);
    });
    ui.horizontal(|ui| {
        ui.label("Custom resolver IP:");
        ui.add_enabled(
            analyzer.selected.contains(&ResolverId::Custom),
            egui::TextEdit::singleline(&mut analyzer.custom_resolver)
                .hint_text("IPv4 or IPv6, port 53")
                .desired_width(210.0),
        );
    });

    ui.horizontal(|ui| {
        if analyzer.is_active() {
            if ui.button("Stop queries").clicked() {
                analyzer.stop();
            }
        } else if ui.button("Compare resolvers").clicked() {
            if let Err(message) = analyzer.start() {
                analyzer.status_message = Some(message);
            }
        }
        ui.label(format!("Status: {}", analyzer.state.label()));
    });
    if let Some(message) = &analyzer.status_message {
        ui.colored_label(Color32::LIGHT_RED, message);
    }

    ui.add_space(10.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        for result in &analyzer.results {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.heading(result.resolver.label());
                    ui.label(result.state.label());
                    if let Some(elapsed) = result.elapsed {
                        ui.weak(format!("{:.1} ms", elapsed.as_secs_f64() * 1_000.0));
                    }
                });
                if let QueryState::Error(message) = &result.state {
                    ui.colored_label(Color32::LIGHT_RED, message);
                }
                if !result.answers.is_empty() {
                    ui.separator();
                    ui.columns(3, |columns| {
                        columns[0].strong("Owner");
                        columns[1].strong("Record data");
                        columns[2].strong("TTL");
                    });
                    for answer in &result.answers {
                        ui.columns(3, |columns| {
                            columns[0].label(&answer.owner);
                            columns[1].label(&answer.value);
                            columns[2].label(format!("{} s", answer.ttl_seconds));
                        });
                    }
                }
            });
            ui.add_space(6.0);
        }
        if analyzer.results.is_empty() {
            ui.weak("Choose resolvers and enter a domain, then compare answers.");
        }
    });
}

fn resolver_checkbox(ui: &mut egui::Ui, analyzer: &mut DnsAnalyzer, resolver: ResolverId) {
    let mut selected = analyzer.selected.contains(&resolver);
    if ui.checkbox(&mut selected, resolver.label()).changed() {
        analyzer.toggle_resolver(resolver, selected);
    }
}
