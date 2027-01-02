//! Sets of the values a schedule's fields can take.

use std::fmt;
use std::ops::RangeInclusive;

pub type Ordinal = u32;

const WORD_BITS: Ordinal = u64::BITS;

/// A set of ordinals from `MIN` to `MIN + 64 * WORDS - 1`, stored as one bit
/// per possible value.
///
/// The set is `Copy`, needs no allocation and takes exactly `8 * WORDS`
/// bytes. Read it through [`bits`](Self::bits), which is the same for every
/// size.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct OrdinalSet<const WORDS: usize, const MIN: Ordinal> {
    words: [u64; WORDS],
}

impl<const WORDS: usize, const MIN: Ordinal> OrdinalSet<WORDS, MIN> {
    /// The largest ordinal the set can hold.
    pub(crate) const MAX: Ordinal = MIN + WORD_BITS * WORDS as Ordinal - 1;

    /// A set of the ordinals in `ordinals`.
    ///
    /// # Panics
    ///
    /// If an ordinal is outside `MIN..=MAX`. Callers validate ordinals first.
    pub(crate) fn new(ordinals: impl IntoIterator<Item = Ordinal>) -> Self {
        let mut words = [0; WORDS];
        for ordinal in ordinals {
            assert!(
                (MIN..=Self::MAX).contains(&ordinal),
                "ordinal {ordinal} is outside {MIN}..={}",
                Self::MAX
            );
            let index = ordinal - MIN;
            words[(index / WORD_BITS) as usize] |= 1 << (index % WORD_BITS);
        }
        OrdinalSet { words }
    }

    /// A set of every ordinal from `lo` to `hi`, both inclusive.
    ///
    /// # Panics
    ///
    /// If `lo..=hi` is empty or not within `MIN..=MAX`.
    pub(crate) fn full(lo: Ordinal, hi: Ordinal) -> Self {
        assert!(
            MIN <= lo && lo <= hi && hi <= Self::MAX,
            "{lo}..={hi} is not within {MIN}..={}",
            Self::MAX
        );
        let (lo, hi) = (lo - MIN, hi - MIN);
        let mut words = [0; WORDS];
        for (i, word) in words.iter_mut().enumerate() {
            let first = i as Ordinal * WORD_BITS;
            let last = first + WORD_BITS - 1;
            if hi < first || lo > last {
                continue;
            }
            // The bits of this word from `lo` to `hi`.
            let from = lo.saturating_sub(first);
            let to = hi.min(last) - first;
            *word = (u64::MAX << from) & (u64::MAX >> (WORD_BITS - 1 - to));
        }
        OrdinalSet { words }
    }

    /// A set of the ordinals whose bits are set in `words`, with bit `i`
    /// standing for ordinal `MIN + i`.
    pub(crate) fn from_words(words: [u64; WORDS]) -> Self {
        OrdinalSet { words }
    }

    pub(crate) fn bits(&self) -> Bits<'_> {
        Bits {
            min: MIN,
            words: &self.words,
        }
    }
}

impl<const WORDS: usize, const MIN: Ordinal> fmt::Debug for OrdinalSet<WORDS, MIN> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.bits().iter()).finish()
    }
}

/// A borrowed view of an [`OrdinalSet`] of any size.
#[derive(Clone, Copy)]
pub struct Bits<'a> {
    min: Ordinal,
    words: &'a [u64],
}

impl<'a> Bits<'a> {
    /// The number of possible values, included or not.
    fn capacity(&self) -> Ordinal {
        WORD_BITS * self.words.len() as Ordinal
    }

    pub(crate) fn contains(&self, ordinal: Ordinal) -> bool {
        match ordinal.checked_sub(self.min) {
            Some(index) if index < self.capacity() => {
                self.words[(index / WORD_BITS) as usize] & (1 << (index % WORD_BITS)) != 0
            }
            _ => false,
        }
    }

    pub(crate) fn len(&self) -> Ordinal {
        self.words.iter().map(|word| word.count_ones()).sum()
    }

    pub(crate) fn iter(&self) -> BitIter<'a> {
        BitIter {
            min: self.min,
            words: self.words,
            front: 0,
            back: self.capacity(),
        }
    }

    /// The included ordinals from `lo` to `hi`, both inclusive. Empty if
    /// `lo > hi`.
    pub(crate) fn range(&self, lo: Ordinal, hi: Ordinal) -> BitIter<'a> {
        let front = lo.saturating_sub(self.min).min(self.capacity());
        let back = match hi.checked_sub(self.min) {
            Some(index) => index.saturating_add(1).min(self.capacity()),
            None => 0,
        };
        BitIter {
            min: self.min,
            words: self.words,
            front,
            back: back.max(front),
        }
    }
}

/// The ordinals of a [`Bits`] within a window, from either end.
#[derive(Clone, Debug)]
pub struct BitIter<'a> {
    min: Ordinal,
    words: &'a [u64],
    /// The index of the first bit not yet visited from the front.
    front: Ordinal,
    /// One past the index of the last bit not yet visited from the back.
    back: Ordinal,
}

impl Iterator for BitIter<'_> {
    type Item = Ordinal;

    fn next(&mut self) -> Option<Ordinal> {
        while self.front < self.back {
            let word_index = self.front / WORD_BITS;
            // The bits of this word at or after `front`.
            let word = self.words[word_index as usize] & (u64::MAX << (self.front % WORD_BITS));
            if word == 0 {
                self.front = (word_index + 1) * WORD_BITS;
                continue;
            }
            let index = word_index * WORD_BITS + word.trailing_zeros();
            if index >= self.back {
                break;
            }
            self.front = index + 1;
            return Some(self.min + index);
        }
        self.front = self.back;
        None
    }
}

impl DoubleEndedIterator for BitIter<'_> {
    fn next_back(&mut self) -> Option<Ordinal> {
        while self.back > self.front {
            let last = self.back - 1;
            let word_index = last / WORD_BITS;
            // The bits of this word at or before `last`.
            let word =
                self.words[word_index as usize] & (u64::MAX >> (WORD_BITS - 1 - last % WORD_BITS));
            if word == 0 {
                self.back = word_index * WORD_BITS;
                continue;
            }
            let index = word_index * WORD_BITS + (WORD_BITS - 1 - word.leading_zeros());
            if index < self.front {
                break;
            }
            self.back = index;
            return Some(self.min + index);
        }
        self.back = self.front;
        None
    }
}

/// The ordinals of a field: either the bits of an [`OrdinalSet`], or every
/// ordinal in a span, which needs no bits at all.
#[derive(Clone, Copy)]
pub enum Ordinals<'a> {
    Bits(Bits<'a>),
    /// Every ordinal from the first to the second, both inclusive.
    Span(Ordinal, Ordinal),
}

impl<'a> Ordinals<'a> {
    pub(crate) fn contains(&self, ordinal: Ordinal) -> bool {
        match self {
            Ordinals::Bits(bits) => bits.contains(ordinal),
            Ordinals::Span(first, last) => (*first..=*last).contains(&ordinal),
        }
    }

    pub(crate) fn len(&self) -> Ordinal {
        match self {
            Ordinals::Bits(bits) => bits.len(),
            Ordinals::Span(first, last) => last - first + 1,
        }
    }

    pub(crate) fn iter(&self) -> OrdinalsIter<'a> {
        match self {
            Ordinals::Bits(bits) => OrdinalsIter::Bits(bits.iter()),
            Ordinals::Span(first, last) => OrdinalsIter::Span(*first..=*last),
        }
    }

    /// The ordinals from `lo` to `hi`, both inclusive. Empty if `lo > hi`.
    pub(crate) fn range(&self, lo: Ordinal, hi: Ordinal) -> OrdinalsIter<'a> {
        match self {
            Ordinals::Bits(bits) => OrdinalsIter::Bits(bits.range(lo, hi)),
            Ordinals::Span(first, last) => OrdinalsIter::Span(lo.max(*first)..=hi.min(*last)),
        }
    }
}

/// The ordinals of an [`Ordinals`] within a window, from either end.
#[derive(Clone, Debug)]
pub enum OrdinalsIter<'a> {
    Bits(BitIter<'a>),
    Span(RangeInclusive<Ordinal>),
}

impl Iterator for OrdinalsIter<'_> {
    type Item = Ordinal;

    fn next(&mut self) -> Option<Ordinal> {
        match self {
            OrdinalsIter::Bits(bits) => bits.next(),
            OrdinalsIter::Span(span) => span.next(),
        }
    }
}

impl DoubleEndedIterator for OrdinalsIter<'_> {
    fn next_back(&mut self) -> Option<Ordinal> {
        match self {
            OrdinalsIter::Bits(bits) => bits.next_back(),
            OrdinalsIter::Span(span) => span.next_back(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Every operation agrees with a `BTreeSet` holding the same ordinals.
    #[test]
    fn matches_btree_set() {
        // A deterministic spread of sets, including empty and full ones,
        // with values on word boundaries.
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for case in 0..500 {
            let min = 1970;
            let capacity = 64 * 3;
            let density = case % 7;
            let ordinals: BTreeSet<Ordinal> = (min..min + capacity)
                .filter(|_| density != 0 && random() % 6 < density)
                .collect();
            let set = OrdinalSet::<3, 1970>::new(ordinals.iter().copied());
            let bits = set.bits();
            assert_eq!(bits.len() as usize, ordinals.len());
            assert!(bits.iter().eq(ordinals.iter().copied()));
            assert!(bits.iter().rev().eq(ordinals.iter().rev().copied()));
            for probe in min - 3..min + capacity + 3 {
                assert_eq!(bits.contains(probe), ordinals.contains(&probe), "{probe}");
            }
            for _ in 0..20 {
                let lo = min - 5 + (random() % (capacity as u64 + 10)) as Ordinal;
                let hi = min - 5 + (random() % (capacity as u64 + 10)) as Ordinal;
                let expected: Vec<_> = ordinals
                    .iter()
                    .copied()
                    .filter(|o| (lo..=hi).contains(o))
                    .collect();
                assert!(
                    bits.range(lo, hi).eq(expected.iter().copied()),
                    "{lo}..={hi}"
                );
                assert!(
                    bits.range(lo, hi).rev().eq(expected.iter().rev().copied()),
                    "{lo}..={hi}"
                );
                // Taking from both ends meets in the middle.
                let mut iter = bits.range(lo, hi);
                let mut taken = Vec::new();
                let mut from_back = Vec::new();
                loop {
                    let next = if random() % 2 == 0 {
                        iter.next().map(|o| taken.push(o))
                    } else {
                        iter.next_back().map(|o| from_back.push(o))
                    };
                    if next.is_none() {
                        break;
                    }
                }
                from_back.reverse();
                taken.extend(from_back);
                assert_eq!(taken, expected, "{lo}..={hi}");
            }
        }
    }

    #[test]
    fn sizes() {
        assert_eq!(std::mem::size_of::<OrdinalSet<1, 0>>(), 8);
        assert_eq!(std::mem::size_of::<OrdinalSet<3, 1970>>(), 24);
        assert_eq!(OrdinalSet::<3, 1970>::MAX, 2161);
    }

    #[test]
    #[should_panic(expected = "outside")]
    fn rejects_ordinals_it_cannot_hold() {
        OrdinalSet::<1, 1>::new([65]);
    }

    #[test]
    fn full_matches_inserting_each_ordinal() {
        for lo in 1970..=2161 {
            for hi in (lo..=2161).step_by(7).chain([2161]) {
                assert_eq!(
                    OrdinalSet::<3, 1970>::full(lo, hi),
                    OrdinalSet::<3, 1970>::new(lo..=hi),
                    "{lo}..={hi}"
                );
            }
        }
    }

    #[test]
    fn span_matches_bits_holding_the_same_ordinals() {
        let set = OrdinalSet::<3, 1970>::full(1980, 2100);
        let (bits, span) = (Ordinals::Bits(set.bits()), Ordinals::Span(1980, 2100));
        assert_eq!(bits.len(), span.len());
        assert!(bits.iter().eq(span.iter()));
        for probe in 1960..2170 {
            assert_eq!(bits.contains(probe), span.contains(probe), "{probe}");
        }
        for (lo, hi) in [
            (0, 5000),
            (1990, 2000),
            (2000, 1990),
            (1950, 1985),
            (2099, 3000),
        ] {
            assert!(bits.range(lo, hi).eq(span.range(lo, hi)), "{lo}..={hi}");
            assert!(
                bits.range(lo, hi).rev().eq(span.range(lo, hi).rev()),
                "{lo}..={hi}"
            );
        }
    }

    #[test]
    fn range_handles_extreme_bounds() {
        let set = OrdinalSet::<1, 0>::new([0, 63]);
        assert!(set.bits().range(0, Ordinal::MAX).eq([0, 63]));
        assert_eq!(set.bits().range(Ordinal::MAX, Ordinal::MAX).next(), None);
        assert_eq!(set.bits().range(10, 5).next(), None);
    }
}
