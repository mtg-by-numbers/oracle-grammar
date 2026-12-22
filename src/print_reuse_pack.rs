//! Compact base64-encoded LEB128 gap lists for saved print/parse traces.
use super::Saved;
use rustc_hash::FxHashMap as HashMap;
use serde::{Deserialize, Serialize};

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const SYMBOLS: [u8; 256] = {
    let mut table = [u8::MAX; 256];
    let mut at = 0;
    while at < 64 {
        table[ALPHABET[at] as usize] = at as u8;
        at += 1;
    }
    table
};

/// Sorted ids as base64 of their LEB128 gaps.
pub fn pack_ids(ids: &[u32]) -> String {
    let mut bytes = Vec::with_capacity(ids.len() + 8);
    let mut previous = 0u32;
    for (index, id) in ids.iter().enumerate() {
        let mut gap = if index == 0 { *id } else { id - previous - 1 };
        previous = *id;
        loop {
            let low = (gap & 0x7f) as u8;
            gap >>= 7;
            bytes.push(if gap == 0 { low } else { low | 0x80 });
            if gap == 0 {
                break;
            }
        }
    }
    let mut text = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for chunk in bytes.chunks(3) {
        let word = chunk
            .iter()
            .enumerate()
            .fold(0u32, |w, (i, b)| w | u32::from(*b) << (16 - 8 * i));
        for at in 0..=chunk.len() {
            text.push(char::from(
                ALPHABET[(word >> (18 - 6 * at)) as usize & 0x3f],
            ));
        }
    }
    text
}

/// Decode a sorted id list written by [`pack_ids`].
pub fn unpack_ids(text: &str) -> Result<Vec<u32>, String> {
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    for chunk in text.as_bytes().chunks(4) {
        let mut word = 0u32;
        for (at, symbol) in chunk.iter().enumerate() {
            let value = SYMBOLS[usize::from(*symbol)];
            if value == u8::MAX {
                return Err("bad trace encoding".into());
            }
            word |= u32::from(value) << (18 - 6 * at);
        }
        bytes.extend((0..chunk.len().saturating_sub(1)).map(|i| (word >> (16 - 8 * i)) as u8));
    }
    let mut ids = Vec::new();
    let (mut gap, mut shift, mut previous) = (0u32, 0u32, None::<u32>);
    for byte in bytes {
        gap |= u32::from(byte & 0x7f)
            .checked_shl(shift)
            .ok_or("bad trace gap")?;
        shift += 7;
        if byte & 0x80 == 0 {
            let id = match previous {
                None => gap,
                Some(before) => before
                    .checked_add(gap)
                    .and_then(|v| v.checked_add(1))
                    .ok_or("bad trace id")?,
            };
            ids.push(id);
            previous = Some(id);
            (gap, shift) = (0, 0);
        }
    }
    Ok(ids)
}

/// The ids in exactly one of two sorted lists.
pub fn toggle_ids(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() || j < b.len() {
        match (a.get(i), b.get(j)) {
            (Some(x), Some(y)) if x == y => (i, j) = (i + 1, j + 1),
            (Some(x), Some(y)) if x < y => {
                out.push(*x);
                i += 1;
            }
            (Some(_), Some(y)) | (None, Some(y)) => {
                out.push(*y);
                j += 1;
            }
            (Some(x), None) => {
                out.push(*x);
                i += 1;
            }
            (None, None) => break,
        }
    }
    out
}

/// Sorted ids present in at least half of `lists`.
pub fn core_ids<'a>(
    lists: impl IntoIterator<Item = &'a str>,
    total: usize,
) -> Result<Vec<u32>, String> {
    if total == 0 {
        return Ok(Vec::new());
    }
    let mut counts: HashMap<u32, usize> = HashMap::default();
    for encoded in lists {
        for id in unpack_ids(encoded)? {
            *counts.entry(id).or_default() += 1;
        }
    }
    let mut core: Vec<u32> = counts
        .into_iter()
        .filter(|(_, count)| count * 2 >= total)
        .map(|(id, _)| id)
        .collect();
    core.sort_unstable();
    Ok(core)
}

/// One card or case's trace, packed with LEB128 gap base64 strings.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Packed {
    pub rules: String,
    pub prefixes: String,
    pub features: String,
    pub words: String,
    pub pairs: String,
    pub vocabulary: String,
    pub steps: u64,
    pub depth: usize,
}

impl Packed {
    pub fn new(saved: &Saved) -> Self {
        Self::from_saved(saved)
    }

    pub fn from_saved(saved: &Saved) -> Self {
        Self {
            rules: pack_ids(&saved.rules),
            prefixes: pack_ids(&saved.prefixes),
            features: pack_ids(&saved.features),
            words: pack_ids(&saved.words),
            pairs: pack_ids(&saved.pairs),
            vocabulary: pack_ids(&saved.vocabulary),
            steps: saved.steps,
            depth: saved.depth,
        }
    }

    pub fn to_saved(&self, core: &[u32]) -> Result<Saved, String> {
        let rules = unpack_ids(&self.rules)?;
        Ok(Saved {
            rules: if core.is_empty() {
                rules
            } else {
                toggle_ids(core, &rules)
            },
            prefixes: unpack_ids(&self.prefixes)?,
            features: unpack_ids(&self.features)?,
            words: unpack_ids(&self.words)?,
            pairs: unpack_ids(&self.pairs)?,
            vocabulary: unpack_ids(&self.vocabulary)?,
            steps: self.steps,
            depth: self.depth,
        })
    }

    pub fn with_rules(&self, rules: &[u32]) -> Self {
        Self {
            rules: pack_ids(rules),
            prefixes: self.prefixes.clone(),
            features: self.features.clone(),
            words: self.words.clone(),
            pairs: self.pairs.clone(),
            vocabulary: self.vocabulary.clone(),
            steps: self.steps,
            depth: self.depth,
        }
    }

    pub fn toggle_rules(&self, core: &[u32]) -> Result<Self, String> {
        if core.is_empty() {
            return Ok(self.clone());
        }
        let toggled = toggle_ids(core, &unpack_ids(&self.rules)?);
        Ok(self.with_rules(&toggled))
    }

    pub fn encoded_len(&self) -> usize {
        self.rules.len()
            + self.prefixes.len()
            + self.features.len()
            + self.words.len()
            + self.pairs.len()
            + self.vocabulary.len()
    }
}
