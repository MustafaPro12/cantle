//! Motion: easing curves, springs, animated values, keyframes and stagger.
//!
//! The engine is clock-agnostic: callers advance it with `Ui::tick(dt_ms)`.
//! All durations are in milliseconds and all easing inputs are normalized to
//! `0.0..=1.0` (springs and elastic curves may overshoot outside that range on
//! the output side, which is exactly what makes them feel alive).
//!
//! ```no_run
//! use cantle_ui_core::*;
//!
//! let mut fade = Animated::new(0.0f32);
//! fade.set_easing(Easing::CubicBezier(0.2, 0.8, 0.2, 1.0));
//! fade.to(1.0, 240.0);
//! while fade.tick(16.0) {}
//! assert_eq!(*fade.value(), 1.0);
//! ```

use crate::render_cmd::Transform;
use crate::theme::Color;

/// Easing curve for a transition.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Easing {
    /// Constant speed.
    #[default]
    Linear,
    /// Slow start (quadratic in).
    EaseIn,
    /// Slow end (quadratic out).
    EaseOut,
    /// Slow start and end (cubic smoothstep).
    EaseInOut,
    /// CSS `cubic-bezier(x1, y1, x2, y2)` with `x1`/`x2` in `0..=1`.
    CubicBezier(f32, f32, f32, f32),
    /// Damped harmonic oscillator. `stiffness` (k), `damping` (c) and `mass`
    /// (m); lower damping overshoots more, higher stiffness snaps faster.
    Spring { stiffness: f32, damping: f32, mass: f32 },
    /// Ease-out bounce (3 decaying hops).
    Bounce,
    /// Ease-out elastic with decaying oscillation.
    Elastic,
}

impl Easing {
    /// Evaluate the curve at normalized time `t` (`0..=1`).
    pub fn ease(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear => t,
            Easing::EaseIn => t * t,
            Easing::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Easing::EaseInOut => t * t * (3.0 - 2.0 * t),
            Easing::CubicBezier(x1, y1, x2, y2) => cubic_bezier(x1, y1, x2, y2, t),
            Easing::Spring { stiffness, damping, mass } => spring_ease(stiffness, damping, mass, t),
            Easing::Bounce => bounce_out(t),
            Easing::Elastic => elastic_out(t),
        }
    }

    /// Is this easing guaranteed to stay inside `0..=1` (no overshoot)?
    pub fn is_monotonic(self) -> bool {
        !matches!(self, Easing::Spring { .. } | Easing::Elastic)
    }
}

/// CSS-style cubic bezier easing: solve x(s) = t for s, return y(s).
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let x1 = x1.clamp(0.0, 1.0);
    let x2 = x2.clamp(0.0, 1.0);
    if (x1 - y1).abs() < 1e-6 && (x2 - y2).abs() < 1e-6 {
        return t;
    }
    let sample_x = |s: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * x1 + 3.0 * (1.0 - s) * s * s * x2 + s * s * s;
    let sample_y = |s: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * y1 + 3.0 * (1.0 - s) * s * s * y2 + s * s * s;
    // Newton iterations with a bisection fallback for flat regions.
    let mut s = t;
    for _ in 0..8 {
        let x = sample_x(s) - t;
        if x.abs() < 1e-5 {
            return sample_y(s);
        }
        let dx = 3.0 * (1.0 - s) * (1.0 - s) * x1 + 6.0 * (1.0 - s) * s * (x2 - x1) + 3.0 * s * s * (1.0 - x2);
        if dx.abs() < 1e-6 {
            break;
        }
        s = (s - x / dx).clamp(0.0, 1.0);
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        s = (lo + hi) * 0.5;
        if sample_x(s) < t {
            lo = s;
        } else {
            hi = s;
        }
    }
    sample_y((lo + hi) * 0.5)
}

/// Normalized spring easing: evaluates the damped oscillator's step response
/// over a horizon where the motion has effectively settled.
fn spring_ease(stiffness: f32, damping: f32, mass: f32, t: f32) -> f32 {
    let k = stiffness.max(1e-3);
    let m = mass.max(1e-3);
    let c = damping.max(0.0);
    let omega0 = (k / m).sqrt();
    let zeta = c / (2.0 * (k * m).sqrt());
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    // Settling horizon: ~4 time constants for underdamped, or the slower
    // exponential for overdamped systems.
    let horizon = if zeta < 1.0 {
        4.0 / (zeta.max(0.05) * omega0)
    } else {
        4.0 / ((zeta - (zeta * zeta - 1.0).sqrt()).max(0.05) * omega0)
    }
    .clamp(0.05, 8.0);
    let tau = t * horizon;
    if zeta < 0.999 {
        let omega_d = omega0 * (1.0 - zeta * zeta).sqrt();
        let e = (-zeta * omega0 * tau).exp();
        1.0 - e * ((omega_d * tau).cos() + (zeta * omega0 / omega_d) * (omega_d * tau).sin())
    } else if zeta <= 1.001 {
        let e = (-omega0 * tau).exp();
        1.0 - e * (1.0 + omega0 * tau)
    } else {
        let s = (zeta * zeta - 1.0).sqrt();
        let r1 = -omega0 * (zeta - s);
        let r2 = -omega0 * (zeta + s);
        let c2 = -r1 / (r2 - r1);
        let c1 = 1.0 - c2;
        1.0 - (c1 * (r1 * tau).exp() + c2 * (r2 * tau).exp())
    }
}

fn bounce_out(t: f32) -> f32 {
    const N: f32 = 7.5625;
    const D: f32 = 2.75;
    if t < 1.0 / D {
        N * t * t
    } else if t < 2.0 / D {
        let t = t - 1.5 / D;
        N * t * t + 0.75
    } else if t < 2.5 / D {
        let t = t - 2.25 / D;
        N * t * t + 0.9375
    } else {
        let t = t - 2.625 / D;
        N * t * t + 0.984375
    }
}

fn elastic_out(t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let c4 = (2.0 * std::f32::consts::PI) / 3.0;
    2.0f32.powf(-10.0 * t) * ((t * 10.0 - 0.75) * c4).sin() + 1.0
}

/// A value that can be interpolated.
pub trait Animatable: Clone + PartialEq {
    /// Interpolate from `self` to `other` at `t` (`0..=1`; may overshoot for
    /// spring/elastic easings).
    fn lerp(&self, other: &Self, t: f32) -> Self;
}

impl Animatable for f32 {
    fn lerp(&self, other: &Self, t: f32) -> f32 {
        *self + (*other - *self) * t
    }
}

impl Animatable for Color {
    fn lerp(&self, other: &Self, t: f32) -> Color {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8;
        Color { r: m(self.r, other.r), g: m(self.g, other.g), b: m(self.b, other.b), a: m(self.a, other.a) }
    }
}

impl Animatable for Transform {
    fn lerp(&self, other: &Self, t: f32) -> Transform {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Transform {
            a: m(self.a, other.a),
            b: m(self.b, other.b),
            c: m(self.c, other.c),
            d: m(self.d, other.d),
            e: m(self.e, other.e),
            f: m(self.f, other.f),
        }
    }
}

impl Animatable for (f32, f32) {
    fn lerp(&self, other: &Self, t: f32) -> (f32, f32) {
        (self.0 + (other.0 - self.0) * t, self.1 + (other.1 - self.1) * t)
    }
}

/// A transition configuration attached to a [`crate::Style`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Transition {
    /// Duration in milliseconds.
    pub duration_ms: f32,
    pub easing: Easing,
    /// Delay before the transition starts, in milliseconds.
    pub delay_ms: f32,
}

impl Default for Transition {
    fn default() -> Transition {
        Transition { duration_ms: 180.0, easing: Easing::EaseOut, delay_ms: 0.0 }
    }
}

impl Transition {
    /// Transition with a duration and the default ease-out curve.
    pub fn new(duration_ms: f32) -> Transition {
        Transition { duration_ms, ..Transition::default() }
    }
    pub fn easing(mut self, easing: Easing) -> Transition {
        self.easing = easing;
        self
    }
    pub fn delay(mut self, delay_ms: f32) -> Transition {
        self.delay_ms = delay_ms;
        self
    }
}

/// An animatable value with a target and a running transition.
#[derive(Clone, Debug, PartialEq)]
pub struct Animated<T: Animatable> {
    value: T,
    from: T,
    to: T,
    elapsed: f32,
    duration: f32,
    delay: f32,
    easing: Easing,
    active: bool,
}

impl<T: Animatable> Animated<T> {
    /// Start at `value`, at rest.
    pub fn new(value: T) -> Animated<T> {
        Animated {
            value: value.clone(),
            from: value.clone(),
            to: value,
            elapsed: 0.0,
            duration: 0.0,
            delay: 0.0,
            easing: Easing::Linear,
            active: false,
        }
    }

    /// Current interpolated value.
    pub fn value(&self) -> &T {
        &self.value
    }

    /// Target value.
    pub fn target(&self) -> &T {
        &self.to
    }

    /// Jump to `value` immediately and cancel any running animation.
    pub fn set(&mut self, value: T) {
        self.value = value.clone();
        self.from = value.clone();
        self.to = value;
        self.active = false;
        self.elapsed = 0.0;
    }

    /// Animate to `target` over `duration_ms` (0 = jump immediately).
    pub fn to(&mut self, target: T, duration_ms: f32) -> &mut Animated<T> {
        self.to = target;
        self.from = self.value.clone();
        self.duration = duration_ms.max(0.0);
        self.elapsed = 0.0;
        self.delay = 0.0;
        self.active = self.duration > 0.0 && self.from != self.to;
        if !self.active {
            self.value = self.to.clone();
        }
        self
    }

    /// Set the easing curve used by subsequent [`Animated::to`] calls.
    pub fn easing(mut self, easing: Easing) -> Animated<T> {
        self.easing = easing;
        self
    }

    /// Mutable access to the easing curve.
    pub fn set_easing(&mut self, easing: Easing) {
        self.easing = easing;
    }

    /// Delay before the next animation starts.
    pub fn delay(mut self, delay_ms: f32) -> Animated<T> {
        self.delay = delay_ms.max(0.0);
        self
    }

    /// Finish the running animation immediately (jump to the target).
    pub fn snap(&mut self) {
        self.value = self.to.clone();
        self.active = false;
        self.elapsed = self.duration;
    }

    /// Is an animation currently running?
    pub fn is_animating(&self) -> bool {
        self.active
    }

    /// Normalized progress in `0..=1`.
    pub fn progress(&self) -> f32 {
        if self.duration <= 0.0 {
            1.0
        } else {
            (self.elapsed / self.duration).clamp(0.0, 1.0)
        }
    }

    /// Advance by `dt_ms`. Returns `true` while still animating.
    pub fn tick(&mut self, dt_ms: f32) -> bool {
        if !self.active {
            return false;
        }
        let dt = dt_ms.max(0.0);
        if self.delay > 0.0 {
            if dt < self.delay {
                self.delay -= dt;
                return true;
            }
            self.elapsed += dt - self.delay;
            self.delay = 0.0;
        } else {
            self.elapsed += dt;
        }
        let t = (self.elapsed / self.duration).clamp(0.0, 1.0);
        let e = self.easing.ease(t);
        self.value = self.from.lerp(&self.to, e);
        if t >= 1.0 {
            self.value = self.to.clone();
            self.active = false;
            return false;
        }
        true
    }
}

/// One keyframe of a [`Keyframes`] track. `at` is normalized `0..=1`.
#[derive(Clone, Debug, PartialEq)]
pub struct Keyframe<T> {
    pub at: f32,
    pub value: T,
}

/// A keyframed track over a single value.
#[derive(Clone, Debug, PartialEq)]
pub struct Keyframes<T: Animatable> {
    pub duration_ms: f32,
    pub frames: Vec<Keyframe<T>>,
    pub easing: Easing,
}

impl<T: Animatable> Keyframes<T> {
    /// Empty track with a duration.
    pub fn new(duration_ms: f32) -> Keyframes<T> {
        Keyframes { duration_ms, frames: Vec::new(), easing: Easing::Linear }
    }

    /// Add a keyframe at normalized position `at` (`0..=1`).
    pub fn frame(mut self, at: f32, value: T) -> Keyframes<T> {
        self.frames.push(Keyframe { at: at.clamp(0.0, 1.0), value });
        self.frames.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
        self
    }

    pub fn easing(mut self, easing: Easing) -> Keyframes<T> {
        self.easing = easing;
        self
    }

    /// Sample the track at normalized time `t` (`0..=1`).
    pub fn sample(&self, t: f32) -> Option<T> {
        if self.frames.is_empty() {
            return None;
        }
        let t = t.clamp(0.0, 1.0);
        if t <= self.frames[0].at {
            return Some(self.frames[0].value.clone());
        }
        for pair in self.frames.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if t <= b.at {
                let span = (b.at - a.at).max(1e-6);
                let local = self.easing.ease((t - a.at) / span);
                return Some(a.value.lerp(&b.value, local));
            }
        }
        Some(self.frames[self.frames.len() - 1].value.clone())
    }

    /// Sample at absolute time `elapsed_ms` (clamped to the track duration).
    pub fn sample_at_ms(&self, elapsed_ms: f32) -> Option<T> {
        let t = if self.duration_ms <= 0.0 { 1.0 } else { elapsed_ms / self.duration_ms };
        self.sample(t)
    }
}

/// Stagger helper: maps an item index to a delay in milliseconds.
///
/// ```text
/// delay(i) = base_delay + i * step_ms   (capped at max_delay)
/// ```
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stagger {
    pub step_ms: f32,
    pub base_delay_ms: f32,
    pub max_delay_ms: f32,
}

impl Stagger {
    pub fn new(step_ms: f32) -> Stagger {
        Stagger { step_ms, base_delay_ms: 0.0, max_delay_ms: f32::MAX }
    }
    pub fn base(mut self, base_delay_ms: f32) -> Stagger {
        self.base_delay_ms = base_delay_ms;
        self
    }
    pub fn max(mut self, max_delay_ms: f32) -> Stagger {
        self.max_delay_ms = max_delay_ms;
        self
    }
    /// Delay for item `index`.
    pub fn delay(&self, index: usize) -> f32 {
        (self.base_delay_ms + self.step_ms * index as f32).min(self.max_delay_ms)
    }
    /// Progress of item `index` after `elapsed_ms` of the group animation.
    pub fn progress(&self, index: usize, elapsed_ms: f32, duration_ms: f32) -> f32 {
        let d = self.delay(index);
        if duration_ms <= 0.0 {
            return if elapsed_ms >= d { 1.0 } else { 0.0 };
        }
        ((elapsed_ms - d) / duration_ms).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_endpoints_and_ranges() {
        let easings = [
            Easing::Linear,
            Easing::EaseIn,
            Easing::EaseOut,
            Easing::EaseInOut,
            Easing::CubicBezier(0.2, 0.8, 0.2, 1.0),
            Easing::Spring { stiffness: 180.0, damping: 18.0, mass: 1.0 },
            Easing::Bounce,
            Easing::Elastic,
        ];
        for e in easings {
            assert!(e.ease(0.0).abs() < 1e-4, "{e:?} start {}", e.ease(0.0));
            assert!((e.ease(1.0) - 1.0).abs() < 1e-4, "{e:?} end {}", e.ease(1.0));
            let mid = e.ease(0.5);
            assert!(mid.is_finite());
        }
        assert!((Easing::EaseIn.ease(0.5) - 0.25).abs() < 1e-6);
        assert!((Easing::EaseOut.ease(0.5) - 0.75).abs() < 1e-6);
        assert!((Easing::EaseInOut.ease(0.25) - 0.15625).abs() < 1e-6);
    }

    #[test]
    fn cubic_bezier_matches_css_reference() {
        // ease-in-out cubic-bezier(0.42, 0, 0.58, 1) is symmetric around 0.5.
        let e = Easing::CubicBezier(0.42, 0.0, 0.58, 1.0);
        assert!((e.ease(0.5) - 0.5).abs() < 1e-3);
        assert!(e.ease(0.25) < 0.25);
        assert!(e.ease(0.75) > 0.75);
        let linear = Easing::CubicBezier(0.25, 0.25, 0.75, 0.75);
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            assert!((linear.ease(t) - t).abs() < 1e-3);
        }
    }

    #[test]
    fn spring_overshoots_and_settles() {
        let spring = Easing::Spring { stiffness: 220.0, damping: 12.0, mass: 1.0 };
        let peak = (1..100).map(|i| spring.ease(i as f32 / 100.0)).fold(0.0f32, f32::max);
        assert!(peak > 1.05, "underdamped spring should overshoot, peak {peak}");
        assert!((spring.ease(1.0) - 1.0).abs() < 1e-6);
        let critical = Easing::Spring { stiffness: 200.0, damping: 28.3, mass: 1.0 };
        let p2 = (1..100).map(|i| critical.ease(i as f32 / 100.0)).fold(0.0f32, f32::max);
        assert!(p2 <= 1.02, "critically damped spring should barely overshoot, got {p2}");
        assert!(!Easing::Spring { stiffness: 1.0, damping: 1.0, mass: 1.0 }.is_monotonic());
    }

    #[test]
    fn bounce_and_elastic_stay_playful() {
        assert!((Easing::Bounce.ease(0.0)).abs() < 1e-6);
        assert!((Easing::Bounce.ease(1.0) - 1.0).abs() < 1e-6);
        let b = Easing::Bounce;
        assert!(b.ease(0.5) < 0.95 && b.ease(0.5) > 0.0);
        let el = Easing::Elastic;
        let peak = (1..100).map(|i| el.ease(i as f32 / 100.0)).fold(0.0f32, f32::max);
        assert!(peak > 1.0, "elastic overshoots");
    }

    #[test]
    fn animated_f32_transitions() {
        let mut a = Animated::new(0.0f32);
        assert!(!a.is_animating());
        a.to(100.0, 100.0);
        a.set_easing(Easing::Linear);
        assert!(a.is_animating());
        assert!(a.tick(50.0));
        assert!((a.value() - &50.0).abs() < 1e-3);
        assert!(!a.tick(50.0));
        assert_eq!(*a.value(), 100.0);
        assert!(!a.is_animating());
        // zero duration jumps
        a.to(0.0, 0.0);
        assert_eq!(*a.value(), 0.0);
        // delay
        let mut b = Animated::new(0.0f32);
        b.to(10.0, 100.0);
        b.delay = 50.0;
        assert!(b.tick(25.0));
        assert_eq!(*b.value(), 0.0);
        assert!(b.tick(75.0));
        assert!((b.value() - &5.0).abs() < 1e-3);
        b.snap();
        assert_eq!(*b.value(), 10.0);
        assert!(!b.is_animating());
    }

    #[test]
    fn animated_color_and_transform() {
        let mut c = Animated::new(Color::rgb(0, 0, 0));
        c.to(Color::rgb(100, 200, 50), 10.0);
        c.set_easing(Easing::Linear);
        c.tick(5.0);
        assert_eq!(*c.value(), Color::rgb(50, 100, 25));
        let mut t = Animated::new(Transform::identity());
        t.to(Transform::translate(10.0, 20.0), 10.0);
        t.set_easing(Easing::Linear);
        t.tick(5.0);
        assert!((t.value().e - 5.0).abs() < 1e-4 && (t.value().f - 10.0).abs() < 1e-4);
    }

    #[test]
    fn keyframes_sample_across_track() {
        let track = Keyframes::new(1000.0)
            .frame(0.0, 0.0f32)
            .frame(0.5, 100.0f32)
            .frame(1.0, 0.0f32)
            .easing(Easing::Linear);
        assert_eq!(track.sample(0.0), Some(0.0));
        assert_eq!(track.sample(0.5), Some(100.0));
        assert_eq!(track.sample(1.0), Some(0.0));
        assert!((track.sample(0.25).unwrap() - 50.0).abs() < 1e-3);
        assert!((track.sample_at_ms(750.0).unwrap() - 50.0).abs() < 1e-3);
        let empty: Keyframes<f32> = Keyframes::new(100.0);
        assert_eq!(empty.sample(0.5), None);
    }

    #[test]
    fn stagger_delays_and_progress() {
        let s = Stagger::new(40.0).base(20.0).max(100.0);
        assert_eq!(s.delay(0), 20.0);
        assert_eq!(s.delay(1), 60.0);
        assert_eq!(s.delay(10), 100.0);
        assert_eq!(s.progress(0, 0.0, 200.0), 0.0);
        assert_eq!(s.progress(0, 120.0, 200.0), 0.5);
        assert_eq!(s.progress(1, 120.0, 200.0), 0.3);
        assert_eq!(s.progress(5, 1000.0, 200.0), 1.0);
    }
}
