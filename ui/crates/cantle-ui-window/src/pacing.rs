//! Frame pacing for the window loop.
//!
//! The loop wakes up for exactly two reasons: input arrived, or an animation
//! is running and the next display refresh is due. [`Pacing`] decides both:
//!
//! * [`Pacing::begin_frame`] returns the time since the previous frame
//!   (`dt`), clamped so that a stalled window does not fast-forward
//!   animations by seconds.
//! * [`Pacing::next_wake`] tells the event loop whether to draw *now*, to
//!   sleep until a deadline ([`NextWake::At`]), or to block until the next
//!   input ([`NextWake::Idle`]) — the "idle means idle" rule: a static screen
//!   with no input costs zero frames per second.

/// Largest `dt` handed to the engine, in milliseconds. A window that was
/// hidden, suspended or blocked for longer than this resumes smoothly instead
/// of jumping ahead.
pub const MAX_DT_MS: f32 = 250.0;

/// Default refresh rate used when the platform does not report one.
pub const DEFAULT_REFRESH_HZ: f64 = 60.0;

/// When the event loop should draw next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NextWake {
    /// Input is pending: draw as soon as possible.
    Now,
    /// An animation is running: draw at this wall-clock time (milliseconds,
    /// same clock as [`Pacing::begin_frame`]).
    At(f64),
    /// Nothing to do: sleep until the next input event.
    Idle,
}

/// Frame timer and idle policy of one window.
#[derive(Clone, Debug)]
pub struct Pacing {
    interval_ms: f64,
    last_frame_ms: Option<f64>,
    pending_input: bool,
    frames: u64,
    idle_skips: u64,
}

impl Pacing {
    /// `refresh_hz` is the display refresh rate (0 or NaN falls back to 60 Hz).
    pub fn new(refresh_hz: f64) -> Pacing {
        let hz = if refresh_hz.is_finite() && refresh_hz >= 1.0 { refresh_hz } else { DEFAULT_REFRESH_HZ };
        Pacing { interval_ms: 1000.0 / hz, last_frame_ms: None, pending_input: false, frames: 0, idle_skips: 0 }
    }

    /// Target interval between animation frames, in milliseconds.
    pub fn interval_ms(&self) -> f64 {
        self.interval_ms
    }

    /// Frames presented so far.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// True when input arrived since the last frame started.
    pub fn has_pending_input(&self) -> bool {
        self.pending_input
    }

    /// Record that an input event was dispatched to the engine.
    pub fn note_input(&mut self) {
        self.pending_input = true;
    }

    /// Start a frame at `now_ms` and return the `dt` to hand to
    /// `Ui::tick(dt)`.
    ///
    /// The first frame returns `0.0` (animations start at their initial
    /// value). Later frames return the elapsed time since the previous frame,
    /// clamped to `0..=MAX_DT_MS`, so a backwards clock or a long stall can
    /// never produce a negative or huge step.
    pub fn begin_frame(&mut self, now_ms: f64) -> f32 {
        self.pending_input = false;
        let dt = match self.last_frame_ms {
            Some(last) => ((now_ms - last).max(0.0) as f32).min(MAX_DT_MS),
            None => 0.0,
        };
        self.last_frame_ms = Some(now_ms);
        dt
    }

    /// Record that a frame was presented.
    pub fn frame_drawn(&mut self) {
        self.frames += 1;
    }

    /// Record that a wake-up produced nothing to draw.
    pub fn note_idle(&mut self) {
        self.idle_skips += 1;
    }

    /// Wake-ups that found nothing to draw.
    pub fn idle_skips(&self) -> u64 {
        self.idle_skips
    }

    /// Decide what the event loop should do after the current batch of
    /// events, at `now_ms`, given whether the screen is animating.
    pub fn next_wake(&self, now_ms: f64, animating: bool) -> NextWake {
        if self.pending_input {
            return NextWake::Now;
        }
        if !animating {
            return NextWake::Idle;
        }
        let Some(last) = self.last_frame_ms else {
            return NextWake::Now;
        };
        let deadline = last + self.interval_ms;
        NextWake::At(if deadline < now_ms { now_ms } else { deadline })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_frame_has_no_elapsed_time() {
        let mut p = Pacing::new(60.0);
        assert_eq!(p.begin_frame(1_000.0), 0.0);
        assert!((p.interval_ms() - 16.6667).abs() < 0.01);
    }

    #[test]
    fn dt_is_the_time_since_the_last_frame() {
        let mut p = Pacing::new(60.0);
        p.begin_frame(1_000.0);
        let dt = p.begin_frame(1_016.5);
        assert!((dt - 16.5).abs() < 1e-3);
        let dt = p.begin_frame(1_033.0);
        assert!((dt - 16.5).abs() < 1e-3);
    }

    #[test]
    fn dt_is_clamped_after_a_stall_and_never_negative() {
        let mut p = Pacing::new(60.0);
        p.begin_frame(0.0);
        assert_eq!(p.begin_frame(10_000.0), MAX_DT_MS);
        assert_eq!(p.begin_frame(9_000.0), 0.0, "a backwards clock yields no time");
    }

    #[test]
    fn refresh_rate_falls_back_to_60_hz() {
        for hz in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let p = Pacing::new(hz);
            assert!((p.interval_ms() - 1000.0 / 60.0).abs() < 1e-9, "{hz}");
        }
        let p = Pacing::new(120.0);
        assert!((p.interval_ms() - 8.3333).abs() < 0.01);
    }

    #[test]
    fn idle_screen_sleeps_until_input() {
        let mut p = Pacing::new(60.0);
        p.begin_frame(100.0);
        p.frame_drawn();
        assert_eq!(p.next_wake(120.0, false), NextWake::Idle);
        assert_eq!(p.next_wake(5_000.0, false), NextWake::Idle);
        p.note_input();
        assert_eq!(p.next_wake(5_000.0, false), NextWake::Now);
        // Beginning the next frame consumes the pending input.
        p.begin_frame(5_001.0);
        assert!(!p.has_pending_input());
        assert_eq!(p.next_wake(5_010.0, false), NextWake::Idle);
    }

    #[test]
    fn animating_screen_wakes_on_the_refresh_deadline() {
        let mut p = Pacing::new(60.0);
        assert_eq!(p.next_wake(0.0, true), NextWake::Now, "before the first frame");
        p.begin_frame(100.0);
        p.frame_drawn();
        match p.next_wake(105.0, true) {
            NextWake::At(t) => assert!((t - 116.6667).abs() < 0.01),
            other => panic!("expected At, got {other:?}"),
        }
        // The deadline already passed: draw now, not in the past.
        assert_eq!(p.next_wake(130.0, true), NextWake::At(130.0));
        assert_eq!(p.frames(), 1);
    }

    #[test]
    fn input_wins_over_the_animation_deadline() {
        let mut p = Pacing::new(60.0);
        p.begin_frame(100.0);
        p.note_input();
        assert_eq!(p.next_wake(101.0, true), NextWake::Now);
    }

    #[test]
    fn idle_wakeups_are_counted() {
        let mut p = Pacing::new(60.0);
        p.note_idle();
        p.note_idle();
        assert_eq!(p.idle_skips(), 2);
    }
}
