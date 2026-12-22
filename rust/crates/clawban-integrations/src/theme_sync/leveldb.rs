//! Reading the records out of LevelDB's files: sorted tables (`.ldb`, `.sst`) and write-ahead logs (`.log`). It works on
//! bytes alone, so it can't open, lock or change a database. What is broken or cut short is skipped.

use std::collections::BTreeMap;

use super::bytes::Cursor;
use super::snappy;

/// How a table ends.
const TABLE_MAGIC: [u8; 8] = [0x57, 0xFB, 0x80, 0x8B, 0x24, 0x75, 0x47, 0xDB];
/// Two block handles, padding and the magic number.
const FOOTER: usize = 48;
/// A log is made of blocks this big, and no record crosses from one to the next.
const LOG_BLOCK: usize = 32 * 1024;
/// A record's checksum, length and kind.
const LOG_HEADER: usize = 7;

const DELETED: u8 = 0;
const PUT: u8 = 1;

/// The newest record of each key, from any number of files read in any order.
#[derive(Debug, Default)]
pub(super) struct Records {
    /// By key: when it was written, and the value unless that deleted it.
    newest: BTreeMap<Vec<u8>, (u64, Option<Vec<u8>>)>,
}

impl Records {
    /// Every key that has a value.
    pub(super) fn into_live(self) -> impl Iterator<Item = (Vec<u8>, Vec<u8>)> {
        let live = |(key, (_, value)): (_, (_, Option<_>))| Some((key, value?));
        self.newest.into_iter().filter_map(live)
    }

    fn add(&mut self, key: &[u8], sequence: u64, value: Option<&[u8]>) {
        if self.newest.get(key).is_none_or(|(at, _)| *at <= sequence) {
            let value = value.map(<[u8]>::to_vec);
            self.newest.insert(key.to_vec(), (sequence, value));
        }
    }

    /// Adds what a sorted table holds.
    pub(super) fn add_table(&mut self, file: &[u8]) {
        for block in table_blocks(file).unwrap_or_default() {
            each_entry(&block, |key, value| {
                let Some((key, tag)) = key.split_last_chunk::<8>() else {
                    return;
                };
                let tag = u64::from_le_bytes(*tag);
                match (tag & 0xFF) as u8 {
                    PUT => self.add(key, tag >> 8, Some(value)),
                    DELETED => self.add(key, tag >> 8, None),
                    _ => {}
                }
            });
        }
    }

    /// Adds what a write-ahead log holds.
    pub(super) fn add_log(&mut self, file: &[u8]) {
        // A write too long for one block is cut into a first, middle and last record.
        let mut pieces: Option<Vec<u8>> = None;
        for block in file.chunks(LOG_BLOCK) {
            let mut block = Cursor::new(block);
            while let Some(header) = block.take(LOG_HEADER) {
                let length = usize::from(u16::from_le_bytes([header[4], header[5]]));
                let Some(record) = block.take(length) else {
                    break;
                };
                match header[6] {
                    1 => {
                        pieces = None;
                        self.add_batch(record);
                    }
                    2 => pieces = Some(record.to_vec()),
                    3 => {
                        if let Some(pieces) = &mut pieces {
                            pieces.extend_from_slice(record);
                        }
                    }
                    4 => {
                        if let Some(mut whole) = pieces.take() {
                            whole.extend_from_slice(record);
                            self.add_batch(&whole);
                        }
                    }
                    // The rest of the block is padding.
                    _ => break,
                }
            }
        }
    }

    /// Adds one write, as far as it can be read.
    fn add_batch(&mut self, batch: &[u8]) -> Option<()> {
        let mut batch = Cursor::new(batch);
        let first = batch.little_endian(8)?;
        let count = batch.little_endian(4)?;
        for sequence in (0..count).map(|i| first.wrapping_add(i)) {
            let kind = batch.byte()?;
            let key = batch.sized()?;
            match kind {
                PUT => self.add(key, sequence, Some(batch.sized()?)),
                DELETED => self.add(key, sequence, None),
                _ => return None,
            }
        }
        Some(())
    }
}

/// The table's blocks of entries, unpacked.
fn table_blocks(file: &[u8]) -> Option<Vec<Vec<u8>>> {
    let footer = &file[file.len().checked_sub(FOOTER)?..];
    if !footer.ends_with(&TABLE_MAGIC) {
        return None;
    }
    let mut footer = Cursor::new(footer);
    // The first handle is for a block about blocks.
    handle(&mut footer)?;
    let index = block(file, handle(&mut footer)?)?;
    let mut blocks = Vec::new();
    each_entry(&index, |_, value| {
        let found = handle(&mut Cursor::new(value)).and_then(|at| block(file, at));
        blocks.extend(found);
    });
    Some(blocks)
}

/// Where a block starts and how long it is.
fn handle(from: &mut Cursor<'_>) -> Option<(usize, usize)> {
    Some((from.size()?, from.size()?))
}

fn block(file: &[u8], (start, size): (usize, usize)) -> Option<Vec<u8>> {
    let mut file = Cursor::new(file.get(start..)?);
    let bytes = file.take(size)?;
    match file.byte()? {
        0 => Some(bytes.to_vec()),
        1 => snappy::unpack(bytes),
        _ => None,
    }
}

/// Goes through a block's entries. Each key leaves out what it has in common with the one before.
fn each_entry(block: &[u8], mut found: impl FnMut(&[u8], &[u8])) {
    let Some((rest, restarts)) = block.split_last_chunk::<4>() else {
        return;
    };
    let restarts = usize::try_from(u32::from_le_bytes(*restarts)).unwrap_or(usize::MAX);
    let entries = restarts
        .checked_mul(4)
        .and_then(|size| rest.len().checked_sub(size));
    let Some(entries) = entries else {
        return;
    };
    let mut entries = Cursor::new(&rest[..entries]);
    let mut key = Vec::new();
    while let Some(value) = next_entry(&mut entries, &mut key) {
        found(&key, value);
    }
}

fn next_entry<'a>(entries: &mut Cursor<'a>, key: &mut Vec<u8>) -> Option<&'a [u8]> {
    let (shared, own, value) = (entries.size()?, entries.size()?, entries.size()?);
    if shared > key.len() {
        return None;
    }
    key.truncate(shared);
    key.extend_from_slice(entries.take(own)?);
    entries.take(value)
}
