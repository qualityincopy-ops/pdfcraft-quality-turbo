//! Quality Turbo: upstream update checks deliberately disabled.
use crate::PdfCraftApp;
pub const RELEASES_PAGE: &str = "https://github.com/storytold/pdfcraft/releases";
impl PdfCraftApp {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_startup_update_check(&mut self, _on: bool) {
        self.startup_check = false;
        self.update_check_at_start = false;
    }
    pub fn check_for_updates(&mut self) {}
    pub(crate) fn update_logic(&mut self, _ctx: &egui::Context) {}
}
