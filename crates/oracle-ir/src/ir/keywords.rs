//! Keywords in the normalized semantic model.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize, bincode::Encode, bincode::Decode)]
pub enum EnchantHosts {
    Permanents(ObjectFilter),
    Players(PlayerSet),
    /// Reanimating Auras: a card in one of these players' graveyards.
    GraveyardCards {
        filter: ObjectFilter,
        owners: PlayerSet,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, bincode::Encode, bincode::Decode)]
#[serde(tag = "kind", content = "args")]
pub enum Keyword {
    Devoid,
    Changeling,
    Protection(Box<Protection>),
    HexproofFrom(Box<Protection>),
    /// Unblockable if a defending player controls a land matching this
    /// predicate. Does not grant a land type or inspect the attacker's lands.
    Landwalk(Box<ObjectFilter>),
    /// Native triggered keyword (702.21), not an additional targeting cost.
    /// Each instance triggers independently. The opponent controlling the
    /// targeting spell/ability may pay when the ward trigger resolves; an
    /// uncounterable spell/ability may be left unpaid. Source-relative values
    /// still refer to the permanent with ward, with current/LKI information.
    /// Its cost is a fresh ability definition, evaluated at ward resolution,
    /// not an expression to snapshot when a continuous effect grants ward.
    Ward(Box<Cost>),
    Flying,
    Trample,
    Lifelink,
    Deathtouch,
    Vigilance,
    Haste,
    Reach,
    FirstStrike,
    DoubleStrike,
    Indestructible,
    Hexproof,
    Shroud,
    Menace,
    Defender,
    Flash,
    Fear,
    Intimidate,
    Infect,
    Wither,
    Prowess,
    Flanking,
    Horsemanship,
    Shadow,
    Skulk,
    /// Whether this keyword instance prints its reminder template. This also
    /// works inside grants; unrelated instances keep their own flag.
    WithReminder {
        keyword: Box<Keyword>,
        reminder: bool,
    },
}

/// Protection/qualified hexproof quality, rather than a permanent-only filter.
/// Protection applies the targeting, attachment, damage-prevention and blocking
/// rules of 702.16; hexproof uses only its opponent targeting restriction.
#[derive(Clone, Debug, Serialize, Deserialize, bincode::Encode, bincode::Decode)]
pub enum Protection {
    Objects {
        kind: ObjectKind,
        filter: ObjectFilter,
    },
    /// One instance per selected player (702.16i), including owned sources
    /// not controlled by another player (702.16k).
    Players(PlayerSet),
    /// Behaves as separate keyword instances (702.16g-i / 702.11f-g), not
    /// one ability with a merged quality. Duplicate instances remain present.
    Each(Vec<Protection>),
    /// A separate protection quality for each distinct creature type recorded
    /// by the linked entry note for this source incarnation.
    EachNotedCreatureType,
    /// One quality per color tied at the highest positive total in the
    /// producing instruction's completed color ballot.
    EachWinningColor,
}

/// Defines the keyword abilities with one table, so the enum and the rows that
/// lower to it cannot disagree.
macro_rules! mechanics {
    ($($name:ident),* $(,)?) => {
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, bincode::Encode, bincode::Decode,
        )]
        pub enum Mechanic {
            $($name),*
        }
        pub const MECHANICS: &[(&str, Mechanic)] =
            &[$((concat!("Rule::", stringify!($name)), Mechanic::$name)),*];

        impl $crate::tree::ToTree for Mechanic {
            fn to_tree<T: $crate::tree::Tree>(&self) -> T {
                T::string(match self { $(Self::$name => stringify!($name)),* })
            }
        }

        impl $crate::tree::FromTree for Mechanic {
            fn from_tree<T: $crate::tree::Tree>(
                tree: &T,
            ) -> Result<Self, $crate::tree::TreeError> {
                match $crate::tree::unit_variant(tree, "Mechanic")? {
                    $(stringify!($name) => Ok(Self::$name),)*
                    _ => Err($crate::tree::TreeError::new("Mechanic", "unknown variant")),
                }
            }
        }
    };
}

mechanics!(
    Convoke,
    StartYourEngines,
    Cascade,
    Exalted,
    Banding,
    Storm,
    Rebound,
    Daybound,
    Nightbound,
    Station,
    Myriad,
    Persist,
    Delve,
    Aftermath,
    Improvise,
    Undying,
    SplitSecond,
    Soulbond,
    Evolve,
    Exploit,
    DoubleTeam,
    Ascend,
    Bargain,
    LivingWeapon,
    Retrace,
    Mentor,
    JobSelect,
    Decayed,
    Extort,
    UmbraArmor,
    Fuse,
    BattleCry,
    Assist,
    BasicSuspend,
    ForMirrodin,
    Sunburst,
    Phasing,
    HiddenAgenda,
    Melee,
    Enlist,
    Riot,
    JumpStart,
    Unleash,
    Conspire,
    Training,
    Ravenous,
    LivingMetal,
    Haunt,
    Increment,
    Provoke,
    Dethrone,
    Storied,
    ReadAhead,
    Ingest,
    Demonstrate,
    Compleated,
    Undaunted,
    Gravestorm,
    Vanishing,
    BloodthirstX,
    CasualtyX,
    BasicMayhem,
    TrampleOverPlaneswalkers,
    Morph,
    Kicker,
    CumulativeUpkeep,
    Unearth,
    Madness,
    Foretell,
    Echo,
    Disguise,
    Bestow,
    Buyback,
    Warp,
    Evoke,
    Escape,
    Ninjutsu,
    Mutate,
    Plot,
    Megamorph,
    Encore,
    Sneak,
    Disturb,
    Offspring,
    Dash,
    Reconfigure,
    Replicate,
    Multikicker,
    Blitz,
    Miracle,
    Embalm,
    Scavenge,
    Mayhem,
    Specialize,
    Squad,
    Emerge,
    Transmute,
    MoreThanMeetsTheEye,
    Outlast,
    Eternalize,
    Freerunning,
    WebSlinging,
    Spectacle,
    Harmonize,
    Recover,
    Fortify,
    WarpX,
    EmergeFromArtifact,
    Transfigure,
    SpecializeFromGraveyard,
    FreerunningX,
    BestowX,
    ForetellX,
    CommanderNinjutsu,
    Bushido,
    Firebending,
    Saddle,
    Soulshift,
    Modular,
    Bloodthirst,
    Casualty,
    Mobilize,
    Dredge,
    Ripple,
    AnnihilatorX,
    Toxic,
    Renown,
    VanishingEnters,
    Annihilator,
    Fading,
    Fabricate,
    Hideaway,
    Rampage,
    Afflict,
    Graft,
    Afterlife,
    Tribute,
    Amplify,
    Poisonous,
    Frenzy,
    Absorb,
    Affinity,
    Champion,
    BandsWithOthers,
    Suspend,
    Reinforce,
    Impending,
    SpliceOnto,
    Devour,
    Prowl,
    Surge,
    SurgeX,
    StartingIntensity,
    Flashback,
    Equip,
    AuraSwamp,
    BeamMeUp,
    SpaceSculptor,
    DoubleAgenda,
    StickerKicker,
);

/// A rules-defined action and only the parameters meaningful to that action.
/// The acting players belong to `Operation::Keyword`; implicit source actions
/// retain their rules-defined subject. Optional counts distinguish the ordinary
/// action from an explicitly counted form, preserving its receipt contract.
#[derive(Clone, Debug, Serialize, Deserialize, bincode::Encode, bincode::Decode)]
pub enum KeywordAction {
    Transform {
        object: ObjectRef,
    },
    Fight {
        first: ObjectRef,
        second: ObjectRef,
    },
    Investigate {
        times: Option<Expr>,
    },
    Proliferate {
        times: Option<Expr>,
    },
    Amass {
        amount: Expr,
        creature_type: CreatureType,
    },
    Explore {
        object: ObjectRef,
        times: Option<Expr>,
    },
    RingTempts,
    Connive {
        object: ObjectRef,
        amount: Option<Expr>,
    },
    Goad {
        object: ObjectRef,
    },
    Earthbend {
        object: ObjectRef,
        amount: Expr,
    },
    Venture,
    ManifestDread {
        times: Option<Expr>,
    },
    Monstrosity {
        subject: Option<ObjectRef>,
        amount: Expr,
    },
    Discover {
        amount: Expr,
    },
    GainEnergy {
        amount: Expr,
    },
    BecomeMonarch,
    LoseGame,
    WinGame,
    TakeExtraTurn {
        times: Option<Expr>,
    },
    PhaseOut {
        object: ObjectRef,
    },
    Prepare {
        object: ObjectRef,
    },
    TapOrUntap {
        object: ObjectRef,
    },
    ExchangeControl {
        first: ObjectRef,
        second: ObjectRef,
    },
    RollDie {
        sides: u32,
        times: Option<Expr>,
    },
    EmpowerJace {
        amount: Expr,
    },
    Incubate {
        amount: Expr,
    },
    Adapt {
        subject: Option<ObjectRef>,
        amount: Expr,
    },
    Populate {
        times: Option<Expr>,
    },
    Bolster {
        amount: Expr,
    },
    Learn,
    TakeInitiative,
    OpenAttraction {
        times: Option<Expr>,
    },
    GetTickets {
        amount: Expr,
    },
    RemoveFromCombat {
        object: ObjectRef,
    },
    Flip {
        object: ObjectRef,
    },
    Awaken {
        object: ObjectRef,
        amount: Expr,
    },
    Planeswalk,
    Convert {
        object: ObjectRef,
    },
    Suspect {
        object: ObjectRef,
    },
    Endure {
        object: ObjectRef,
        amount: Expr,
    },
    Blight {
        amount: Expr,
    },
    TurnFaceUp {
        object: ObjectRef,
    },
    TurnFaceDown {
        object: ObjectRef,
    },
    Detain {
        object: ObjectRef,
    },
    EndTheTurn,
    TimeTravel {
        times: Option<Expr>,
    },
    Intensify {
        object: ObjectRef,
        times: Option<Expr>,
    },
    Forage,
    Ascend,
    BecomeDay,
    BecomeNight,
    ChaosEnsues,
    Airbend {
        object: ObjectRef,
    },
    Saddle {
        object: ObjectRef,
    },
    Harness {
        object: ObjectRef,
    },
    Unattach {
        object: ObjectRef,
    },
    Fateseal {
        amount: Expr,
    },
    Skip {
        part: SkippedPart,
        times: Option<Expr>,
    },
    AdditionalPhase {
        phases: AddedPhases,
    },
    Cipher {
        object: ObjectRef,
    },
    Recruit,
    Unsuspect {
        object: ObjectRef,
    },
    Unprepare {
        object: ObjectRef,
    },
    Epic,
    Paradigm {
        object: ObjectRef,
    },
    CollectEvidence {
        amount: Expr,
    },
    PhaseIn {
        object: ObjectRef,
    },
    Ungoad {
        object: ObjectRef,
    },
    UnlockDoor {
        object: ObjectRef,
    },
    LockOrUnlockDoor {
        object: ObjectRef,
    },
    BecomeBlocked {
        object: ObjectRef,
    },
    Assimilate {
        object: ObjectRef,
    },
    RemoveFromCombatUnblocking {
        object: ObjectRef,
    },
    ReverseTurnOrder,
    LoseUnspentMana,
    DoubleUnspentMana,
    DrawGame,
    ShuffleGraveyard,
    RollPlanarDie,
    VisitAttractions,
    EndCombat,
    RollKeepHighest {
        sides: u32,
        amount: Expr,
    },
    RollTwoInOrder {
        sides: u32,
    },
    TakeExtraTurnAfterNext,
    TakeExtraTurnSkippingUntap,
    PlaySubgame,
    ChooseDamageNumber,
    ChooseSector,
    ClaimPrize,
    ChooseProtection,
    SetStake {
        amount: Expr,
    },
    DoubleStake,
    ChooseCopy,
    TopOfPlanarDeckToBottom,
    RevealTopOfPlanarDeck,
    PlanarDeckChaos,
    PlanarDeckPlaneswalkWithoutLeaving,
    PlanarDeckPickPlane {
        amount: Expr,
    },
    PlanarDeckPlaneswalkToEach {
        amount: Expr,
    },
    PlanarDeckChaosEach {
        amount: Expr,
    },
    ShuffleIfSearched,
    RerollStoredDice,
    RollAndStoreD6 {
        amount: Expr,
    },
    SetRepeatablePlayers,
    SetSchemeInMotion {
        object: ObjectRef,
    },
    ReorderGraveyard,
    DiscardAnyNumberAtRandom,
    RemainingToBottomAtRandom,
    ActivateManaAbility {
        object: ObjectRef,
    },
    TurnPileFaceUp,
    RemoveAllDamage {
        object: ObjectRef,
    },
}

/// An action on each object in a set, under one operation/result boundary.
/// Only goad and phasing can carry the existing explicit duration policy.
#[derive(Clone, Debug, Serialize, Deserialize, bincode::Encode, bincode::Decode)]
pub enum ObjectKeywordAction {
    Transform,
    Explore,
    Connive,
    Goad { until: Option<Duration> },
    PhaseOut { until: Option<Duration> },
    Prepare,
    TapOrUntap,
    RemoveFromCombat,
    Flip,
    Convert,
    Suspect,
    TurnFaceUp,
    TurnFaceDown,
    Detain,
    Intensify,
    Airbend,
    Saddle,
    Harness,
    Unattach,
    Cipher,
    Unsuspect,
    Unprepare,
    Paradigm,
    PhaseIn,
    Ungoad,
    UnlockDoor,
    LockOrUnlockDoor,
    BecomeBlocked,
    Assimilate,
    RemoveFromCombatUnblocking,
    SetSchemeInMotion,
    ActivateManaAbility,
    RemoveAllDamage,
}

#[derive(Clone, Debug, Serialize, Deserialize, bincode::Encode, bincode::Decode)]
pub enum PlayerKeyword {
    Protection(Box<Protection>),
    HexproofFrom(Box<Protection>),
    Hexproof,
    Shroud,
}

#[derive(Clone, Debug, Serialize, Deserialize, bincode::Encode, bincode::Decode)]
pub enum KeywordFamily {
    Ward,
    Protection,
    Landwalk,
    Hexproof,
    Toxic,
    Flashback,
    Suspend,
    Morph,
    Foretell,
    Convoke,
    Mutate,
    Disturb,
    Cascade,
    Freerunning,
    Kicker,
    Unearth,
    Decayed,
    Modular,
    CumulativeUpkeep,
    Warp,
    Soulbond,
    Awaken,
    Fading,
    Rampage,
    Blitz,
    LevelUp,
    Madness,
    Disguise,
    DoctorsCompanion,
    Phasing,
    Exhaust,
    StartYourEngines,
    Embalm,
    Eternalize,
    Partner,
    BandsWithOthers,
    Cycling,
    Vanishing,
}
