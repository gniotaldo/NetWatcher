use crate::features::dns::{self, DnsAnalyzer};
use crate::features::ping::{self, PingMonitor};
use crate::features::speedtest::{self, SpeedTest};
use crate::shared::models::{FeatureId, FeatureStatus};
use crate::ui::{dashboard, feature_page, navigation};
use eframe::egui;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AppPage {
    Dashboard,
    PingMonitor,
    SpeedTest,
    DnsAnalyzer,
    TrafficAnalyzer,
}

impl Default for AppPage {
    fn default() -> Self {
        Self::Dashboard
    }
}

impl AppPage {
    pub(crate) const NAV_ITEMS: [Self; 5] = [
        Self::Dashboard,
        Self::PingMonitor,
        Self::SpeedTest,
        Self::DnsAnalyzer,
        Self::TrafficAnalyzer,
    ];

    pub(crate) const FEATURES: [Self; 4] = [
        Self::PingMonitor,
        Self::SpeedTest,
        Self::DnsAnalyzer,
        Self::TrafficAnalyzer,
    ];

    pub(crate) const fn title(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::PingMonitor => "Ping Monitor",
            Self::SpeedTest => "Speed Test",
            Self::DnsAnalyzer => "DNS Analyzer",
            Self::TrafficAnalyzer => "Traffic Analyzer",
        }
    }

    pub(crate) const fn summary(self) -> &'static str {
        match self {
            Self::Dashboard => "Network overview",
            Self::PingMonitor => "Monitor latency, jitter, and packet loss.",
            Self::SpeedTest => "Measure download and upload throughput.",
            Self::DnsAnalyzer => "Compare DNS resolvers and records.",
            Self::TrafficAnalyzer => "Inspect active connections and process usage.",
        }
    }

    pub(crate) const fn feature_id(self) -> Option<FeatureId> {
        match self {
            Self::Dashboard => None,
            Self::PingMonitor => Some(FeatureId::Ping),
            Self::SpeedTest => Some(FeatureId::SpeedTest),
            Self::DnsAnalyzer => Some(FeatureId::Dns),
            Self::TrafficAnalyzer => Some(FeatureId::Traffic),
        }
    }
}

#[derive(Default)]
pub(crate) struct NetWatcherApp {
    selected_page: AppPage,
    ping_monitor: PingMonitor,
    dns_analyzer: DnsAnalyzer,
    speed_test: SpeedTest,
}

impl eframe::App for NetWatcherApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.ping_monitor.poll();
        self.dns_analyzer.poll();
        self.speed_test.poll();
        if self.ping_monitor.is_active()
            || self.dns_analyzer.is_active()
            || self.speed_test.is_active()
        {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }

        egui::Panel::left("main_navigation")
            .default_size(210.0)
            .resizable(false)
            .show(ui, |ui| navigation::show(ui, &mut self.selected_page));

        egui::CentralPanel::default().show(ui, |ui| match self.selected_page {
            AppPage::Dashboard => dashboard::show(
                ui,
                self.ping_monitor.status,
                self.speed_test.feature_status(),
                self.dns_analyzer.feature_status(),
            ),
            AppPage::PingMonitor => ping::view::show(ui, &mut self.ping_monitor),
            AppPage::DnsAnalyzer => dns::view::show(ui, &mut self.dns_analyzer),
            AppPage::SpeedTest => speedtest::view::show(ui, &mut self.speed_test),
            page => {
                let Some(feature_id) = page.feature_id() else {
                    return;
                };
                feature_page::show(ui, feature_id, page.summary(), FeatureStatus::Planned);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{AppPage, NetWatcherApp};
    use crate::shared::models::FeatureId;

    #[test]
    fn application_opens_on_dashboard() {
        assert_eq!(NetWatcherApp::default().selected_page, AppPage::Dashboard);
    }

    #[test]
    fn navigation_contains_each_planned_feature_once() {
        let feature_pages: Vec<_> = AppPage::NAV_ITEMS
            .into_iter()
            .filter_map(AppPage::feature_id)
            .collect();

        assert_eq!(
            feature_pages,
            vec![
                FeatureId::Ping,
                FeatureId::SpeedTest,
                FeatureId::Dns,
                FeatureId::Traffic,
            ]
        );
    }
}
