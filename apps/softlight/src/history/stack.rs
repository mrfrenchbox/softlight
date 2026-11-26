//! The two lists of the history, as pure rules: the steps to undo, oldest
//! first, and the steps undone, to redo. A new step empties what could be
//! redone. At most `MAX_STEPS` steps are kept, and about `MAX_BYTES` of
//! memory: the oldest go first, the latest always stays.
//!
//! Used by `History`, on the window's thread.

use std::collections::VecDeque;

/// Most steps kept to undo.
pub const MAX_STEPS: usize = 200;
/// About how much memory the steps may take, in bytes.
pub const MAX_BYTES: usize = 64 * 1024 * 1024;

/// A step's size in memory, about.
pub trait Weighted {
    /// In bytes.
    fn weight(&self) -> usize;
}

/// The steps to undo and to redo.
#[derive(Debug)]
pub struct Stack<T> {
    /// Oldest first; the last one is undone next.
    undo: VecDeque<T>,
    /// The last one is redone next.
    redo: Vec<T>,
}

impl<T> Default for Stack<T> {
    fn default() -> Self {
        Self { undo: VecDeque::new(), redo: Vec::new() }
    }
}

impl<T: Weighted> Stack<T> {
    /// A gesture's new step: nothing can be redone any more.
    pub fn push(&mut self, step: T) {
        self.redo.clear();
        self.undo.push_back(step);
        self.bound();
    }

    /// The step to undo now, taken out.
    pub fn take_undo(&mut self) -> Option<T> {
        self.undo.pop_back()
    }

    /// The step to redo now, taken out.
    pub fn take_redo(&mut self) -> Option<T> {
        self.redo.pop()
    }

    /// `step` was undone: it can be redone.
    pub fn undone(&mut self, step: T) {
        self.redo.push(step);
    }

    /// `step` was redone: it can be undone again.
    pub fn redone(&mut self, step: T) {
        self.undo.push_back(step);
        self.bound();
    }

    /// `step` could not be undone: it stays where it was.
    pub fn keep_undo(&mut self, step: T) {
        self.undo.push_back(step);
    }

    /// `step` could not be redone: it stays where it was.
    pub fn keep_redo(&mut self, step: T) {
        self.redo.push(step);
    }

    /// The step `undo` would take.
    #[must_use]
    pub fn next_undo(&self) -> Option<&T> {
        self.undo.back()
    }

    /// The step `redo` would take.
    #[must_use]
    pub fn next_redo(&self) -> Option<&T> {
        self.redo.last()
    }

    /// The steps to undo, the next one last.
    pub fn undo_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut T> {
        self.undo.iter_mut()
    }

    /// The steps to redo, the next one last.
    pub fn redo_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut T> {
        self.redo.iter_mut()
    }

    /// Keeps only the steps `keep` says.
    pub fn retain(&mut self, keep: impl Fn(&T) -> bool) {
        self.undo.retain(&keep);
        self.redo.retain(&keep);
    }

    /// Forgets the step to redo nearest to the next one that `pick` picks,
    /// and every step that would be redone after it; those redone before it
    /// stay.
    pub fn forget_redo_through(&mut self, pick: impl Fn(&T) -> bool) {
        if let Some(last) = self.redo.iter().rposition(pick) {
            self.redo.drain(..=last);
        }
    }

    /// How many steps there are to undo.
    #[cfg(test)]
    #[must_use]
    pub fn undo_count(&self) -> usize {
        self.undo.len()
    }

    /// About how much memory every step takes, in bytes.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.undo.iter().chain(&self.redo).map(Weighted::weight).sum()
    }

    /// The oldest steps go while there are too many, or they take too much
    /// memory; the latest one always stays.
    fn bound(&mut self) {
        while self.undo.len() > MAX_STEPS {
            self.undo.pop_front();
        }
        while self.undo.len() > 1 && self.bytes() > MAX_BYTES {
            self.undo.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step of a given size.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct Fake(usize, usize);

    impl Weighted for Fake {
        fn weight(&self) -> usize {
            self.1
        }
    }

    #[test]
    fn undo_then_redo_go_back_and_forth_in_order() {
        let mut stack = Stack::default();
        for n in 0..3 {
            stack.push(Fake(n, 1));
        }
        let last = stack.take_undo().unwrap();
        assert_eq!(last, Fake(2, 1));
        stack.undone(last);
        let before = stack.take_undo().unwrap();
        stack.undone(before);
        assert_eq!(stack.next_redo(), Some(&Fake(1, 1)));
        let again = stack.take_redo().unwrap();
        stack.redone(again);
        assert_eq!((stack.next_undo(), stack.next_redo()), (Some(&Fake(1, 1)), Some(&Fake(2, 1))));
    }

    #[test]
    fn a_new_step_forgets_what_could_be_redone() {
        let mut stack = Stack::default();
        stack.push(Fake(0, 1));
        let step = stack.take_undo().unwrap();
        stack.undone(step);
        stack.push(Fake(1, 1));
        assert_eq!(stack.next_redo(), None);
        assert_eq!(stack.undo_count(), 1);
    }

    #[test]
    fn at_most_200_steps_are_kept_the_oldest_go() {
        let mut stack = Stack::default();
        for n in 0..250 {
            stack.push(Fake(n, 1));
        }
        assert_eq!(stack.undo_count(), MAX_STEPS);
        let mut oldest = None;
        while let Some(step) = stack.take_undo() {
            oldest = Some(step);
        }
        assert_eq!(oldest, Some(Fake(50, 1)));
    }

    #[test]
    fn heavy_steps_are_bounded_by_memory_but_the_last_stays() {
        let mut stack = Stack::default();
        let third = MAX_BYTES / 3 + 1;
        for n in 0..5 {
            stack.push(Fake(n, third));
        }
        assert_eq!(stack.undo_count(), 2, "{} bytes", stack.bytes());
        stack.push(Fake(9, MAX_BYTES * 2));
        assert_eq!(stack.undo_count(), 1, "the latest always stays");
        assert_eq!(stack.next_undo(), Some(&Fake(9, MAX_BYTES * 2)));
    }

    #[test]
    fn forgetting_a_step_to_redo_forgets_those_after_it_only() {
        let mut stack = Stack::default();
        for n in 0..4 {
            stack.push(Fake(n, 1));
        }
        for _ in 0..4 {
            let step = stack.take_undo().unwrap();
            stack.undone(step);
        }
        // Redone in the order 0, 1, 2, 3: step 1 can no longer be.
        stack.forget_redo_through(|f| f.0 == 1);
        assert_eq!(stack.take_redo(), Some(Fake(0, 1)));
        assert_eq!(stack.take_redo(), None);
        stack.forget_redo_through(|_| true);
    }

    #[test]
    fn a_step_refused_stays_in_its_place() {
        let mut stack = Stack::default();
        stack.push(Fake(0, 1));
        stack.push(Fake(1, 1));
        let step = stack.take_undo().unwrap();
        stack.keep_undo(step);
        assert_eq!(stack.next_undo(), Some(&Fake(1, 1)));
        stack.retain(|f| f.0 != 1);
        assert_eq!(stack.next_undo(), Some(&Fake(0, 1)));
    }
}
