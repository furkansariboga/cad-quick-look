//! Reads ZIP archives and gzip files that are in memory. Every offset comes
//! from the file, so every access is checked.

use crate::model::{Error, Result};
use miniz_oxide::inflate::{decompress_to_vec_with_limit, TINFLStatus};
use std::cell::Cell;

/// The most that a compressed file may expand to, over all of its parts. Models
/// are text and compress well, but not a thousandfold.
fn budget(compressed: usize) -> usize {
    compressed.saturating_mul(40).clamp(64_000_000, 1_500_000_000)
}
const TOO_LARGE: &str = "The file is too large to preview.";
const DAMAGED: &str = "The ZIP archive is damaged.";

fn slice(data: &[u8], start: u64, length: u64) -> Option<&[u8]> {
    let start = usize::try_from(start).ok()?;
    let end = start.checked_add(usize::try_from(length).ok()?)?;
    data.get(start..end)
}
fn little(data: &[u8], at: usize, bytes: usize) -> Option<u64> {
    Some(data.get(at..at.checked_add(bytes)?)?.iter().rev().fold(0, |v, &b| v << 8 | u64::from(b)))
}

fn inflate(data: &[u8], limit: usize) -> Result<Vec<u8>> {
    decompress_to_vec_with_limit(data, limit).map_err(|e| match e.status {
        TINFLStatus::HasMoreOutput => Error::from(TOO_LARGE),
        _ => Error::from("The compressed data is damaged."),
    })
}

pub fn is_zip(data: &[u8]) -> bool {
    data.starts_with(b"PK\x03\x04")
}
pub fn is_gzip(data: &[u8]) -> bool {
    data.starts_with(&[0x1f, 0x8b])
}

pub fn gunzip(data: &[u8]) -> Result<Vec<u8>> {
    let body = gzip_body(data).ok_or("The compressed data is damaged.")?;
    inflate(body, budget(data.len()))
}
fn gzip_body(data: &[u8]) -> Option<&[u8]> {
    let flags = *data.get(3)?;
    let mut at = 10;
    if flags & 4 != 0 {
        at += 2 + little(data, at, 2)? as usize;
    }
    for flag in [8, 16] {
        if flags & flag != 0 {
            at += data.get(at..)?.iter().position(|&b| b == 0)? + 1; // name, comment
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    data.get(at..)
}

pub struct Entry {
    pub name: String,
    method: u64,
    compressed_size: u64,
    offset: u64,
}

pub struct Archive<'a> {
    data: &'a [u8],
    pub entries: Vec<Entry>,
    /// How much more may be unpacked.
    remaining: Cell<usize>,
}

impl<'a> Archive<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self> {
        let entries = Self::directory(data).ok_or(DAMAGED)?;
        Ok(Archive { data, entries, remaining: Cell::new(budget(data.len())) })
    }

    fn directory(data: &[u8]) -> Option<Vec<Entry>> {
        // The end record is the last thing in the file, before an optional comment.
        let last = data.len().checked_sub(22)?;
        let end = (last.saturating_sub(65535)..=last).rev().find(|&i| data[i..].starts_with(b"PK\x05\x06"))?;
        let mut count = little(data, end + 10, 2)?;
        let mut at = little(data, end + 16, 4)?;
        if at == 0xFFFF_FFFF || count == 0xFFFF {
            if let Some(locator) = end.checked_sub(20).filter(|&i| data[i..].starts_with(b"PK\x06\x07")) {
                let record = slice(data, little(data, locator + 8, 8)?, 56)?;
                if !record.starts_with(b"PK\x06\x06") {
                    return None;
                }
                count = little(record, 32, 8)?;
                at = little(record, 48, 8)?;
            }
        }
        let mut entries = Vec::new();
        for _ in 0..count {
            let h = slice(data, at, 46)?;
            if !h.starts_with(b"PK\x01\x02") {
                return None;
            }
            let (name, extra, comment) = (little(h, 28, 2)?, little(h, 30, 2)?, little(h, 32, 2)?);
            let mut fields = [little(h, 24, 4)?, little(h, 20, 4)?, little(h, 42, 4)?]; // size, compressed, offset
            let mut x = slice(data, at + 46 + name, extra)?;
            while let (Some(id), Some(length)) = (little(x, 0, 2), little(x, 2, 2)) {
                let Some(mut body) = slice(x, 4, length) else { break };
                if id == 1 {
                    // ZIP64: holds only the fields that didn't fit.
                    for f in fields.iter_mut().filter(|f| **f == 0xFFFF_FFFF) {
                        let Some(v) = little(body, 0, 8) else { break };
                        *f = v;
                        body = &body[8..];
                    }
                }
                x = &x[4 + length as usize..];
            }
            entries.push(Entry {
                name: String::from_utf8_lossy(slice(data, at + 46, name)?).into_owned(),
                method: little(h, 10, 2)?,
                compressed_size: fields[1],
                offset: fields[2],
            });
            at += 46 + name + extra + comment;
        }
        Some(entries)
    }

    /// Ignores case and a leading slash, like the packages that programs write.
    pub fn normalize(name: &str) -> String {
        name.replace('\\', "/").trim_start_matches('/').to_lowercase()
    }

    pub fn read(&self, entry: usize) -> Result<Vec<u8>> {
        let e = &self.entries[entry];
        let (flags, body) = self.locate(e).ok_or(DAMAGED)?;
        if flags & 1 != 0 {
            return Err("The file is encrypted.".into());
        }
        let remaining = self.remaining.get();
        if body.len() > remaining {
            return Err(TOO_LARGE.into());
        }
        let content = match e.method {
            0 => body.to_vec(),
            8 => inflate(body, remaining)?,
            _ => return Err("The ZIP archive uses an unsupported compression method.".into()),
        };
        // Data that unpacks to nothing takes time too.
        self.remaining.set(remaining - content.len().max(body.len()));
        Ok(content)
    }
    fn locate(&self, e: &Entry) -> Option<(u64, &'a [u8])> {
        let h = slice(self.data, e.offset, 30)?;
        let start = e.offset + 30 + little(h, 26, 2)? + little(h, 28, 2)?;
        Some((little(h, 6, 2)?, slice(self.data, start, e.compressed_size)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacking_to_nothing_also_costs() {
        let mut data = b"PK\x03\x04".to_vec();
        data.resize(30, 0);
        for i in 0..1000 {
            data.extend([u8::from(i == 999), 0, 0, 0xFF, 0xFF]); // an empty block
        }
        let entry = Entry { name: String::new(), method: 8, compressed_size: 5000, offset: 0 };
        let archive = Archive { data: &data, entries: vec![entry], remaining: Cell::new(15000) };
        for _ in 0..3 {
            assert!(archive.read(0).unwrap().is_empty());
        }
        assert!(archive.read(0).is_err());
    }
}
