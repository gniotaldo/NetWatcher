use crate::app::AppPage;
use crate::shared::models::FeatureStatus;
use eframe::egui;

pub(crate) fn show(
    ui: &mut egui::Ui,
    ping_status: FeatureStatus,
    speed_status: FeatureStatus,
    dns_status: FeatureStatus,
    traffic_status: FeatureStatus,
) {
    ui.heading("Network overview");
    ui.label("Ping Monitor, Speed Test, DNS Analyzer, and Traffic Analyzer are available.");
    ui.add_space(16.0);
    ui.separator();
    ui.add_space(12.0);
    ui.heading("Modules");
    ui.add_space(8.0);

    ui.columns(2, |columns| {
        for (index, page) in AppPage::FEATURES.into_iter().enumerate() {
            let status = match page {
                AppPage::PingMonitor => ping_status,
                AppPage::SpeedTest => speed_status,
                AppPage::DnsAnalyzer => dns_status,
                AppPage::TrafficAnalyzer => traffic_status,
                _ => FeatureStatus::Planned,
            };
            columns[index % 2].group(|ui| {
                ui.heading(page.title());
                ui.label(page.summary());
                ui.add_space(4.0);
                ui.weak(status.label());
            });
        }
    });
}
