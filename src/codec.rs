//! Bounded binary encoding for compiled grammar tables.
//!
//! Strings are held once in a table ahead of the body. Every length is bounded
//! by the bytes that remain, recursion is bounded by depth, and every reference
//! a decoder reads is checked against what it refers to, so a malformed table
//! is refused instead of panicking or allocating without limit.
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use std::hash::Hash;

pub(crate) mod grammar;

const DEPTH: usize = 256;

pub(crate) type Result<T> = std::result::Result<T, String>;

#[derive(Default)]
pub(crate) struct Writer {
    body: Vec<u8>,
    ids: HashMap<String, u32>,
    strings: Vec<String>,
}

impl Writer {
    pub(crate) fn u8(&mut self, value: u8) {
        self.body.push(value);
    }

    pub(crate) fn u64(&mut self, mut value: u64) {
        while value >= 0x80 {
            self.body.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.body.push(value as u8);
    }

    pub(crate) fn u32(&mut self, value: u32) {
        self.u64(u64::from(value));
    }

    pub(crate) fn len(&mut self, value: usize) {
        self.u64(value as u64);
    }

    pub(crate) fn str(&mut self, text: &str) {
        let id = match self.ids.get(text) {
            Some(id) => *id,
            None => {
                let id = u32::try_from(self.strings.len()).unwrap_or(u32::MAX);
                self.ids.insert(text.to_string(), id);
                self.strings.push(text.to_string());
                id
            }
        };
        self.u32(id);
    }

    /// The magic, the string table, then the body.
    pub(crate) fn finish(self, magic: &[u8], limit: usize) -> Result<Vec<u8>> {
        let mut head = Self::default();
        head.len(self.strings.len());
        for text in &self.strings {
            head.len(text.len());
            head.body.extend_from_slice(text.as_bytes());
        }
        let size = magic.len() + head.body.len() + self.body.len();
        if size > limit {
            return Err("compiled grammar exceeds byte limit".into());
        }
        let mut bytes = Vec::with_capacity(size);
        bytes.extend_from_slice(magic);
        bytes.extend_from_slice(&head.body);
        bytes.extend_from_slice(&self.body);
        Ok(bytes)
    }
}

pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    strings: Vec<&'a str>,
    depth: usize,
    /// The rule count, once known, for checking rule references.
    pub(crate) rules: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Result<Self> {
        let mut reader = Self {
            bytes,
            at: 0,
            strings: Vec::new(),
            depth: 0,
            rules: 0,
        };
        let count = reader.len(1)?;
        let mut strings = Vec::with_capacity(count);
        for _ in 0..count {
            let len = reader.len(1)?;
            let raw = reader.take(len)?;
            strings.push(std::str::from_utf8(raw).map_err(|error| error.to_string())?);
        }
        reader.strings = strings;
        Ok(reader)
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(len)
            .filter(|end| *end <= self.bytes.len())
            .ok_or("compiled grammar is truncated")?;
        let raw = &self.bytes[self.at..end];
        self.at = end;
        Ok(raw)
    }

    pub(crate) fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub(crate) fn u64(&mut self) -> Result<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.u8()?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                if shift == 63 && byte > 1 {
                    break;
                }
                return Ok(value);
            }
        }
        Err("compiled grammar has an invalid integer".into())
    }

    pub(crate) fn u32(&mut self) -> Result<u32> {
        u32::try_from(self.u64()?).map_err(|_| "compiled grammar has an invalid integer".into())
    }

    /// A count of items each taking at least `min` bytes, bounded by what remains.
    pub(crate) fn len(&mut self, min: usize) -> Result<usize> {
        let len = usize::try_from(self.u64()?).map_err(|error| error.to_string())?;
        if len.saturating_mul(min.max(1)) > self.bytes.len() - self.at {
            return Err("compiled grammar length exceeds its bytes".into());
        }
        Ok(len)
    }

    pub(crate) fn str(&mut self) -> Result<&'a str> {
        let id = self.u32()? as usize;
        self.strings
            .get(id)
            .copied()
            .ok_or_else(|| "compiled grammar has an unknown string".into())
    }

    pub(crate) fn below(&mut self, bound: usize) -> Result<u32> {
        let value = self.u32()?;
        if value as usize >= bound {
            return Err("compiled grammar has a reference out of range".into());
        }
        Ok(value)
    }

    pub(crate) fn rule(&mut self) -> Result<u32> {
        self.below(self.rules)
    }

    pub(crate) fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth >= DEPTH {
            return Err("compiled grammar nests too deeply".into());
        }
        self.depth += 1;
        let result = read(self);
        self.depth -= 1;
        result
    }

    pub(crate) fn finish(self) -> Result<()> {
        if self.at != self.bytes.len() {
            return Err("compiled grammar has trailing bytes".into());
        }
        Ok(())
    }
}

pub(crate) trait Encode {
    fn encode(&self, out: &mut Writer);
}

pub(crate) trait Decode: Sized {
    fn decode(input: &mut Reader<'_>) -> Result<Self>;
}

macro_rules! unsigned {
    ($($ty:ty),*) => {$(
        impl Encode for $ty {
            fn encode(&self, out: &mut Writer) {
                out.u64(*self as u64);
            }
        }
        impl Decode for $ty {
            fn decode(input: &mut Reader<'_>) -> Result<Self> {
                <$ty>::try_from(input.u64()?)
                    .map_err(|_| "compiled grammar has an invalid integer".into())
            }
        }
    )*};
}
unsigned!(u8, u16, u32, u64, usize);

impl Encode for u128 {
    fn encode(&self, out: &mut Writer) {
        out.u64(*self as u64);
        out.u64((*self >> 64) as u64);
    }
}

impl Decode for u128 {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        let low = input.u64()?;
        let high = input.u64()?;
        Ok(u128::from(high) << 64 | u128::from(low))
    }
}

impl Encode for bool {
    fn encode(&self, out: &mut Writer) {
        out.u8(u8::from(*self));
    }
}

impl Decode for bool {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        match input.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err("compiled grammar has an invalid flag".into()),
        }
    }
}

impl Encode for char {
    fn encode(&self, out: &mut Writer) {
        out.u32(*self as u32);
    }
}

impl Decode for char {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        char::from_u32(input.u32()?).ok_or_else(|| "compiled grammar has an invalid mark".into())
    }
}

impl Encode for str {
    fn encode(&self, out: &mut Writer) {
        out.str(self);
    }
}

impl Encode for String {
    fn encode(&self, out: &mut Writer) {
        out.str(self);
    }
}

impl Decode for String {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        input.str().map(str::to_string)
    }
}

impl<T: Encode> Encode for Option<T> {
    fn encode(&self, out: &mut Writer) {
        match self {
            None => out.u8(0),
            Some(value) => {
                out.u8(1);
                value.encode(out);
            }
        }
    }
}

impl<T: Decode> Decode for Option<T> {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        match input.u8()? {
            0 => Ok(None),
            1 => T::decode(input).map(Some),
            _ => Err("compiled grammar has an invalid option".into()),
        }
    }
}

impl<T: Encode> Encode for [T] {
    fn encode(&self, out: &mut Writer) {
        out.len(self.len());
        for item in self {
            item.encode(out);
        }
    }
}

impl<T: Encode> Encode for Vec<T> {
    fn encode(&self, out: &mut Writer) {
        self.as_slice().encode(out);
    }
}

impl<T: Decode> Decode for Vec<T> {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        let len = input.len(1)?;
        let mut items = Vec::with_capacity(len);
        for _ in 0..len {
            items.push(T::decode(input)?);
        }
        Ok(items)
    }
}

impl<T: Encode> Encode for Box<[T]> {
    fn encode(&self, out: &mut Writer) {
        self.as_ref().encode(out);
    }
}

impl<T: Decode> Decode for Box<[T]> {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        Vec::decode(input).map(Vec::into_boxed_slice)
    }
}

impl<A: Encode, B: Encode> Encode for (A, B) {
    fn encode(&self, out: &mut Writer) {
        self.0.encode(out);
        self.1.encode(out);
    }
}

impl<A: Decode, B: Decode> Decode for (A, B) {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        Ok((A::decode(input)?, B::decode(input)?))
    }
}

/// Entries sorted by key, so the same map always encodes to the same bytes.
impl<K: Encode + Ord + Hash, V: Encode> Encode for HashMap<K, V> {
    fn encode(&self, out: &mut Writer) {
        let mut entries: Vec<_> = self.iter().collect();
        entries.sort_unstable_by(|left, right| left.0.cmp(right.0));
        out.len(entries.len());
        for (key, value) in entries {
            key.encode(out);
            value.encode(out);
        }
    }
}

impl<K: Decode + Eq + Hash, V: Decode> Decode for HashMap<K, V> {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        let len = input.len(2)?;
        let mut map = HashMap::with_capacity_and_hasher(len, Default::default());
        for _ in 0..len {
            let key = K::decode(input)?;
            if map.insert(key, V::decode(input)?).is_some() {
                return Err("compiled grammar repeats a key".into());
            }
        }
        Ok(map)
    }
}

impl<K: Encode + Ord + Hash> Encode for HashSet<K> {
    fn encode(&self, out: &mut Writer) {
        let mut keys: Vec<_> = self.iter().collect();
        keys.sort_unstable();
        out.len(keys.len());
        for key in keys {
            key.encode(out);
        }
    }
}

impl<K: Decode + Eq + Hash> Decode for HashSet<K> {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        let len = input.len(1)?;
        let mut set = HashSet::with_capacity_and_hasher(len, Default::default());
        for _ in 0..len {
            if !set.insert(K::decode(input)?) {
                return Err("compiled grammar repeats a key".into());
            }
        }
        Ok(set)
    }
}
