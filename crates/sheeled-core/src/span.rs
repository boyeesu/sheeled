use serde::{Deserialize, Serialize};

/// A byte range into a UTF-8 string. Always constructed on a char boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        debug_assert!(start <= end);
        Self { start, end }
    }

    pub fn len(&self) -> usize {
        self.end - self.start
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// Slice the original text. Panics if the span is not on char boundaries,
    /// which is a programming error in the producing detector.
    pub fn slice<'a>(&self, s: &'a str) -> &'a str {
        &s[self.start..self.end]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_works() {
        let s = "hello world";
        let span = Span::new(6, 11);
        assert_eq!(span.slice(s), "world");
        assert_eq!(span.len(), 5);
    }
}
