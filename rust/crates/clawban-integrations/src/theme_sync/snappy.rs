//! Unpacking Snappy, which LevelDB packs its blocks with.

use super::bytes::Cursor;

/// Blocks are a few KB; a file that claims more than this is broken.
const MOST: usize = 16 * 1024 * 1024;

/// The unpacked bytes. `None` when `packed` isn't valid.
pub(super) fn unpack(packed: &[u8]) -> Option<Vec<u8>> {
    let mut packed = Cursor::new(packed);
    let size = packed.size().filter(|size| *size <= MOST)?;
    let mut out = Vec::with_capacity(size);
    while !packed.is_empty() {
        let tag = packed.byte()?;
        let upper = usize::from(tag >> 2);
        let (length, back) = match tag & 0b11 {
            0 => {
                let length = match upper {
                    0..60 => upper,
                    _ => usize::try_from(packed.little_endian(upper - 59)?).ok()?,
                };
                out.extend_from_slice(packed.take(length.checked_add(1)?)?);
                continue;
            }
            1 => {
                let high = usize::from(tag & 0xE0) << 3;
                ((upper & 7) + 4, high | usize::from(packed.byte()?))
            }
            kind => {
                let width = if kind == 2 { 2 } else { 4 };
                let back = packed.little_endian(width)?;
                (upper + 1, usize::try_from(back).ok()?)
            }
        };
        // The copy may run into what it is writing, which repeats it.
        let from = out.len().checked_sub(back).filter(|_| back > 0)?;
        if out.len() + length > size {
            return None;
        }
        for at in from..from + length {
            out.push(out[at]);
        }
    }
    (out.len() == size).then_some(out)
}
