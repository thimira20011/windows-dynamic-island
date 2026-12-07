//! Main `eframe::App` loop coordinating Win32 overlay behavior, hover/click state machine,
//! spring physics stepping, and Dynamic Island UI rendering.

use std::time::{Duration, Instant};

use egui::{Color32, ViewportCommand};

use crate::media::{MediaHandle, spawn_media_listener};
use crate::platform::WindowController;
use crate::spring::IslandAnimation;
use crate::stats::{SharedSystemStats, spawn_stats_poller};
use crate::ui::draw_island;

/// Short delay before contracting after the cursor exits the expanded pill, preventing
/// jittery collapse on accidental edge exits.
const HOVER_LEAVE_GRACE: Duration = Duration::from_millis(160);

pub struct DynamicIslandApp {
    window: WindowController,
    anim: IslandAnimation,
    media: MediaHandle,
    stats: SharedSystemStats,
    started_at: Instant,
    last_frame: Instant,
    pinned: bool,
    suppress_hover_until_exit: bool,
    hover_left_at: Option<Instant>,
}

impl DynamicIslandApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_visuals(&cc.egui_ctx);

        let window = WindowController::from_creation_context(cc);
        let media = spawn_media_listener(cc.egui_ctx.clone());
        let stats = spawn_stats_poller(cc.egui_ctx.clone());
        let now = Instant::now();

        Self {
            window,
            anim: IslandAnimation::new(),
            media,
            stats,
            started_at: now,
            last_frame: now,
            pinned: false,
            suppress_hover_until_exit: false,
            hover_left_at: None,
        }
    }
}

impl eframe::App for DynamicIslandApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;

        // Enforce Win32 HWND_TOPMOST / WS_EX_TOOLWINDOW / top-center y=8px placement idempotently.
        self.window.ensure_configured();

        // Hit-test the global cursor against the current animated pill bounds.
        let hit_margin = if self.anim.is_expanded() { 8.0 } else { 4.0 };
        let hit_rect = self.anim.pill_rect().expand(hit_margin);
        let cursor_pos = self
            .window
            .cursor_pos_in_canvas(&ctx, ctx.pixels_per_point());
        let cursor_over_pill = cursor_pos.is_some_and(|pos| hit_rect.contains(pos));

        if !cursor_over_pill {
            self.suppress_hover_until_exit = false;
        }

        // Only intercept mouse events while the cursor is actually over the pill;
        // let clicks pass through transparent canvas margins to apps underneath.
        self.window.set_mouse_passthrough(!cursor_over_pill);

        // Manage hover grace timer and target expansion state.
        let hover_wants_expand = if cursor_over_pill && !self.suppress_hover_until_exit {
            self.hover_left_at = None;
            true
        } else if self.anim.is_expanded() && !self.pinned && !self.suppress_hover_until_exit {
            let left_at = *self.hover_left_at.get_or_insert(now);
            now.duration_since(left_at) < HOVER_LEAVE_GRACE
        } else {
            self.hover_left_at = None;
            false
        };

        self.anim.set_expanded(self.pinned || hover_wants_expand);
        self.anim.step(dt);

        // Snapshot latest media and system metrics from background workers.
        let media = self.media.snapshot();
        let stats = self
            .stats
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();

        // Draw the Dynamic Island capsule/card directly onto the transparent canvas.
        let time_sec = now.duration_since(self.started_at).as_secs_f64();
        let ui_out = draw_island(ui, &self.anim, &media, &stats, time_sec, self.pinned);

        if let Some(cmd) = ui_out.media_command {
            self.media.send(cmd);
        }

        if ui_out.request_exit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        // Clicking the pill body toggles pinned expansion (without interfering with media controls).
        let primary_clicked = ctx.input(|i| i.pointer.primary_clicked());
        if !ui_out.consumed_click && cursor_over_pill && primary_clicked {
            if self.pinned {
                self.pinned = false;
                self.suppress_hover_until_exit = true;
                self.hover_left_at = None;
                self.anim.set_expanded(false);
            } else {
                self.pinned = true;
                self.suppress_hover_until_exit = false;
                self.anim.set_expanded(true);
            }
        }

        // Adaptive repaint pacing:
        // - Full refresh rate while springs are moving
        // - Smooth ~30 FPS equalizer animation while media is actively playing
        // - Low-power 20 Hz hover polling when settled and idle
        if !self.anim.is_settled() {
            ctx.request_repaint();
        } else if self.hover_left_at.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if media.is_playing() {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }
}

fn configure_visuals(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Color32::TRANSPARENT;
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_stroke = egui::Stroke::NONE;
    visuals.window_shadow = egui::Shadow::NONE;
    ctx.set_visuals(visuals);
}
