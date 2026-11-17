use crate::app::AppPage;
use eframe::egui;

pub(crate) fn show(ui: &mut egui::Ui, selected_page: &mut AppPage) {
    ui.vertical(|ui| {
        ui.heading("NetWatcher");
        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        for page in AppPage::NAV_ITEMS {
            if ui
                .selectable_label(*selected_page == page, page.title())
                .clicked()
            {
                *selected_page = page;
            }
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.weak("Windows desktop app");
            ui.weak("Project shell");
        });
    });
}
