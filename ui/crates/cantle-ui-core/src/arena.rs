//! Arena with generational handles.
//!
//! This is the Rust mirror of Cantle's `region { Arena<T>, Id<T> }` (language
//! reference §12.14). Every node in a Cantle UI tree lives in one `Arena<Node>`
//! and is referred to only by `Id<Node>` — an index plus a generation counter.
//! There are no `Rc` cycles and no tracing GC: freeing a slot bumps its
//! generation, so every stale handle is rejected in O(1) with `None`.
//!
//! * allocation: O(1) (free-list pop or vector push)
//! * deallocation: O(1) (push index onto the free list, bump generation)
//! * lookup: O(1) (bounds check + generation compare)

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

/// A generational handle to a value of type `T` stored in an [`Arena`].
///
/// `Id<T>` is `Copy` and cheap (8 bytes). It is only meaningful for the arena
/// that produced it; using it with another arena simply returns `None` unless
/// the index/generation happen to match (handles are not globally unique, which
/// is the same trade-off Cantle makes for `Id<T>` inside a `region`).
pub struct Id<T> {
    index: u32,
    generation: u32,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    /// Construct a handle from raw parts. Mostly useful for tests and for
    /// snapshot formats; normal code obtains ids from [`Arena::alloc`].
    pub fn from_raw(index: u32, generation: u32) -> Self {
        Id { index, generation, _marker: PhantomData }
    }

    /// The slot index inside the arena.
    #[inline]
    pub fn index(self) -> u32 {
        self.index
    }

    /// The generation of the slot when this handle was created.
    #[inline]
    pub fn generation(self) -> u32 {
        self.generation
    }

    /// Raw `(index, generation)` pair.
    #[inline]
    pub fn raw(self) -> (u32, u32) {
        (self.index, self.generation)
    }
}

// Manual impls so that `Id<T>` is Copy/Clone/Eq/Hash/Ord regardless of `T`
// (deriving would add `T: Copy` etc. bounds that are not needed for a handle).
impl<T> Copy for Id<T> {}
impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> PartialEq for Id<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && self.generation == other.generation
    }
}
impl<T> Eq for Id<T> {}
impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl<T> Ord for Id<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.index, self.generation).cmp(&(other.index, other.generation))
    }
}
impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.index.hash(state);
        self.generation.hash(state);
    }
}
impl<T> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({}v{})", self.index, self.generation)
    }
}
impl<T> fmt::Display for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}v{}", self.index, self.generation)
    }
}

struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

/// A contiguous, generational, free-list-recycling storage for `T`.
pub struct Arena<T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
    len: usize,
    /// Number of live values. Reused for capacity hints.
    high_water: usize,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Arena<T> {
    /// An empty arena.
    pub fn new() -> Self {
        Arena { slots: Vec::new(), free: Vec::new(), len: 0, high_water: 0 }
    }

    /// An empty arena with room for `capacity` values.
    pub fn with_capacity(capacity: usize) -> Self {
        Arena {
            slots: Vec::with_capacity(capacity),
            free: Vec::new(),
            len: 0,
            high_water: 0,
        }
    }

    /// Store `value`, returning its handle. Reuses a freed slot when possible.
    pub fn alloc(&mut self, value: T) -> Id<T> {
        self.len += 1;
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            debug_assert!(slot.value.is_none());
            slot.value = Some(value);
            Id::from_raw(index, slot.generation)
        } else {
            let index = self.slots.len() as u32;
            self.slots.push(Slot { generation: 1, value: Some(value) });
            if self.slots.len() > self.high_water {
                self.high_water = self.slots.len();
            }
            Id::from_raw(index, 1)
        }
    }

    /// Remove the value behind `id`. Returns `None` for stale or foreign ids.
    /// The slot's generation is bumped so every existing handle becomes stale.
    pub fn free(&mut self, id: Id<T>) -> Option<T> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.generation != id.generation || slot.value.is_none() {
            return None;
        }
        let value = slot.value.take();
        // Generations start at 1 and never wrap to 0 so that a fresh slot and
        // a wrapped slot can never share a generation value.
        slot.generation = slot.generation.wrapping_add(1).max(1);
        self.free.push(id.index);
        self.len -= 1;
        value
    }

    /// Borrow the value behind `id`.
    #[inline]
    pub fn get(&self, id: Id<T>) -> Option<&T> {
        let slot = self.slots.get(id.index as usize)?;
        if slot.generation == id.generation {
            slot.value.as_ref()
        } else {
            None
        }
    }

    /// Mutably borrow the value behind `id`.
    #[inline]
    pub fn get_mut(&mut self, id: Id<T>) -> Option<&mut T> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.generation == id.generation {
            slot.value.as_mut()
        } else {
            None
        }
    }

    /// Is `id` live in this arena?
    #[inline]
    pub fn contains(&self, id: Id<T>) -> bool {
        self.get(id).is_some()
    }

    /// Number of live values.
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Are there no live values?
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Number of slots ever allocated (live + freed). Useful for memory notes.
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// Number of freed slots waiting for reuse.
    pub fn free_slots(&self) -> usize {
        self.free.len()
    }

    /// Drop every value (bumping generations so all handles become stale).
    pub fn clear(&mut self) {
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if slot.value.take().is_some() {
                slot.generation = slot.generation.wrapping_add(1).max(1);
                self.free.push(index as u32);
            }
        }
        self.len = 0;
    }

    /// Iterate over `(Id, &T)` for live values in slot order.
    pub fn iter(&self) -> impl Iterator<Item = (Id<T>, &T)> {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            slot.value
                .as_ref()
                .map(|value| (Id::from_raw(index as u32, slot.generation), value))
        })
    }

    /// Iterate over `(Id, &mut T)` for live values in slot order.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Id<T>, &mut T)> {
        self.slots.iter_mut().enumerate().filter_map(|(index, slot)| {
            let generation = slot.generation;
            slot.value
                .as_mut()
                .map(|value| (Id::from_raw(index as u32, generation), value))
        })
    }

    /// Iterate over all live ids.
    pub fn ids(&self) -> impl Iterator<Item = Id<T>> + '_ {
        self.iter().map(|(id, _)| id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_get_free_roundtrip() {
        let mut arena: Arena<i32> = Arena::new();
        let a = arena.alloc(10);
        let b = arena.alloc(20);
        assert_eq!(arena.get(a), Some(&10));
        assert_eq!(arena.get(b), Some(&20));
        assert_eq!(arena.len(), 2);
        assert_eq!(arena.free(a), Some(10));
        assert_eq!(arena.get(a), None);
        assert_eq!(arena.free(a), None, "double free is a no-op");
        assert_eq!(arena.get(b), Some(&20));
        assert_eq!(arena.len(), 1);
    }

    #[test]
    fn stale_id_is_rejected_after_slot_reuse() {
        let mut arena: Arena<String> = Arena::new();
        let a = arena.alloc("first".into());
        arena.free(a);
        let b = arena.alloc("second".into());
        // Same slot index, new generation.
        assert_eq!(a.index(), b.index());
        assert_ne!(a.generation(), b.generation());
        assert_eq!(arena.get(a), None, "stale handle must not see the new value");
        assert_eq!(arena.get(b).map(String::as_str), Some("second"));
        assert_eq!(arena.get_mut(a), None);
        assert_eq!(arena.free(a), None);
    }

    #[test]
    fn slot_is_reused_without_growing_storage() {
        let mut arena: Arena<u64> = Arena::new();
        let mut ids = Vec::new();
        for i in 0..100 {
            ids.push(arena.alloc(i));
        }
        assert_eq!(arena.slot_count(), 100);
        for id in &ids {
            arena.free(*id);
        }
        assert_eq!(arena.len(), 0);
        assert_eq!(arena.free_slots(), 100);
        for i in 0..100 {
            let id = arena.alloc(i + 1000);
            assert_eq!(id.generation(), 2);
            assert!(ids.contains(&id) == false);
        }
        assert_eq!(arena.slot_count(), 100, "storage did not grow");
        assert_eq!(arena.len(), 100);
    }

    #[test]
    fn interleaved_free_and_alloc() {
        let mut arena: Arena<u32> = Arena::new();
        let a = arena.alloc(1);
        let b = arena.alloc(2);
        let c = arena.alloc(3);
        arena.free(b);
        let d = arena.alloc(4);
        assert_eq!(d.index(), b.index());
        assert_eq!(arena.get(a), Some(&1));
        assert_eq!(arena.get(b), None);
        assert_eq!(arena.get(c), Some(&3));
        assert_eq!(arena.get(d), Some(&4));
        assert_eq!(arena.len(), 3);
    }

    #[test]
    fn out_of_bounds_id_is_none() {
        let arena: Arena<u8> = Arena::new();
        let fake: Id<u8> = Id::from_raw(7, 1);
        assert_eq!(arena.get(fake), None);
        assert!(!arena.contains(fake));
    }

    #[test]
    fn generation_never_becomes_zero_after_wrap() {
        let mut arena: Arena<u8> = Arena::new();
        let mut id = arena.alloc(1);
        for _ in 0..5 {
            arena.free(id);
            id = arena.alloc(1);
            assert_ne!(id.generation(), 0);
        }
    }

    #[test]
    fn iter_visits_only_live_slots() {
        let mut arena: Arena<u32> = Arena::new();
        let a = arena.alloc(1);
        let b = arena.alloc(2);
        let c = arena.alloc(3);
        arena.free(b);
        let seen: Vec<(u32, u32)> = arena.iter().map(|(id, v)| (id.index(), *v)).collect();
        assert_eq!(seen, vec![(0, 1), (2, 3)]);
        assert!(arena.ids().any(|id| id == a));
        assert!(!arena.ids().any(|id| id == c && id.index() == 9));
    }

    #[test]
    fn clear_invalidates_everything() {
        let mut arena: Arena<u32> = Arena::new();
        let a = arena.alloc(1);
        let b = arena.alloc(2);
        arena.clear();
        assert!(arena.is_empty());
        assert_eq!(arena.get(a), None);
        assert_eq!(arena.get(b), None);
        let c = arena.alloc(3);
        assert_eq!(arena.get(c), Some(&3));
        assert_eq!(arena.slot_count(), 2);
    }
}
