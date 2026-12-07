//! Damped harmonic oscillator spring physics for smooth Dynamic Island animations.

/// Compact pill width in logical pixels.
pub const COMPACT_WIDTH: f32 = 180.0;
/// Compact pill height in logical pixels.
pub const COMPACT_HEIGHT: f32 = 36.0;
/// Compact pill corner radius (full capsule).
pub const COMPACT_RADIUS: f32 = 18.0;

/// Expanded media/status card width in logical pixels.
pub const EXPANDED_WIDTH: f32 = 360.0;
/// Expanded media/status card height in logical pixels.
pub const EXPANDED_HEIGHT: f32 = 96.0;
/// Expanded card corner radius in logical pixels.
pub const EXPANDED_RADIUS: f32 = 24.0;

/// Fixed transparent overlay canvas size (logical pixels).
/// Sized generously around the expanded card to accommodate spring overshoot and soft drop shadow
/// without ever resizing the Win32 swapchain during animation.
pub const CANVAS_WIDTH: f32 = 420.0;
pub const CANVAS_HEIGHT: f32 = 140.0;

/// Vertical distance from the top edge of the primary monitor (logical pixels).
#[cfg_attr(not(windows), allow(dead_code))]
pub const TOP_MARGIN_PX: f32 = 8.0;

/// Sub-step cap for numerical stability across variable monitor refresh rates.
const MAX_SUBSTEP: f32 = 1.0 / 240.0;
/// Clamp incoming frame delta to avoid huge jumps after sleep/pause.
const MAX_FRAME_DT: f32 = 1.0 / 20.0;

/// Single 1D damped harmonic oscillator (`m = 1`).
#[derive(Debug, Clone)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
    pos_epsilon: f32,
    vel_epsilon: f32,
}

impl Spring {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness,
            damping,
            pos_epsilon: 0.05,
            vel_epsilon: 0.5,
        }
    }

    pub fn with_precision(mut self, pos_epsilon: f32, vel_epsilon: f32) -> Self {
        self.pos_epsilon = pos_epsilon;
        self.vel_epsilon = vel_epsilon;
        self
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn set_params(&mut self, stiffness: f32, damping: f32) {
        self.stiffness = stiffness;
        self.damping = damping;
    }

    /// Advances the spring simulation by `dt` seconds using sub-stepped semi-implicit Euler.
    pub fn step(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return;
        }

        let mut remaining = dt.min(MAX_FRAME_DT);
        while remaining > 0.0 {
            let h = remaining.min(MAX_SUBSTEP);
            let displacement = self.value - self.target;
            let accel = -self.stiffness * displacement - self.damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
            remaining -= h;
        }

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
        }
    }

    /// Returns true when the spring is effectively at rest at its target.
    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() <= self.pos_epsilon
            && self.velocity.abs() <= self.vel_epsilon
    }
}

/// Coordinates all animated visual properties of the Dynamic Island pill.
#[derive(Debug, Clone)]
pub struct IslandAnimation {
    pub width: Spring,
    pub height: Spring,
    pub corner_radius: Spring,
    /// Normalized 0..1 progress used to cross-fade compact and expanded UI layouts.
    pub expand_progress: Spring,
    expanded: bool,
}

impl Default for IslandAnimation {
    fn default() -> Self {
        Self::new()
    }
}

impl IslandAnimation {
    // Expand: slightly underdamped (zeta ~ 0.72) for a crisp, lively Dynamic Island bounce.
    const EXPAND_STIFFNESS: f32 = 340.0;
    const EXPAND_DAMPING: f32 = 26.5;

    // Contract: near-critically damped (zeta ~ 0.90) so closing snaps cleanly without wobble.
    const CONTRACT_STIFFNESS: f32 = 380.0;
    const CONTRACT_DAMPING: f32 = 35.0;

    pub fn new() -> Self {
        Self {
            width: Spring::new(COMPACT_WIDTH, Self::EXPAND_STIFFNESS, Self::EXPAND_DAMPING),
            height: Spring::new(COMPACT_HEIGHT, Self::EXPAND_STIFFNESS, Self::EXPAND_DAMPING),
            corner_radius: Spring::new(
                COMPACT_RADIUS,
                Self::EXPAND_STIFFNESS,
                Self::EXPAND_DAMPING,
            ),
            expand_progress: Spring::new(0.0, Self::EXPAND_STIFFNESS, Self::EXPAND_DAMPING)
                .with_precision(0.002, 0.01),
            expanded: false,
        }
    }

    pub fn set_expanded(&mut self, expanded: bool) {
        if self.expanded == expanded {
            return;
        }
        self.expanded = expanded;

        let (k, c) = if expanded {
            (Self::EXPAND_STIFFNESS, Self::EXPAND_DAMPING)
        } else {
            (Self::CONTRACT_STIFFNESS, Self::CONTRACT_DAMPING)
        };

        self.width.set_params(k, c);
        self.height.set_params(k, c);
        self.corner_radius.set_params(k, c);
        self.expand_progress.set_params(k, c);

        if expanded {
            self.width.set_target(EXPANDED_WIDTH);
            self.height.set_target(EXPANDED_HEIGHT);
            self.corner_radius.set_target(EXPANDED_RADIUS);
            self.expand_progress.set_target(1.0);
        } else {
            self.width.set_target(COMPACT_WIDTH);
            self.height.set_target(COMPACT_HEIGHT);
            self.corner_radius.set_target(COMPACT_RADIUS);
            self.expand_progress.set_target(0.0);
        }
    }

    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    pub fn step(&mut self, dt: f32) {
        self.width.step(dt);
        self.height.step(dt);
        self.corner_radius.step(dt);
        self.expand_progress.step(dt);
    }

    pub fn is_settled(&self) -> bool {
        self.width.is_settled()
            && self.height.is_settled()
            && self.corner_radius.is_settled()
            && self.expand_progress.is_settled()
    }

    /// Current animated pill bounds in canvas-local logical coordinates.
    /// Horizontally centered in the canvas and anchored cleanly near the top edge.
    pub fn pill_rect(&self) -> egui::Rect {
        let w = self.width.value.clamp(COMPACT_WIDTH * 0.85, CANVAS_WIDTH - 16.0);
        let h = self.height.value.clamp(COMPACT_HEIGHT * 0.85, CANVAS_HEIGHT - 16.0);
        let left = (CANVAS_WIDTH - w) * 0.5;
        let top = 0.0; // Flush with the y=8px overlay top edge; soft shadows cast downward only
        egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(w, h))
    }

    /// Current corner radius clamped so it never exceeds half the pill height.
    pub fn clamped_radius(&self) -> f32 {
        let max_r = self.height.value.max(1.0) * 0.5;
        self.corner_radius.value.clamp(8.0, max_r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_expands_with_subtle_overshoot_and_settles() {
        let mut anim = IslandAnimation::new();
        assert!(anim.is_settled());
        assert_eq!(anim.width.value, COMPACT_WIDTH);

        anim.set_expanded(true);
        assert!(!anim.is_settled());

        let mut max_width = COMPACT_WIDTH;
        for _ in 0..120 {
            anim.step(1.0 / 60.0);
            if anim.width.value > max_width {
                max_width = anim.width.value;
            }
        }

        // Underdamped spring should briefly overshoot the target width slightly.
        assert!(max_width > EXPANDED_WIDTH);
        assert!(max_width < CANVAS_WIDTH);
        assert!(anim.is_settled());
        assert!((anim.width.value - EXPANDED_WIDTH).abs() < 0.01);
        assert!((anim.height.value - EXPANDED_HEIGHT).abs() < 0.01);
        assert!((anim.expand_progress.value - 1.0).abs() < 0.01);
    }

    #[test]
    fn spring_contracts_smoothly_back_to_compact() {
        let mut anim = IslandAnimation::new();
        anim.set_expanded(true);
        for _ in 0..120 {
            anim.step(1.0 / 60.0);
        }
        assert!(anim.is_settled());

        anim.set_expanded(false);
        for _ in 0..120 {
            anim.step(1.0 / 60.0);
        }

        assert!(anim.is_settled());
        assert!((anim.width.value - COMPACT_WIDTH).abs() < 0.01);
        assert!((anim.height.value - COMPACT_HEIGHT).abs() < 0.01);
        assert!((anim.expand_progress.value - 0.0).abs() < 0.01);
    }

    #[test]
    fn spring_handles_extreme_or_invalid_dt_safely() {
        let mut s = Spring::new(180.0, 340.0, 26.5);
        s.set_target(360.0);
        s.step(0.0);
        s.step(-1.0);
        s.step(f32::NAN);
        s.step(f32::INFINITY);
        assert_eq!(s.value, 180.0);

        // Large hitch frame is clamped safely without exploding.
        s.step(5.0);
        assert!(s.value.is_finite());
        assert!(s.value > 180.0 && s.value < 500.0);
    }
}
