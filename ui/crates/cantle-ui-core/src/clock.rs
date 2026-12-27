//! Monotonic clock used for frame statistics.
//!
//! Native builds read `std::time::Instant`. On `wasm32-unknown-unknown` there
//! is no system clock in `std`, so the host provides one through the
//! `env.cantle_ui_now_ms` WebAssembly import: a monotonic timestamp in
//! milliseconds from any origin (`performance.now()` in a browser).

/// Monotonic time in milliseconds from an arbitrary origin.
///
/// Only differences between two calls are meaningful. The value never goes
/// backwards on a given host.
#[cfg(not(target_arch = "wasm32"))]
pub fn now_ms() -> f64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// Monotonic time in milliseconds from an arbitrary origin.
///
/// On `wasm32-unknown-unknown` the value comes from the host through the
/// `env.cantle_ui_now_ms` import (see the module docs).
#[cfg(target_arch = "wasm32")]
pub fn now_ms() -> f64 {
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn cantle_ui_now_ms() -> f64;
    }
    let t = unsafe { cantle_ui_now_ms() };
    if t.is_finite() {
        t
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::now_ms;

    #[test]
    fn clock_is_monotonic() {
        let a = now_ms();
        let mut x = 0.0f64;
        for i in 0..10_000 {
            x += (i as f64).sqrt();
        }
        let b = now_ms();
        assert!(a.is_finite() && b.is_finite(), "clock must return finite values");
        assert!(b >= a, "clock went backwards: {a} -> {b}");
        assert!(x > 0.0);
    }
}
