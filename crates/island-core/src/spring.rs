//! Sub-stepped 1D damped harmonic oscillator for Dynamic Island spring physics.

/// Sub-step cap for numerical stability across 60 Hz–240 Hz displays.
const MAX_SUBSTEP: f32 = 1.0 / 240.0;
/// Clamp incoming frame delta to avoid instability after OS sleep or thread hitch.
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
    /// Creates a new spring resting at `initial`.
    #[must_use]
    pub const fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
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

    /// Overrides settling tolerances for normalized springs (e.g. `0.0..=1.0`).
    #[must_use]
    pub const fn with_precision(mut self, pos_epsilon: f32, vel_epsilon: f32) -> Self {
        self.pos_epsilon = pos_epsilon;
        self.vel_epsilon = vel_epsilon;
        self
    }

    /// Updates the spring target without clearing current momentum.
    pub fn set_target(&mut self, target: f32) {
        if target.is_finite() {
            self.target = target;
        }
    }

    /// Updates stiffness and damping dynamically (e.g. underdamped expand vs crisp contract).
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

    /// Returns `true` when both position error and velocity are within rest tolerances.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() <= self.pos_epsilon
            && self.velocity.abs() <= self.vel_epsilon
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn underdamped_spring_overshoots_and_settles() {
        let mut s = Spring::new(220.0, 340.0, 26.5);
        s.set_target(680.0);

        let mut peak = 220.0_f32;
        for _ in 0..180 {
            s.step(1.0 / 60.0);
            peak = peak.max(s.value);
        }

        assert!(peak > 680.0);
        assert!(s.is_settled());
        assert!((s.value - 680.0).abs() < 0.01);
    }

    #[test]
    fn spring_ignores_invalid_dt_and_clamps_hitches() {
        let mut s = Spring::new(100.0, 340.0, 26.5);
        s.set_target(300.0);
        s.step(0.0);
        s.step(-2.0);
        s.step(f32::NAN);
        s.step(f32::INFINITY);
        assert!((s.value - 100.0).abs() < f32::EPSILON);

        s.step(5.0);
        assert!(s.value.is_finite());
        assert!(s.value > 100.0 && s.value < 400.0);
    }
}
