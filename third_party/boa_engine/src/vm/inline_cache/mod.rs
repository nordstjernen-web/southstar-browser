use arrayvec::ArrayVec;
use itertools::Itertools;
use std::{cell::Cell, fmt};

use boa_gc::GcRefCell;
use boa_macros::{Finalize, Trace};

use crate::{
    JsString,
    object::shape::{
        Shape, WeakShape,
        slot::{Slot, SlotAttributes},
        unique_shape::in_place_changes,
    },
};

fn prototype_shape(shape: &Shape) -> Option<Shape> {
    shape
        .prototype()
        .map(|prototype| prototype.borrow().shape().clone())
}

fn prototype_kept_shape(shape: &Shape, cached: Option<usize>) -> bool {
    let (Some(prototype), Some(cached)) = (shape.prototype(), cached) else {
        return false;
    };
    prototype.borrow().shape().to_addr_usize() == cached
}

/// The shapes a property lookup that missed the inline cache started from: the object's, and its
/// prototype's.
pub(crate) struct LookedUp {
    shape: Shape,
    prototype_shape: Option<Shape>,
}

impl LookedUp {
    pub(crate) fn new(shape: &Shape) -> Self {
        Self {
            shape: shape.clone(),
            prototype_shape: prototype_shape(shape),
        }
    }
}

/// The longest prototype chain an [`Addition`] remembers.
const ADDITION_CHAIN_CAPACITY: usize = 4;

/// The prototype chain a property addition was checked against: no object on it has the
/// property, and all of them have the ordinary property methods.
#[derive(Clone, Debug)]
pub(crate) struct CheckedChain {
    shapes: ArrayVec<usize, ADDITION_CHAIN_CAPACITY>,
    in_place_changes: usize,
}

impl CheckedChain {
    /// Records the shapes of the objects on the prototype chain of `shape`, or `None` if the
    /// chain is longer than an [`Addition`] remembers.
    pub(crate) fn of(shape: &Shape) -> Option<Self> {
        let mut shapes = ArrayVec::new();
        let mut prototype = shape.prototype();
        while let Some(object) = prototype {
            let object = object.borrow();
            shapes.try_push(object.shape().to_addr_usize()).ok()?;
            prototype = object.prototype();
        }
        Some(Self {
            shapes,
            in_place_changes: in_place_changes(),
        })
    }

    fn holds_for(&self, shape: &Shape) -> bool {
        if self.in_place_changes != in_place_changes() {
            return false;
        }
        let mut prototype = shape.prototype();
        for expected in &self.shapes {
            let Some(object) = prototype else {
                return false;
            };
            let object = object.borrow();
            if object.shape().to_addr_usize() != *expected {
                return false;
            }
            prototype = object.prototype();
        }
        prototype.is_none()
    }
}

/// What an inline cache remembers about adding its property to objects of one shape: the shape
/// they get, and for an assignment the prototype chain that was checked.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct Addition {
    shape: WeakShape,
    #[unsafe_ignore_trace]
    chain: Option<CheckedChain>,
}

#[cfg(test)]
mod tests;

pub(crate) const PIC_CAPACITY: usize = 4;

/// A cached shape-to-slot mapping for a polymorphic inline cache.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct CacheEntry {
    /// A weak reference is kept to the shape to avoid the shape preventing deallocation.
    pub(crate) shape: WeakShape,
    /// For a slot found on the prototype, the prototype's shape when the slot was cached.
    ///
    /// Deleting a property of the prototype, or turning one between data and accessor, shifts
    /// the prototype's storage and gives it a new shape, while objects inheriting from it keep
    /// theirs. The entry is valid only while the prototype still has this shape.
    pub(crate) prototype_shape: Option<WeakShape>,
    /// The address of `shape`, compared on a lookup instead of following the weak pointer.
    /// It identifies the shape for as long as the shape is alive, which
    /// [`InlineCache::drop_dead_entries`] checks after every collection.
    #[unsafe_ignore_trace]
    pub(crate) shape_addr: usize,
    /// The address of `prototype_shape`, or zero when there is none.
    #[unsafe_ignore_trace]
    pub(crate) prototype_shape_addr: usize,
    #[unsafe_ignore_trace]
    pub(crate) slot: Slot,
    /// Set when the entry is about objects that do not have the property yet.
    pub(crate) addition: Option<Box<Addition>>,
}

/// An inline cache entry for a property access.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct InlineCache {
    /// The property that is accessed.
    pub(crate) name: JsString,

    /// Multiple cached shape-to-slot entries.
    pub(crate) entries: GcRefCell<ArrayVec<CacheEntry, PIC_CAPACITY>>,

    /// Whether this access site has seen too many shapes and should no longer be cached.
    #[unsafe_ignore_trace]
    pub(crate) megamorphic: Cell<bool>,

    /// The value of [`boa_gc::collections`] when the entries were last known to hold only
    /// live shapes.
    #[unsafe_ignore_trace]
    pub(crate) collections: Cell<usize>,
}

impl fmt::Display for InlineCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "(name:{} entries:", self.name.display_escaped())?;

        if self.megamorphic.get() {
            return write!(f, "(megamorphic))");
        }

        let entries = self.entries.borrow();
        let entries = entries.iter().map(|e| e.shape.to_addr_usize()).format(", ");

        write!(f, "({entries:#x}))")
    }
}

impl InlineCache {
    pub(crate) fn new(name: JsString) -> Self {
        Self {
            name,
            entries: GcRefCell::new(ArrayVec::new()),
            megamorphic: Cell::new(false),
            collections: Cell::new(boa_gc::collections()),
        }
    }

    /// Removes the entries whose shape, or whose prototype's shape, a collection has freed, so
    /// that the addresses the remaining entries hold still name the shapes they were taken
    /// from.
    #[cold]
    fn drop_dead_entries(&self, collections: usize) {
        self.entries.borrow_mut().retain(|entry| {
            entry.addition.is_none()
                && entry.shape.upgrade().is_some()
                && entry
                    .prototype_shape
                    .as_ref()
                    .is_none_or(|prototype| prototype.upgrade().is_some())
        });
        self.collections.set(collections);
    }

    pub(crate) fn set(&self, shape: &Shape, slot: Slot) {
        if self.megamorphic.get() {
            return;
        }

        let prototype_shape = if slot.attributes.contains(SlotAttributes::PROTOTYPE) {
            prototype_shape(shape)
        } else {
            None
        };
        let prototype_shape_addr = prototype_shape.as_ref().map_or(0, Shape::to_addr_usize);
        let prototype_shape = prototype_shape.as_ref().map(WeakShape::from);

        self.drop_dead_entries(boa_gc::collections());
        let mut entries = self.entries.borrow_mut();

        let entry = CacheEntry {
            shape: shape.into(),
            prototype_shape,
            shape_addr: shape.to_addr_usize(),
            prototype_shape_addr,
            slot,
            addition: None,
        };
        // Add a new entry if there's space, taking the place of an addition before giving up:
        // additions never make a cache megamorphic.
        if let Err(full) = entries.try_push(entry) {
            if let Some(addition) = entries.iter_mut().find(|entry| entry.addition.is_some()) {
                *addition = full.element();
            } else {
                // Polymorphic cache is full, transition to megamorphic.
                self.megamorphic.set(true);
                entries.clear();
            }
        }
    }

    /// Caches `slot`, which a property lookup that started from the shapes in `looked_up` found,
    /// for the object's `current` shape.
    ///
    /// An accessor's getter or setter runs between the lookup and this call and can reshape the
    /// object it runs on (redefining the accessor as a data property shifts the storage), or the
    /// prototype the slot was found on (deleting a property of the prototype shifts its storage).
    /// The slot then describes the old layout, so it is not cached.
    /// Remembers an assignment that added this cache's property to an object that had the shape
    /// in `looked_up`, giving it the shape `current`.
    ///
    /// The caller has checked that no object on the prototype chain has the property and that
    /// all of them have the ordinary property methods.
    pub(crate) fn set_assigned_addition(&self, looked_up: &LookedUp, current: &Shape, slot: Slot) {
        if let Some(chain) = CheckedChain::of(&looked_up.shape) {
            self.set_addition(&looked_up.shape, current, slot, Some(chain));
        }
    }

    pub(crate) fn set_after_access(&self, looked_up: &LookedUp, current: &Shape, slot: Slot) {
        if slot.attributes.is_accessor_descriptor()
            && looked_up.shape.to_addr_usize() != current.to_addr_usize()
        {
            return;
        }
        if slot.attributes.contains(SlotAttributes::PROTOTYPE)
            && !prototype_kept_shape(
                current,
                looked_up.prototype_shape.as_ref().map(Shape::to_addr_usize),
            )
        {
            return;
        }
        self.set(current, slot);
    }

    /// Returns the cached slot if a matching shape exists in the inline cache.
    ///
    /// A prototype slot matches only while the prototype keeps the shape it had when the slot
    /// was cached; an entry whose prototype has changed shape is dropped.
    ///
    /// Shapes are compared through their weak references without upgrading them, so a hit
    /// creates no new reference.
    pub(crate) fn get(&self, shape: &Shape) -> Option<Slot> {
        if self.megamorphic.get() {
            return None;
        }

        let collections = boa_gc::collections();
        if self.collections.get() != collections {
            self.drop_dead_entries(collections);
        }

        let shape_addr = shape.to_addr_usize();
        let entries = self.entries.borrow();
        let position = entries
            .iter()
            .position(|entry| entry.shape_addr == shape_addr && entry.addition.is_none())?;
        let entry = &entries[position];
        let slot = entry.slot;
        if slot.attributes.contains(SlotAttributes::PROTOTYPE) {
            let kept = shape.prototype().is_some_and(|prototype| {
                prototype.borrow().shape().to_addr_usize() == entry.prototype_shape_addr
            });
            if !kept {
                drop(entries);
                self.entries.borrow_mut().swap_remove(position);
                return None;
            }
        }
        Some(slot)
    }

    /// Remembers that objects of shape `from` get the shape `to` and the property in `slot`
    /// when this cache's property is added to them.
    ///
    /// `chain` is the prototype chain an assignment checked, and `None` for a definition, which
    /// does not look at the prototypes.
    pub(crate) fn set_addition(
        &self,
        from: &Shape,
        to: &Shape,
        slot: Slot,
        chain: Option<CheckedChain>,
    ) {
        if self.megamorphic.get() || from.is_unique() || to.is_unique() {
            return;
        }
        let collections = boa_gc::collections();
        if self.collections.get() != collections {
            self.drop_dead_entries(collections);
        }

        let shape_addr = from.to_addr_usize();
        let mut entries = self.entries.borrow_mut();
        if let Some(entry) = entries
            .iter_mut()
            .find(|entry| entry.shape_addr == shape_addr && entry.addition.is_some())
        {
            entry.slot = slot;
            entry.addition = Some(Box::new(Addition {
                shape: to.into(),
                chain,
            }));
            return;
        }
        if entries.is_full() {
            return;
        }
        entries.push(CacheEntry {
            shape: from.into(),
            prototype_shape: None,
            shape_addr,
            prototype_shape_addr: 0,
            slot,
            addition: Some(Box::new(Addition {
                shape: to.into(),
                chain,
            })),
        });
    }

    /// Returns the shape and the slot an object of `shape` gets when this cache's property is
    /// added to it, if that was remembered and still holds.
    pub(crate) fn addition(&self, shape: &Shape) -> Option<(Shape, Slot)> {
        if self.megamorphic.get() {
            return None;
        }
        let collections = boa_gc::collections();
        if self.collections.get() != collections {
            self.drop_dead_entries(collections);
            return None;
        }

        let shape_addr = shape.to_addr_usize();
        let entries = self.entries.borrow();
        let entry = entries
            .iter()
            .find(|entry| entry.shape_addr == shape_addr && entry.addition.is_some())?;
        let addition = entry.addition.as_ref()?;
        if let Some(chain) = &addition.chain
            && !chain.holds_for(shape)
        {
            return None;
        }
        Some((addition.shape.upgrade()?, entry.slot))
    }
}
