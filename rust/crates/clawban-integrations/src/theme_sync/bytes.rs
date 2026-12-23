//! Reading numbers out of LevelDB's files. A file that is cut short gives `None`, never a panic.

/// A place in some bytes that moves on as they are read.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cursor<'a> {
    left: &'a [u8],
}

impl<'a> Cursor<'a> {
    pub(super) const fn new(bytes: &'a [u8]) -> Self {
        Self { left: bytes }
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.left.is_empty()
    }

    pub(super) fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, left) = self.left.split_at_checked(count)?;
        self.left = left;
        Some(taken)
    }

    pub(super) fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    /// Up to eight bytes, the lowest first.
    pub(super) fn little_endian(&mut self, count: usize) -> Option<u64> {
        let bytes = self.take(count)?;
        let shifted = bytes.iter().rev().fold(0, |n, b| (n << 8) | u64::from(*b));
        Some(shifted)
    }

    /// Seven bits a byte, the lowest first.
    pub(super) fn varint(&mut self) -> Option<u64> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    /// A varint that counts or points at bytes.
    pub(super) fn size(&mut self) -> Option<usize> {
        self.varint()?.try_into().ok()
    }

    /// Bytes with their length in front.
    pub(super) fn sized(&mut self) -> Option<&'a [u8]> {
        let count = self.size()?;
        self.take(count)
    }
}
