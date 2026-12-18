use crate::ir::TableResource;
use std::collections::HashSet;
use std::{fs, path::Path};

pub const MAX_TABLES: usize = 256;
pub const MAX_ELEMENTS: usize = 65536;
pub const MAX_BYTES: usize = 1048576;

pub fn admitted(word: u32) -> bool {
    let exponent = word & 0x7f800000;
    exponent != 0x7f800000 && (exponent != 0 || word & 0x007fffff == 0)
}
pub fn verify(tables: &[TableResource]) -> Result<(), String> {
    if tables.len() > MAX_TABLES {
        return Err("table resource count exceeds 256".into());
    }
    let mut bytes = 0usize;
    let mut names = HashSet::new();
    for (id, table) in tables.iter().enumerate() {
        if table.id as usize != id {
            return Err("table IDs must be dense declaration-order ordinals".into());
        }
        let mut name = table.name.bytes();
        if !name
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
            || !name.all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || !names.insert(&table.name)
        {
            return Err("table names must be unique ASCII identifiers".into());
        }
        if !(1..=MAX_ELEMENTS).contains(&table.elements.len()) {
            return Err("table length must be 1..65536".into());
        }
        bytes = bytes
            .checked_add(
                table
                    .elements
                    .len()
                    .checked_mul(4)
                    .ok_or("table byte overflow")?,
            )
            .ok_or("table byte overflow")?;
        if bytes > MAX_BYTES {
            return Err("aggregate table element data exceeds 1048576 bytes".into());
        }
        if table.elements.iter().any(|word| !admitted(*word)) {
            return Err("table words must be finite normal f32 or signed zero; nonfinite/subnormal words are refused".into());
        }
    }
    Ok(())
}
pub fn read(elements: &[u32], index: i32) -> u32 {
    let bounded = index.clamp(0, elements.len() as i32 - 1);
    elements[bounded as usize]
}
pub fn read_wrap(elements: &[u32], index: i32) -> u32 {
    elements[index.rem_euclid(elements.len() as i32) as usize]
}
pub fn lerp_wrap(elements: &[u32], index: i32, fraction: f32) -> u32 {
    let index = index.rem_euclid(elements.len() as i32) as usize;
    let next = if index + 1 == elements.len() { 0 } else { index + 1 };
    let (first, second) = (elements[index], elements[next]);
    let raw = fraction.to_bits();
    let exponent = raw & 0x7f800000;
    let effective = if raw & 0x80000000 != 0 || exponent == 0 || exponent == 0x7f800000 { 0 } else { raw.min(0x3f800000) };
    if effective == 0 || first == second { return first; }
    if effective == 0x3f800000 { return second; }
    let a = f32::from_bits(first);
    let b = f32::from_bits(second);
    let difference = crate::ir::module_f32("-", b, a);
    let scaled = crate::ir::module_f32("*", difference, f32::from_bits(effective));
    crate::ir::module_f32("+", a, scaled).to_bits()
}
pub fn cycle(elements: &[u32], phase: f32) -> u32 {
    let magnitude = phase.to_bits() & 0x7fffffff;
    let phase = if magnitude < 0x00800000 || magnitude >= 0x4b000000 { 0.0 } else { phase };
    let magic = if phase < 0.0 { -8388608.0 } else { 8388608.0 };
    let nearest = crate::ir::module_f32("-", crate::ir::module_f32("+", phase, magic), magic);
    let floor = if nearest > phase { crate::ir::module_f32("-", nearest, 1.0) } else { nearest };
    let wrapped = crate::ir::module_f32("-", phase, floor);
    let wrapped = if wrapped >= 1.0 { 0.0 } else { wrapped };
    let scaled = crate::ir::module_f32("*", wrapped, elements.len() as f32);
    let scaled = if scaled >= 0.0 && scaled < elements.len() as f32 { scaled } else { 0.0 };
    let index = scaled as usize;
    let fraction = crate::ir::module_f32("-", scaled, index as f32);
    lerp_wrap(elements, index as i32, fraction)
}
pub fn content_sha256(elements: &[u32]) -> String {
    let mut bytes = b"musicalq-table-resource-v1\0".to_vec();
    bytes.extend_from_slice(&(elements.len() as u32).to_le_bytes());
    for word in elements {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    sha256(&bytes)
}
#[derive(Clone, Debug)]
pub struct Storage {
    pub id: u32,
    pub section: String,
    pub offset: u32,
    pub count: usize,
}
pub fn audit_object(path: &Path, tables: &[TableResource]) -> Result<Vec<Storage>, String> {
    audit_object_bytes(&fs::read(path).map_err(|e| e.to_string())?, tables)
}
pub fn audit_object_bytes(bytes: &[u8], tables: &[TableResource]) -> Result<Vec<Storage>, String> {
    verify(tables)?;
    let bad = || "invalid table COFF storage".to_string();
    let word = |at: usize| -> Result<u32, String> {
        Ok(u32::from_le_bytes(
            bytes.get(at..at + 4).ok_or_else(bad)?.try_into().unwrap(),
        ))
    };
    let short = |at: usize| -> Result<u16, String> {
        Ok(u16::from_le_bytes(
            bytes.get(at..at + 2).ok_or_else(bad)?.try_into().unwrap(),
        ))
    };
    if short(0)? != 0x8664 || short(16)? != 0 {
        return Err(bad());
    }
    let sections = short(2)? as usize;
    let symbols = word(8)? as usize;
    let count = word(12)? as usize;
    let strings = symbols
        .checked_add(count.checked_mul(18).ok_or_else(bad)?)
        .ok_or_else(bad)?;
    let string_end = strings
        .checked_add(word(strings)? as usize)
        .ok_or_else(bad)?;
    if string_end > bytes.len() {
        return Err(bad());
    }
    let string = |offset: usize| -> Result<String, String> {
        if offset < 4 {
            return Err(bad());
        }
        let start = strings.checked_add(offset).ok_or_else(bad)?;
        let rest = bytes.get(start..string_end).ok_or_else(bad)?;
        let end = rest.iter().position(|b| *b == 0).ok_or_else(bad)?;
        std::str::from_utf8(&rest[..end])
            .map(str::to_owned)
            .map_err(|_| bad())
    };
    let mut found = vec![None; tables.len()];
    let mut i = 0usize;
    while i < count {
        let at = symbols + i * 18;
        let raw = bytes.get(at..at + 18).ok_or_else(bad)?;
        let name = if word(at)? == 0 {
            string(word(at + 4)? as usize)?
        } else {
            std::str::from_utf8(&raw[..raw[..8].iter().position(|b| *b == 0).unwrap_or(8)])
                .map_err(|_| bad())?
                .to_owned()
        };
        if let Some(id) = name.strip_prefix("aud_table_") {
            let id = id.parse::<usize>().map_err(|_| bad())?;
            let table = tables.get(id).ok_or_else(bad)?;
            if found[id].is_some() {
                return Err("duplicate table COFF symbol".into());
            }
            let section = short(at + 12)? as usize;
            if section == 0 || section > sections {
                return Err(bad());
            }
            let header = 20 + (section - 1) * 40;
            let flags = word(header + 36)?;
            let alignment = (flags >> 20) & 15;
            if flags & 0x40000040 != 0x40000040
                || flags & 0xa0000000 != 0
                || !(3..=14).contains(&alignment)
            {
                return Err("table COFF section must be initialized, readonly, nonexecuting and at least four-byte aligned".into());
            }
            let offset = word(at + 8)?;
            let size = table.elements.len() * 4;
            let section_size = word(header + 16)? as usize;
            if offset % 4 != 0
                || (offset as usize)
                    .checked_add(size)
                    .is_none_or(|end| end > section_size)
            {
                return Err(bad());
            }
            let start = (word(header + 20)? as usize)
                .checked_add(offset as usize)
                .ok_or_else(bad)?;
            let actual = bytes.get(start..start + size).ok_or_else(bad)?;
            for (raw, expected) in actual.chunks_exact(4).zip(&table.elements) {
                if u32::from_le_bytes(raw.try_into().unwrap()) != *expected {
                    return Err("table COFF element word mismatch".into());
                }
            }
            let raw_name = bytes.get(header..header + 8).ok_or_else(bad)?;
            let section_name = if raw_name[0] == b'/' {
                let text = std::str::from_utf8(
                    &raw_name[1..raw_name.iter().position(|b| *b == 0).unwrap_or(8)],
                )
                .map_err(|_| bad())?;
                string(text.parse().map_err(|_| bad())?)?
            } else {
                std::str::from_utf8(&raw_name[..raw_name.iter().position(|b| *b == 0).unwrap_or(8)])
                    .map_err(|_| bad())?
                    .to_owned()
            };
            found[id] = Some(Storage {
                id: table.id,
                section: section_name,
                offset,
                count: table.elements.len(),
            });
        }
        i = i.checked_add(1 + raw[17] as usize).ok_or_else(bad)?;
        if i > count {
            return Err(bad());
        }
    }
    found
        .into_iter()
        .map(|v| v.ok_or_else(|| "missing table COFF symbol".into()))
        .collect()
}
pub fn sha256(bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(bytes);
    hash.finish()
}

pub(crate) struct Sha256 {
    words: [u32; 8],
    tail: [u8; 64],
    length: u64,
}

impl Sha256 {
    pub(crate) fn new() -> Self {
        Self {
            words: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            tail: [0; 64],
            length: 0,
        }
    }

    pub(crate) fn update(&mut self, mut bytes: &[u8]) {
        let buffered = (self.length % 64) as usize;
        self.length = self.length.wrapping_add(bytes.len() as u64);
        if buffered != 0 {
            let copied = bytes.len().min(64 - buffered);
            self.tail[buffered..buffered + copied].copy_from_slice(&bytes[..copied]);
            if buffered + copied < 64 {
                return;
            }
            sha256_block(&mut self.words, &self.tail);
            bytes = &bytes[copied..];
        }
        let (blocks, tail) = bytes.as_chunks::<64>();
        for block in blocks {
            sha256_block(&mut self.words, block);
        }
        self.tail[..tail.len()].copy_from_slice(tail);
    }

    pub(crate) fn finish(mut self) -> String {
        let buffered = (self.length % 64) as usize;
        let mut padding = [0; 128];
        padding[..buffered].copy_from_slice(&self.tail[..buffered]);
        padding[buffered] = 0x80;
        let length = if buffered < 56 { 64 } else { 128 };
        padding[length - 8..length].copy_from_slice(&self.length.wrapping_mul(8).to_be_bytes());
        for block in padding[..length].as_chunks::<64>().0 {
            sha256_block(&mut self.words, block);
        }
        self.words.into_iter().map(|word| format!("{word:08x}")).collect()
    }
}

fn sha256_block(h: &mut [u32; 8], block: &[u8; 64]) {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut w = [0u32; 64];
    for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
        w[i] = u32::from_be_bytes(*word);
    }
    for i in 16..64 {
        let a = w[i - 15];
        let b = w[i - 2];
        w[i] = w[i - 16]
            .wrapping_add(a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3))
            .wrapping_add(w[i - 7])
            .wrapping_add(b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10));
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut z] = *h;
    for i in 0..64 {
        let t1 = z
            .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
            .wrapping_add((e & f) ^ (!e & g))
            .wrapping_add(K[i])
            .wrapping_add(w[i]);
        let t2 = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22))
            .wrapping_add((a & b) ^ (a & c) ^ (b & c));
        z = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (word, value) in h.iter_mut().zip([a, b, c, d, e, f, g, z]) {
        *word = word.wrapping_add(value);
    }
}

#[cfg(test)]
mod digest_tests {
    use super::{sha256, Sha256};

    #[test]
    fn incremental_sha256_matches_independent_padding_vectors() {
        for (length, expected) in [
            (0, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
            (55, "463eb28e72f82e0a96c0a4cc53690c571281131f672aa229e0d45ae59b598b59"),
            (56, "da2ae4d6b36748f2a318f23e7ab1dfdf45acdc9d049bd80e59de82a60895f562"),
            (63, "29af2686fd53374a36b0846694cc342177e428d1647515f078784d69cdb9e488"),
            (64, "fdeab9acf3710362bd2658cdc9a29e8f9c757fcf9811603a8c447cd1d9151108"),
            (65, "4bfd2c8b6f1eec7a2afeb48b934ee4b2694182027e6d0fc075074f2fabb31781"),
            (119, "da18797ed7c3a777f0847f429724a2d8cd5138e6ed2895c3fa1a6d39d18f7ec6"),
            (120, "f52b23db1fbb6ded89ef42a23ce0c8922c45f25c50b568a93bf1c075420bbb7c"),
            (128, "471fb943aa23c511f6f72f8d1652d9c880cfa392ad80503120547703e56a2be5"),
            (1025, "bc0b6b10b89b9487a12fda2a8cc13194e7091c217aabf8b92846274026f4bcd0"),
        ] {
            let input: Vec<_> = (0..length).map(|index| (index % 251) as u8).collect();
            assert_eq!(sha256(&input), expected, "length {length}");
            for size in [1, 7, 31, 55, 56, 63, 64, 65, 129] {
                let mut state = Sha256::new();
                for chunk in input.chunks(size) {
                    state.update(chunk);
                    state.update(&[]);
                }
                assert_eq!(state.finish(), expected, "length {length}, chunk {size}");
            }
        }
    }
}
