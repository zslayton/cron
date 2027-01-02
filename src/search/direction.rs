//! The direction a search moves in, and walking a field's values in it.

use crate::ordinal::{Ordinal, Ordinals, OrdinalsIter};

/// Which way a search moves through time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    /// Towards later times.
    Forward,
    /// Towards earlier times.
    Backward,
}

impl Direction {
    /// Whether `candidate` lies strictly beyond `start` in this direction:
    /// later than it when searching forward, earlier when searching backward.
    pub(super) fn is_beyond<T: Ord>(self, candidate: &T, start: &T) -> bool {
        match self {
            Direction::Forward => candidate > start,
            Direction::Backward => candidate < start,
        }
    }

    /// Of two values, the one reached first when moving in this direction:
    /// the earlier one forward, the later one backward.
    pub(super) fn nearer<T: Ord>(self, a: T, b: T) -> T {
        match self {
            Direction::Forward => a.min(b),
            Direction::Backward => a.max(b),
        }
    }

    /// Orders two values as `(nearer, farther)` for this direction.
    /// `earlier` must not be later than `later`.
    pub(super) fn order<T>(self, earlier: T, later: T) -> (T, T) {
        match self {
            Direction::Forward => (earlier, later),
            Direction::Backward => (later, earlier),
        }
    }

    /// The ordinals of `set` within `lo..=hi`, visited in this direction.
    /// An empty window (`lo > hi`) visits nothing.
    pub(super) fn walk(self, set: Ordinals<'_>, lo: Ordinal, hi: Ordinal) -> Walk<'_> {
        Walk {
            ordinals: set.range(lo, hi),
            direction: self,
        }
    }

    /// The window of values one field may take, as an inclusive `(lo, hi)`
    /// pair, given the field's full range `min..=max`.
    ///
    /// While every larger field still equals the starting point's (`at_start`),
    /// the field may not move past the starting point's value against the
    /// direction of the search: forward it starts at `start`, backward it
    /// stops there. Once a larger field has moved on, the whole range is open.
    pub(super) fn window(
        self,
        at_start: bool,
        start: Ordinal,
        min: Ordinal,
        max: Ordinal,
    ) -> (Ordinal, Ordinal) {
        match (self, at_start) {
            (_, false) => (min, max),
            (Direction::Forward, true) => (start, max),
            (Direction::Backward, true) => (min, start),
        }
    }
}

/// An iterator over the ordinals of a set within a window, in one direction.
pub(super) struct Walk<'a> {
    ordinals: OrdinalsIter<'a>,
    direction: Direction,
}

impl Iterator for Walk<'_> {
    type Item = Ordinal;

    fn next(&mut self) -> Option<Ordinal> {
        match self.direction {
            Direction::Forward => self.ordinals.next(),
            Direction::Backward => self.ordinals.next_back(),
        }
    }
}
