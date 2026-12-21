//! How large one face can be: the figures a backend sizes its buffers from.
//!
//! Every figure is an upper bound read from the tree. A bound is never
//! rounded down: where the text leaves a number open, the bound says so
//! (`Varies`, `Unbounded`) instead of naming a guess.
use crate::HintError;
use crate::walk::{Shape, Site, Walker, schema};
use oracle_ir::ir::{
    Ability, Announcement, Card, Count, Expr, Instruction, ModeRepetition, ModeSelection, Property,
    TargetSpec,
};
use oracle_ir::tree::ToTree;
use oracle_ir::visit::{Visitor, Walk};
use oracle_ir_contract::value::Value;

/// The most of something the text allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    /// A number stated by the text.
    AtMost(u64),
    /// A number computed as the ability is announced or resolves. `on_x`
    /// says the computation reads an announced or recorded X.
    Varies { on_x: bool },
    /// No number: "any number of", or one per player.
    Unbounded,
}

impl Bound {
    const NONE: Self = Self::AtMost(0);

    fn plus(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unbounded, _) | (_, Self::Unbounded) => Self::Unbounded,
            (Self::Varies { on_x: a }, Self::Varies { on_x: b }) => Self::Varies { on_x: a || b },
            (varies @ Self::Varies { .. }, _) | (_, varies @ Self::Varies { .. }) => varies,
            (Self::AtMost(a), Self::AtMost(b)) => Self::AtMost(a.saturating_add(b)),
        }
    }

    fn times(self, count: u64) -> Self {
        match self {
            Self::AtMost(each) => Self::AtMost(each.saturating_mul(count)),
            open => open,
        }
    }

    /// The larger bound. An open bound is larger than any stated number.
    pub fn wider(self, other: Self) -> Self {
        match (self, other) {
            (Self::AtMost(a), Self::AtMost(b)) => Self::AtMost(a.max(b)),
            (Self::Varies { on_x: a }, Self::Varies { on_x: b }) => Self::Varies { on_x: a || b },
            (Self::Unbounded, _) | (_, Self::Unbounded) => Self::Unbounded,
            (varies @ Self::Varies { .. }, _) | (_, varies @ Self::Varies { .. }) => varies,
        }
    }

    fn on_x(self) -> bool {
        matches!(self, Self::Varies { on_x: true })
    }
}

/// The extents of one face. "One printed ability" counts everything nested in
/// it: granted and token abilities, modes, delayed and reflexive programs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extents {
    /// Printed abilities on the face.
    pub abilities: u32,
    /// Ability nodes on the face, nested ones included and presentation
    /// wrappers not counted.
    pub ability_nodes: u32,
    /// The most instructions in one printed ability.
    pub instructions: u32,
    /// The most receipts, one per `Instruction::Effect`, in one printed ability.
    pub effects: u32,
    /// The most target slots one announcement can hold, with the slots of the
    /// modes it lets its chooser pick.
    pub target_slots: Bound,
    /// The most targets one announcement can ask for, likewise.
    pub targets: Bound,
    /// The most options one mode selection offers.
    pub mode_options: u32,
    /// The most modes one selection lets its chooser pick.
    pub modes_chosen: Bound,
    /// The deepest nesting of declared nodes in one printed ability.
    pub tree_depth: u32,
    /// Whether a bound above varies with X.
    pub depends_on_x: bool,
}

impl Extents {
    pub const EMPTY: Self = Self {
        abilities: 0,
        ability_nodes: 0,
        instructions: 0,
        effects: 0,
        target_slots: Bound::NONE,
        targets: Bound::NONE,
        mode_options: 0,
        modes_chosen: Bound::NONE,
        tree_depth: 0,
        depends_on_x: false,
    };

    /// Widen to cover `other` too: the extents of a pool are the fold of its
    /// faces' extents.
    pub fn cover(&mut self, other: &Self) {
        self.abilities = self.abilities.max(other.abilities);
        self.ability_nodes = self.ability_nodes.max(other.ability_nodes);
        self.instructions = self.instructions.max(other.instructions);
        self.effects = self.effects.max(other.effects);
        self.target_slots = self.target_slots.wider(other.target_slots);
        self.targets = self.targets.wider(other.targets);
        self.mode_options = self.mode_options.max(other.mode_options);
        self.modes_chosen = self.modes_chosen.wider(other.modes_chosen);
        self.tree_depth = self.tree_depth.max(other.tree_depth);
        self.depends_on_x |= other.depends_on_x;
    }
}

/// The extents of one face.
pub fn face_extents(card: &Card) -> Result<Extents, HintError> {
    let schema = schema()?;
    let mut extents = Extents::EMPTY;
    extents.abilities = count(card.abilities.len());
    for ability in &card.abilities {
        let mut one = Counter::default();
        ability.walk(&mut one);
        let value: Value = ability.to_tree();
        let mut depth = Walker::new(schema, Depth);
        depth.named("Ability", &value)?;
        extents.ability_nodes = extents.ability_nodes.saturating_add(one.ability_nodes);
        extents.instructions = extents.instructions.max(one.instructions);
        extents.effects = extents.effects.max(one.effects);
        extents.target_slots = extents.target_slots.wider(one.target_slots);
        extents.targets = extents.targets.wider(one.targets);
        extents.mode_options = extents.mode_options.max(one.mode_options);
        extents.modes_chosen = extents.modes_chosen.wider(one.modes_chosen);
        extents.tree_depth = extents.tree_depth.max(depth.depth);
    }
    extents.depends_on_x =
        extents.target_slots.on_x() || extents.targets.on_x() || extents.modes_chosen.on_x();
    Ok(extents)
}

fn count(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

struct Depth;

impl Shape for Depth {
    fn enter(&mut self, _: Site, _: &str, _: &str) -> bool {
        true
    }
    fn leave(&mut self, _: Site, _: &str, _: &str) {}
    fn leaf(&mut self, _: Site, _: &str, _: &Value) {}
}

struct Counter {
    ability_nodes: u32,
    instructions: u32,
    effects: u32,
    target_slots: Bound,
    targets: Bound,
    mode_options: u32,
    modes_chosen: Bound,
}

impl Default for Counter {
    fn default() -> Self {
        Self {
            ability_nodes: 0,
            instructions: 0,
            effects: 0,
            target_slots: Bound::NONE,
            targets: Bound::NONE,
            mode_options: 0,
            modes_chosen: Bound::NONE,
        }
    }
}

impl Visitor for Counter {
    fn ability(&mut self, ability: &Ability) -> bool {
        if !matches!(ability, Ability::WithPresentation { .. }) {
            self.ability_nodes = self.ability_nodes.saturating_add(1);
        }
        true
    }

    fn instruction(&mut self, instruction: &Instruction) -> bool {
        self.instructions = self.instructions.saturating_add(1);
        if matches!(instruction, Instruction::Effect { .. }) {
            self.effects = self.effects.saturating_add(1);
        }
        true
    }

    // The hook also runs for each mode's own announcement. Its bound is
    // never larger than the bound of the announcement that offers the mode.
    fn announcement(&mut self, announcement: &Announcement) -> bool {
        self.target_slots = self
            .target_slots
            .wider(announced(announcement, &|_| Bound::AtMost(1)));
        self.targets = self
            .targets
            .wider(announced(announcement, &|slot| most(&slot.count)));
        if let Some(modes) = &announcement.modes {
            self.mode_options = self.mode_options.max(count(modes.options.len()));
            self.modes_chosen = self.modes_chosen.wider(modes_chosen(modes));
        }
        true
    }
}

/// A slot measure summed over an announcement and the modes it can add.
fn announced(announcement: &Announcement, slot: &impl Fn(&TargetSpec) -> Bound) -> Bound {
    let own = announcement
        .targets
        .iter()
        .map(slot)
        .fold(Bound::NONE, Bound::plus);
    let Some(modes) = &announcement.modes else {
        return own;
    };
    let mut each: Vec<Bound> = modes
        .options
        .iter()
        .map(|mode| announced(&mode.announcement, slot))
        .collect();
    let largest = each.iter().copied().fold(Bound::NONE, Bound::wider);
    if largest == Bound::NONE {
        return own;
    }
    let repeats = modes.rules.repetition == ModeRepetition::MayRepeat;
    let added = match (modes_chosen(modes), repeats) {
        (Bound::AtMost(chosen), true) => largest.times(chosen),
        (open, true) => open,
        // Each mode at most once: the largest `chosen` of them, or all of
        // them when the number chosen is open. A budget only lowers this.
        (chosen, false) => {
            let take = match chosen {
                Bound::AtMost(chosen) => usize::try_from(chosen).unwrap_or(usize::MAX),
                _ => usize::MAX,
            };
            each.sort_by_key(|bound| std::cmp::Reverse(rank(*bound)));
            each.into_iter().take(take).fold(Bound::NONE, Bound::plus)
        }
    };
    own.plus(added)
}

/// An order with open bounds above every stated number.
fn rank(bound: Bound) -> (u8, u64) {
    match bound {
        Bound::AtMost(number) => (0, number),
        Bound::Varies { .. } => (1, 0),
        Bound::Unbounded => (2, 0),
    }
}

/// The most modes a selection lets its chooser pick. Without repetition that
/// is never more than the options it offers.
fn modes_chosen(modes: &ModeSelection) -> Bound {
    let stated = number(&modes.count.maximum);
    if modes.rules.repetition == ModeRepetition::MayRepeat {
        return stated;
    }
    let options = u64::from(count(modes.options.len()));
    match stated {
        Bound::AtMost(chosen) => Bound::AtMost(chosen.min(options)),
        _ => Bound::AtMost(options),
    }
}

/// The most objects or players a count allows.
fn most(count: &Count) -> Bound {
    match count {
        Count::Exactly(number_of) | Count::UpTo(number_of) | Count::AsManyAsCan(number_of) => {
            number(number_of)
        }
        Count::Between { maximum, .. } => number(maximum),
        Count::AnyNumber | Count::AtLeast(_) | Count::PerPlayer { .. } => Bound::Unbounded,
    }
}

fn number(expr: &Expr) -> Bound {
    match expr {
        Expr::Constant(stated) => Bound::AtMost(u64::try_from(*stated).unwrap_or(0)),
        computed => {
            let mut reads = ReadsX(false);
            computed.walk(&mut reads);
            Bound::Varies { on_x: reads.0 }
        }
    }
}

struct ReadsX(bool);

impl Visitor for ReadsX {
    fn expr(&mut self, expr: &Expr) -> bool {
        self.0 |= matches!(
            expr,
            Expr::AnnouncedX
                | Expr::EventActivationX
                | Expr::CastX(_)
                | Expr::ObjectProperty {
                    property: Property::SpellX,
                    ..
                }
        );
        !self.0
    }
}
