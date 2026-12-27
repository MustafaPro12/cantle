//! Fine-grained reactive state: `Signal<T>`, `Computed<T>`, `Effect`, `batch`.
//!
//! This mirrors Cantle's `Signal<T>` library type (project plan §12.2–12.3):
//! a signal is a small value handle to a slot of state. Widgets subscribe to
//! the signals they read; when a signal changes, only the subscribers of that
//! signal run. There is no virtual DOM and no global observer: subscriptions
//! are explicit `Subscription` values that unsubscribe when dropped.
//!
//! Reference counting (`Rc`) is used for the handle cells — this is
//! deterministic, non-tracing memory management (the same model as Rust's
//! `alloc.Shared<T>`), not a garbage collector. Signals never point back to
//! effects, so no cycles are possible: a `Signal` owns its subscriber
//! callbacks, and the `Subscription` that removes a callback holds a `Weak`
//! reference to the signal.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

/// Callback invoked when a signal changes.
pub type Subscriber = Rc<dyn Fn()>;

static NEXT_SUB_ID: AtomicU64 = AtomicU64::new(1);

fn next_sub_id() -> u64 {
    NEXT_SUB_ID.fetch_add(1, Ordering::Relaxed)
}

// ---------------------------------------------------------------------------
// Batching
// ---------------------------------------------------------------------------

thread_local! {
    static BATCH: RefCell<Batch> = RefCell::new(Batch { depth: 0, pending: Vec::new() });
}

struct Batch {
    depth: u32,
    pending: Vec<(u64, Subscriber)>,
}

fn notify_subscribers(subs: &[(u64, Subscriber)]) {
    if subs.is_empty() {
        return;
    }
    let mut immediate: Vec<Subscriber> = Vec::new();
    BATCH.with(|b| {
        let mut b = b.borrow_mut();
        if b.depth > 0 {
            for (id, cb) in subs {
                // Deduplicate by callback identity: one effect subscribed to
                // several signals still runs only once per batch.
                let _ = id;
                if !b.pending.iter().any(|(_, pcb)| Rc::ptr_eq(pcb, cb)) {
                    b.pending.push((*id, cb.clone()));
                }
            }
        } else {
            immediate.extend(subs.iter().map(|(_, cb)| cb.clone()));
        }
    });
    for cb in immediate {
        cb();
    }
}

/// Run `f` while deferring notifications. Every subscriber notified inside the
/// batch runs exactly once when the outermost batch ends.
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    BATCH.with(|b| b.borrow_mut().depth += 1);
    let result = f();
    let drained = BATCH.with(|b| {
        let mut b = b.borrow_mut();
        b.depth -= 1;
        if b.depth == 0 {
            std::mem::take(&mut b.pending)
        } else {
            Vec::new()
        }
    });
    for (_, cb) in drained {
        cb();
    }
    result
}

/// Is a batch currently open on this thread?
pub fn in_batch() -> bool {
    BATCH.with(|b| b.borrow().depth > 0)
}

// ---------------------------------------------------------------------------
// Subscription
// ---------------------------------------------------------------------------

/// An active subscription. Dropping it unsubscribes immediately.
pub struct Subscription {
    id: u64,
    remove: Option<Box<dyn FnOnce()>>,
}

impl Subscription {
    fn new(remove: impl FnOnce() + 'static) -> Self {
        Subscription { id: next_sub_id(), remove: Some(Box::new(remove)) }
    }

    /// The unique id of this subscription (used for batching/dedup).
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Cancel the subscription early (same as dropping it).
    pub fn cancel(mut self) {
        if let Some(remove) = self.remove.take() {
            remove();
        }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(remove) = self.remove.take() {
            remove();
        }
    }
}

impl fmt::Debug for Subscription {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Subscription").field("id", &self.id).finish()
    }
}

/// Anything that can notify subscribers: `Signal<T>` and `Computed<T>`.
pub trait Track {
    /// Subscribe a raw callback. Implementations return a [`Subscription`]
    /// that removes the callback when dropped.
    fn subscribe_raw(&self, cb: Subscriber) -> Subscription;

    /// Subscribe a closure.
    fn subscribe(&self, cb: impl Fn() + 'static) -> Subscription
    where
        Self: Sized,
    {
        self.subscribe_raw(Rc::new(cb))
    }
}

// ---------------------------------------------------------------------------
// Signal
// ---------------------------------------------------------------------------

struct SignalInner<T> {
    value: RefCell<T>,
    version: Cell<u64>,
    subs: RefCell<Vec<(u64, Subscriber)>>,
}

/// A mutable reactive cell. Cloning a `Signal<T>` clones the handle; all
/// clones share the same value and subscribers.
pub struct Signal<T> {
    inner: Rc<SignalInner<T>>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Signal { inner: Rc::clone(&self.inner) }
    }
}

impl<T: fmt::Debug> fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Signal")
            .field("value", &self.inner.value.borrow())
            .field("version", &self.inner.version.get())
            .finish()
    }
}

impl<T> Signal<T> {
    /// Create a signal holding `value`.
    pub fn new(value: T) -> Self {
        Signal {
            inner: Rc::new(SignalInner {
                value: RefCell::new(value),
                version: Cell::new(0),
                subs: RefCell::new(Vec::new()),
            }),
        }
    }

    /// Borrow the value without cloning.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.inner.value.borrow())
    }

    /// Replace the value and notify subscribers. Returns the previous value.
    pub fn replace(&self, value: T) -> T {
        let old = std::mem::replace(&mut *self.inner.value.borrow_mut(), value);
        self.notify();
        old
    }

    /// Update the value in place and notify subscribers.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        f(&mut self.inner.value.borrow_mut());
        self.notify();
    }

    /// Monotonic change counter.
    pub fn version(&self) -> u64 {
        self.inner.version.get()
    }

    /// Number of active subscribers (useful for leak tests).
    pub fn subscriber_count(&self) -> usize {
        self.inner.subs.borrow().len()
    }

    /// Do both handles refer to the same signal cell?
    pub fn ptr_eq(&self, other: &Signal<T>) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }

    fn notify(&self) {
        self.inner.version.set(self.inner.version.get() + 1);
        let subs = self.inner.subs.borrow().clone();
        notify_subscribers(&subs);
    }
}

impl<T: Clone> Signal<T> {
    /// Read a copy of the value.
    pub fn get(&self) -> T {
        self.inner.value.borrow().clone()
    }

    /// Set the value and notify subscribers (always notifies, even if equal;
    /// use [`Signal::set_if_changed`] for equality-checked writes).
    pub fn set(&self, value: T) {
        *self.inner.value.borrow_mut() = value;
        self.notify();
    }

    /// Set the value only when it differs (`T: PartialEq`).
    pub fn set_if_changed(&self, value: T)
    where
        T: PartialEq,
    {
        let changed = {
            let mut slot = self.inner.value.borrow_mut();
            if *slot == value {
                false
            } else {
                *slot = value;
                true
            }
        };
        if changed {
            self.notify();
        }
    }

    /// Derive a read-only [`Computed<T>`] from this signal.
    pub fn map<U: Clone + 'static>(&self, f: impl Fn(&T) -> U + 'static) -> Computed<U>
    where
        T: 'static,
    {
        let sig = self.clone();
        computed(&[self as &dyn Track], move || f(&sig.get()))
    }
}

impl<T: 'static> Track for Signal<T> {
    fn subscribe_raw(&self, cb: Subscriber) -> Subscription {
        let id = next_sub_id();
        self.inner.subs.borrow_mut().push((id, cb));
        let weak: Weak<SignalInner<T>> = Rc::downgrade(&self.inner);
        Subscription::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner.subs.borrow_mut().retain(|(sid, _)| *sid != id);
            }
        })
    }
}

// ---------------------------------------------------------------------------
// Computed
// ---------------------------------------------------------------------------

struct ComputedInner<T> {
    signal: Signal<T>,
    // Kept alive for as long as the computed value exists; dropping the last
    // clone of the Computed drops the subscriptions.
    _deps: RefCell<Vec<Subscription>>,
}

/// A read-only value derived from other reactive values. Recomputed eagerly
/// whenever one of its explicit dependencies notifies.
pub struct Computed<T> {
    inner: Rc<ComputedInner<T>>,
}

impl<T> Clone for Computed<T> {
    fn clone(&self) -> Self {
        Computed { inner: Rc::clone(&self.inner) }
    }
}

impl<T> Computed<T> {
    /// The current value.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.inner.signal.get()
    }

    /// Version counter of the underlying value.
    pub fn version(&self) -> u64 {
        self.inner.signal.version()
    }

    /// Do both handles refer to the same computed cell?
    pub fn ptr_eq(&self, other: &Computed<T>) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl<T: 'static> Track for Computed<T> {
    fn subscribe_raw(&self, cb: Subscriber) -> Subscription {
        self.inner.signal.subscribe_raw(cb)
    }
}

/// Create a computed value from a closure and its explicit dependencies.
///
/// ```
/// use cantle_ui_core::{signal, computed, Signal, Track};
/// let a = signal(2);
/// let b = signal(3);
/// let sum = computed(&[&a as &dyn Track, &b as &dyn Track], {
///     let (a, b) = (a.clone(), b.clone());
///     move || a.get() + b.get()
/// });
/// assert_eq!(sum.get(), 5);
/// a.set(10);
/// assert_eq!(sum.get(), 13);
/// ```
pub fn computed<T: Clone + 'static>(deps: &[&dyn Track], f: impl Fn() -> T + 'static) -> Computed<T> {
    let f: Rc<dyn Fn() -> T> = Rc::new(f);
    let signal = Signal::new(f());
    let mut subs = Vec::with_capacity(deps.len());
    for dep in deps {
        let f = Rc::clone(&f);
        let signal = signal.clone();
        subs.push(dep.subscribe_raw(Rc::new(move || {
            signal.set(f());
        })));
    }
    Computed { inner: Rc::new(ComputedInner { signal, _deps: RefCell::new(subs) }) }
}

// ---------------------------------------------------------------------------
// Effect
// ---------------------------------------------------------------------------

/// A side effect that re-runs whenever any of its dependencies notifies.
/// The effect runs once immediately on creation. Dropping the `Effect`
/// unsubscribes it.
pub struct Effect {
    _subs: Vec<Subscription>,
}

impl fmt::Debug for Effect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Effect").field("subscriptions", &self._subs.len()).finish()
    }
}

impl Effect {
    /// Number of dependencies this effect listens to.
    pub fn dependency_count(&self) -> usize {
        self._subs.len()
    }
}

/// Create an [`Effect`] with explicit dependencies. `f` runs immediately.
pub fn effect(deps: &[&dyn Track], f: impl Fn() + 'static) -> Effect {
    let f: Subscriber = Rc::new(f);
    f();
    let subs = deps
        .iter()
        .map(|dep| {
            let f = Rc::clone(&f);
            dep.subscribe_raw(f)
        })
        .collect();
    Effect { _subs: subs }
}

/// Convenience constructor for a `Signal<T>`.
pub fn signal<T>(value: T) -> Signal<T> {
    Signal::new(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn signal_set_get_update() {
        let s = signal(1);
        assert_eq!(s.get(), 1);
        s.set(5);
        assert_eq!(s.get(), 5);
        s.update(|n| *n += 2);
        assert_eq!(s.get(), 7);
        assert_eq!(s.version(), 2);
    }

    #[test]
    fn subscribers_fire_on_change_and_unsubscribe_on_drop() {
        let s = signal(0);
        let hits = Rc::new(Cell::new(0));
        let sub = {
            let hits = hits.clone();
            s.subscribe(move || hits.set(hits.get() + 1))
        };
        assert_eq!(s.subscriber_count(), 1);
        s.set(1);
        s.set(2);
        assert_eq!(hits.get(), 2);
        drop(sub);
        assert_eq!(s.subscriber_count(), 0);
        s.set(3);
        assert_eq!(hits.get(), 2);
    }

    #[test]
    fn set_if_changed_skips_equal_values() {
        let s = signal(String::from("a"));
        let hits = Rc::new(Cell::new(0));
        let _sub = {
            let hits = hits.clone();
            s.subscribe(move || hits.set(hits.get() + 1))
        };
        s.set_if_changed("a".into());
        assert_eq!(hits.get(), 0);
        s.set_if_changed("b".into());
        assert_eq!(hits.get(), 1);
    }

    #[test]
    fn computed_recomputes_from_explicit_deps() {
        let a = signal(2);
        let b = signal(3);
        let sum = computed(&[&a as &dyn Track, &b as &dyn Track], {
            let (a, b) = (a.clone(), b.clone());
            move || a.get() * b.get()
        });
        assert_eq!(sum.get(), 6);
        a.set(4);
        assert_eq!(sum.get(), 12);
        b.set(5);
        assert_eq!(sum.get(), 20);
    }

    #[test]
    fn computed_notifies_its_own_subscribers() {
        let a = signal(1);
        let doubled = a.map(|v| v * 2);
        let seen = Rc::new(Cell::new(0));
        let _sub = {
            let seen = seen.clone();
            doubled.subscribe(move || seen.set(seen.get() + 1))
        };
        a.set(4);
        assert_eq!(doubled.get(), 8);
        assert_eq!(seen.get(), 1);
    }

    #[test]
    fn effect_runs_immediately_and_on_change() {
        let s = signal(10);
        let log = Rc::new(RefCell::new(Vec::new()));
        let _e = effect(&[&s as &dyn Track], {
            let (s, log) = (s.clone(), log.clone());
            move || log.borrow_mut().push(s.get())
        });
        s.set(11);
        s.set(12);
        assert_eq!(*log.borrow(), vec![10, 11, 12]);
    }

    #[test]
    fn dropping_effect_unsubscribes() {
        let s = signal(0);
        let hits = Rc::new(Cell::new(0));
        {
            let h = hits.clone();
            let _e = effect(&[&s as &dyn Track], move || h.set(h.get() + 1));
            assert_eq!(hits.get(), 1);
            s.set(1);
            assert_eq!(hits.get(), 2);
        }
        assert_eq!(s.subscriber_count(), 0);
        s.set(2);
        assert_eq!(hits.get(), 2);
    }

    #[test]
    fn batch_coalesces_notifications() {
        let a = signal(0);
        let b = signal(0);
        let runs = Rc::new(Cell::new(0));
        let _e = effect(&[&a as &dyn Track, &b as &dyn Track], {
            let (a, b, runs) = (a.clone(), b.clone(), runs.clone());
            move || {
                let _ = a.get() + b.get();
                runs.set(runs.get() + 1);
            }
        });
        assert_eq!(runs.get(), 1);
        batch(|| {
            a.set(1);
            a.set(2);
            b.set(3);
            assert_eq!(runs.get(), 1, "notifications are deferred inside a batch");
        });
        assert_eq!(runs.get(), 2, "one run per subscriber after the batch");
        assert!(!in_batch());
    }

    #[test]
    fn nested_batches_flush_once_at_outermost_end() {
        let s = signal(0);
        let runs = Rc::new(Cell::new(0));
        let _e = effect(&[&s as &dyn Track], {
            let (s, runs) = (s.clone(), runs.clone());
            move || {
                let _ = s.get();
                runs.set(runs.get() + 1);
            }
        });
        batch(|| {
            s.set(1);
            batch(|| s.set(2));
            assert_eq!(runs.get(), 1);
        });
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn two_way_dependency_chain() {
        let base = signal(3);
        let squared = base.map(|v| v * v);
        let plus_one = {
            let dep = squared.clone();
            computed(&[&dep as &dyn Track], move || squared.get() + 1)
        };
        assert_eq!(plus_one.get(), 10);
        base.set(5);
        assert_eq!(plus_one.get(), 26);
    }
}
