//! The class of an ability: what kind it is, when it applies, what it costs
//! and the order of what it does, with everything else removed.
//!
//! Two abilities share a class when they differ only in whom they affect
//! (filters, references, sets), how many (numbers) and how long (durations).
//! The class keeps the name of a named mechanic, because without it every
//! parameterless mechanic would be one class, and the zones of a zone-change
//! event, because entering and leaving are different events. Presentation
//! wrappers add nothing to a class, as the contract erases them for meaning
//! checks.
use crate::HintError;
use crate::walk::{Shape, Site, Walker, schema};
use oracle_ir::ir::{Ability, Card};
use oracle_ir::tree::ToTree;
use oracle_ir_contract::value::Value;

/// The version of the class definition. A change to the kept types, the kept
/// names or the text form below changes it, and so every id.
pub const CLASS_VERSION: u32 = 1;

/// The declared types whose variants make a class. Every other type is a
/// parameter of the class: it is walked, since it can hold these, but it adds
/// no word of its own.
pub(crate) const KEPT_TYPES: &[&str] = &[
    "Ability",
    "CastingRule",
    "Change",
    "CostPart",
    "EventChange",
    "EventSpec",
    "Instruction",
    "Keyword",
    "KeywordAction",
    "ManaProduction",
    "ObjectEvent",
    "Operation",
    "PlayerEvent",
    "PlayerRule",
    "ReplacementEvent",
    "RuleChange",
    "StaticKind",
    "TargetKind",
];

/// Wrappers that carry presentation only: `(type, variant)`.
pub(crate) const PRESENTATION: &[(&str, &str)] =
    &[("Ability", "WithPresentation"), ("Keyword", "WithReminder")];

/// A vocabulary word kept in the class: the mechanic's name.
pub(crate) const KEPT_WORDS: &[&str] = &["Mechanic"];

/// A field kept in the class, by its owner: the keyword that names a cost
/// branch, and the zones that say which zone change an event is. Each is a
/// string or an enum of unit variants.
pub(crate) const KEPT_FIELDS: &[(&str, &str)] = &[
    ("Ability::CostBranch", "keyword"),
    ("Ability::CostOptions", "keyword"),
    ("EventSpec::ZoneChange", "from"),
    ("EventSpec::ZoneChange", "to"),
    ("ReplacementEvent::ZoneChange", "from"),
    ("ReplacementEvent::ZoneChange", "to"),
];

/// A class, as its skeleton text. The text is the definition; the id is a
/// short name for it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AbilityClass {
    skeleton: String,
}

/// A 64-bit name for a skeleton, written `c<version>-<16 hex digits>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClassId(pub u64);

impl std::fmt::Display for ClassId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "c{CLASS_VERSION}-{:016x}", self.0)
    }
}

impl AbilityClass {
    /// For example `Ability::Activated(CostPart::TapSymbol
    /// Instruction::Effect(Operation::AddMana(ManaProduction::Amount)))`.
    pub fn skeleton(&self) -> &str {
        &self.skeleton
    }

    /// FNV-1a over the skeleton text: the same on every platform and build.
    pub fn id(&self) -> ClassId {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for byte in self.skeleton.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        ClassId(hash)
    }
}

/// The class of one ability, nested abilities included.
pub fn ability_class(ability: &Ability) -> Result<AbilityClass, HintError> {
    let value: Value = ability.to_tree();
    let mut walker = Walker::new(schema()?, Skeleton::default());
    walker.named("Ability", &value)?;
    Ok(AbilityClass {
        skeleton: walker.shape.text,
    })
}

/// The class of each printed ability of a face, in printed order.
pub fn face_classes(card: &Card) -> Result<Vec<AbilityClass>, HintError> {
    card.abilities.iter().map(ability_class).collect()
}

#[derive(Default)]
struct Skeleton {
    text: String,
    /// Whether the innermost open group already holds a word.
    filled: Vec<bool>,
}

impl Skeleton {
    fn word(&mut self, write: impl FnOnce(&mut String)) {
        match self.filled.last_mut() {
            Some(true) => self.text.push(' '),
            Some(filled) => {
                *filled = true;
                self.text.push('(');
            }
            None => {
                if !self.text.is_empty() {
                    self.text.push(' ');
                }
            }
        }
        write(&mut self.text);
    }
}

fn presentation(ty: &str, variant: &str) -> bool {
    PRESENTATION.contains(&(ty, variant))
}

fn kept_field<'a>(at: Site<'a>) -> Option<&'a str> {
    at.field
        .filter(|field| KEPT_FIELDS.contains(&(at.owner, *field)))
}

impl Shape for Skeleton {
    fn enter(&mut self, at: Site, ty: &str, variant: &str) -> bool {
        if let Some(field) = kept_field(at) {
            self.word(|text| {
                text.push_str(field);
                text.push('=');
                text.push_str(variant);
            });
        } else if KEPT_TYPES.contains(&ty) && !presentation(ty, variant) {
            self.word(|text| {
                text.push_str(ty);
                text.push_str("::");
                text.push_str(variant);
            });
            self.filled.push(false);
        }
        true
    }

    fn leave(&mut self, at: Site, ty: &str, variant: &str) {
        if kept_field(at).is_none()
            && KEPT_TYPES.contains(&ty)
            && !presentation(ty, variant)
            && self.filled.pop() == Some(true)
        {
            self.text.push(')');
        }
    }

    fn leaf(&mut self, at: Site, ty: &str, value: &Value) {
        let Some(name) = value.as_str() else {
            return;
        };
        if KEPT_WORDS.contains(&ty) {
            self.word(|text| {
                text.push_str(ty);
                text.push_str("::");
                text.push_str(name);
            });
        } else if let Some(field) = kept_field(at) {
            self.word(|text| {
                text.push_str(field);
                text.push('=');
                // A name is one word. Anything else is escaped and quoted, so
                // an edited string cannot be read as skeleton structure.
                if !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
                    text.push_str(name);
                } else {
                    text.push('"');
                    text.extend(name.escape_default());
                    text.push('"');
                }
            });
        }
    }
}
