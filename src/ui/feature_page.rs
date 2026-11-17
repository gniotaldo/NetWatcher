use crate::shared::models::{FeatureId, FeatureStatus};
use eframe::egui;

pub(crate) fn show(ui: &mut egui::Ui, feature: FeatureId, summary: &str, status: FeatureStatus) {
    ui.heading(feature.title());
    ui.label(summary);
    ui.add_space(16.0);
    ui.separator();
    ui.add_space(12.0);

    ui.group(|ui| {
        ui.strong(status.label());
        ui.label("This analyzer has no monitoring behavior yet.");
    });
}
