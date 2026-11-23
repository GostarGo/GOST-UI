//! Explicit reactive state: `State<T>` plus the regions that depend on it.
//!
//! The model is deliberately narrow. There is no global diff and no implicit
//! dependency tracking: the app declares which subtree a value drives, and a
//! change re-runs exactly that closure. That keeps the cost of an update
//! measurable — `FrameStats::built_nodes` should be a handful, not the screen
//! (docs/PERFORMANCE.md §8) — and it keeps "forgot to subscribe" visible
//! instead of silently re-rendering everything.
//!
//! Why closures and not field writers: `view()` allocates a fresh `Rc<dyn Fn>`
//! on every frame, so nothing may compare closures for identity. What *is*
//! stable is the state, so a region is keyed by `StateProbe::id`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use gost_core::{Element, StateProbe};

static NEXT_STATE_ID: AtomicU64 = AtomicU64::new(1);

/// The storage behind a [`State`].
pub struct StateCell<T: 'static> {
    id: u64,
    value: RefCell<T>,
    changed: Cell<bool>,
    /// Re-entrancy guard: writing a state from inside a region it drives would
    /// recurse until the stack dies. This turns that into a clear panic.
    applying: Cell<bool>,
}

impl<T: 'static> StateProbe for StateCell<T> {
    fn is_changed(&self) -> bool {
        self.changed.get()
    }

    fn id(&self) -> u64 {
        self.id
    }

    fn take_changed(&self) -> bool {
        self.changed.replace(false)
    }

    fn set_applying(&self, applying: bool) {
        self.applying.set(applying);
    }
}

/// A shared observable value.
///
/// Cloning a `State` shares the same storage; the tree keeps a `Weak`, so a
/// dropped state stops driving regions instead of keeping it alive forever.
pub struct State<T: 'static> {
    cell: Rc<StateCell<T>>,
}

impl<T: 'static> Clone for State<T> {
    fn clone(&self) -> Self {
        Self {
            cell: Rc::clone(&self.cell),
        }
    }
}

impl<T: 'static> State<T> {
    pub fn new(value: T) -> Self {
        Self {
            cell: Rc::new(StateCell {
                id: NEXT_STATE_ID.fetch_add(1, Ordering::Relaxed),
                value: RefCell::new(value),
                changed: const { Cell::new(false) },
                applying: const { Cell::new(false) },
            }),
        }
    }

    /// Identity used to bind regions to this state.
    #[must_use]
    pub fn id(&self) -> u64 {
        self.cell.id
    }

    #[must_use]
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.cell.value.borrow().clone()
    }

    /// Reads the value inside a borrow. Prefer this over `get()` for large
    /// payloads where cloning per frame would cost more than the update.
    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        read(&self.cell.value.borrow())
    }

    /// Writes a new value and marks every dependent region dirty.
    ///
    /// Returns `false` when the value compared equal, so callers can tell a
    /// real change from a no-op write.
    pub fn set(&self, value: T) -> bool
    where
        T: PartialEq,
    {
        self.update(|current| {
            if *current == value {
                return false;
            }
            *current = value;
            true
        })
    }

    /// Mutates the value; the closure decides whether something changed.
    pub fn update(&self, write: impl FnOnce(&mut T) -> bool) -> bool {
        if self.cell.applying.get() {
            panic!(
                "state {} was written while its own region was re-described; \
                 move the change out of the region closure",
                self.cell.id
            );
        }
        let changed = write(&mut self.cell.value.borrow_mut());
        if changed {
            self.cell.changed.set(true);
        }
        changed
    }

    /// Describes the subtree this state drives.
    ///
    /// The closure captures the `State` by value, so it must be cheap to call
    /// and must not touch anything else the app owns mutably.
    pub fn region(&self, build: impl Fn() -> Element + 'static) -> Element {
        // The closure runs now, not lazily. Wrapping it in an empty element
        // would leave the first frame with nothing inside and every later
        // frame wondering where its subtree went — the binding is metadata on
        // real content, not a content factory the tree has to discover.
        let content = build();
        let binding = gost_core::RegionBinding {
            probe: Rc::clone(&self.cell) as Rc<dyn StateProbe>,
            build: Rc::new(build),
        };
        content.with_region(binding)
    }

    #[must_use]
    pub fn has_pending_change(&self) -> bool {
        self.cell.changed.get()
    }
}
