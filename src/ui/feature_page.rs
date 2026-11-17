use crate::app::AppPage;
use crate::shared::models::FeatureStatus;
use eframe::egui;

pub(crate) fn show(ui: &mut egui::Ui, page: AppPage, status: FeatureStatus) {
    ui.heading(page.title());
    ui.label(page.summary());
    ui.add_space(16.0);
    ui.separator();
    ui.add_space(12.0);

    ui.group(|ui| {
        ui.strong(status.label());
        ui.label("This analyzer has no monitoring behavior yet.");
    });
}
