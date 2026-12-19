//! List shapes in compiled grammar tables.
use super::{ListShape, ListShapes, TAG_UNSEEN_EFFECT, TagMask, TagTable};
use crate::codec::{Decode, Encode, Reader, Result, Writer};
use crate::grammar::Rule;
use rustc_hash::FxHashMap as HashMap;

const TAGS: u32 = 512;

/// Most masks are empty or full; the rest name few tags.
impl Encode for TagMask {
    fn encode(&self, out: &mut Writer) {
        if self.is_empty() {
            out.u8(0);
        } else if self.is_all() {
            out.u8(1);
        } else {
            out.u8(2);
            let bits: Vec<u32> = (0..TAGS).filter(|bit| self.contains(*bit as u16)).collect();
            bits.encode(out);
        }
    }
}

impl Decode for TagMask {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        Ok(match input.u8()? {
            0 => Self::EMPTY,
            1 => Self::ALL,
            2 => {
                let mut mask = Self::EMPTY;
                for _ in 0..input.len(1)? {
                    mask.insert(input.below(TAGS as usize)? as u16);
                }
                mask
            }
            _ => return Err("compiled grammar has an invalid tag mask".into()),
        })
    }
}

impl Encode for ListShape {
    fn encode(&self, out: &mut Writer) {
        match self {
            Self::Empty => out.u8(0),
            Self::Array {
                min_len,
                max_len,
                first,
                last,
                required,
            } => {
                out.u8(1);
                min_len.encode(out);
                max_len.encode(out);
                first.encode(out);
                last.encode(out);
                required.encode(out);
            }
        }
    }
}

impl Decode for ListShape {
    fn decode(input: &mut Reader<'_>) -> Result<Self> {
        Ok(match input.u8()? {
            0 => Self::Empty,
            1 => Self::Array {
                min_len: usize::decode(input)?,
                max_len: Option::decode(input)?,
                first: TagMask::decode(input)?,
                last: TagMask::decode(input)?,
                required: Vec::decode(input)?,
            },
            _ => return Err("compiled grammar has an invalid list shape".into()),
        })
    }
}

fn tags(input: &mut Reader<'_>) -> Result<HashMap<String, u16>> {
    let tags = HashMap::<String, u16>::decode(input)?;
    if tags.values().any(|tag| u32::from(*tag) >= TAGS) {
        return Err("compiled grammar has an invalid tag".into());
    }
    Ok(tags)
}

impl ListShapes {
    pub(crate) fn encode(&self, out: &mut Writer) {
        let TagTable {
            kinds,
            effect_ops,
            next,
            all_effects,
        } = &self.tags;
        kinds.encode(out);
        effect_ops.encode(out);
        next.encode(out);
        all_effects.encode(out);
        self.rule_shapes.encode(out);
        self.rule_holes.encode(out);
    }

    pub(crate) fn decode(input: &mut Reader<'_>, rules: &[Rule]) -> Result<Self> {
        let kinds = tags(input)?;
        let effect_ops = tags(input)?;
        let next = u16::decode(input)?.min(TAG_UNSEEN_EFFECT);
        let tags = TagTable {
            kinds,
            effect_ops,
            next,
            all_effects: TagMask::decode(input)?,
        };
        let rule_shapes = Vec::decode(input)?;
        let rule_holes = Vec::decode(input)?;
        if rule_shapes.len() != rules.len() || rule_holes.len() != rules.len() {
            return Err("compiled grammar list shapes do not match its rules".into());
        }
        Ok(Self {
            tags,
            rule_shapes,
            rule_holes,
        })
    }
}
