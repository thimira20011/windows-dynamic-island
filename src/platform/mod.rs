//! Platform-specific window management (always-on-top, taskbar hiding, positioning, click-through).

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::WindowController;

#[cfg(not(windows))]
pub struct WindowController {
    passthrough: bool,
}

#[cfg(not(windows))]
impl WindowController {
    pub fn from_creation_context(_cc: &eframe::CreationContext<'_>) -> Self {
        Self { passthrough: false }
    }

    pub fn ensure_configured(&mut self) {}

    pub fn set_mouse_passthrough(&mut self, passthrough: bool) {
        self.passthrough = passthrough;
    }

    pub fn cursor_pos_in_canvas(
        &self,
        ctx: &egui::Context,
        _pixels_per_point: f32,
    ) -> Option<egui::Pos2> {
        ctx.input(|i| i.pointer.hover_pos())
    }
}
