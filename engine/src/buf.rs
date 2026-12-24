//! A small vector with a fixed capacity, so that the engine never allocates memory and can
//! be copied like a plain value.

#[derive(Clone, Copy)]
pub struct Buf<T, const N: usize> {
    items: [T; N],
    len: usize,
}

impl<T: Copy + Default, const N: usize> Buf<T, N> {
    pub fn new() -> Self {
        Buf { items: [T::default(); N], len: 0 }
    }

    /// Returns false if there is no room: the item is then lost.
    pub fn push(&mut self, item: T) -> bool {
        if self.len == N {
            return false;
        }
        self.items[self.len] = item;
        self.len += 1;
        true
    }

    pub fn extend(&mut self, items: &[T]) {
        for &i in items {
            self.push(i);
        }
    }

    pub fn truncate(&mut self, len: usize) {
        self.len = self.len.min(len);
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Forgets everything but the last `n` items.
    pub fn keep_last(&mut self, n: usize) {
        if n < self.len {
            self.items.copy_within(self.len - n..self.len, 0);
            self.len = n;
        }
    }
}

impl<T, const N: usize> std::ops::Deref for Buf<T, N> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.items[..self.len]
    }
}

impl<T, const N: usize> std::ops::DerefMut for Buf<T, N> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.items[..self.len]
    }
}
