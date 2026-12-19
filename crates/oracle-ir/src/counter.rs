//! Counter names are inert game vocabulary, not executable legacy forms.
use crate::mtg_types::CounterType;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, bincode::Encode, bincode::Decode)]
pub enum CounterKind {
    PowerToughness(i32, i32),
    Named(CounterName),
}

#[derive(Clone, Debug, Serialize, Deserialize, bincode::Encode, bincode::Decode)]
pub enum CounterName {
    ExperienceCounter,
    PoisonCounter,
    RadCounter,
    ContractCounter,
    DefenseCounter,
    LoreCounter,
    LoyaltyCounter,
    DeathtouchCounter,
    DoubleStrikeCounter,
    ExaltedCounter,
    FirstStrikeCounter,
    FlyingCounter,
    HasteCounter,
    HexproofCounter,
    IndestructibleCounter,
    LifelinkCounter,
    MenaceCounter,
    ReachCounter,
    ShadowCounter,
    TrampleCounter,
    VigilanceCounter,
    DecayedCounter,
    PromotionCounter,
    AcornCounter,
    AegisCounter,
    AgeCounter,
    AimCounter,
    ArrowCounter,
    ArrowheadCounter,
    AwakeningCounter,
    BaitCounter,
    BlazeCounter,
    BlessingCounter,
    BlightCounter,
    BloodCounter,
    BloodlineCounter,
    BloodstainCounter,
    BookCounter,
    BoreCounter,
    BountyCounter,
    BrainCounter,
    BriberyCounter,
    BrickCounter,
    BurdenCounter,
    CageCounter,
    CarrionCounter,
    CellCounter,
    ChargeCounter,
    ChorusCounter,
    CoinCounter,
    CollectionCounter,
    ComponentCounter,
    ConquerorCounter,
    ContestedCounter,
    CorpseCounter,
    CorruptionCounter,
    CreditCounter,
    CroakCounter,
    CrystalCounter,
    CubeCounter,
    CurrencyCounter,
    DeathCounter,
    DelayCounter,
    DepletionCounter,
    DescentCounter,
    DespairCounter,
    DevotionCounter,
    DiscoveryCounter,
    DivinityCounter,
    DoomCounter,
    DreadCounter,
    DreamCounter,
    DutyCounter,
    EchoCounter,
    EggCounter,
    ElixirCounter,
    EmberCounter,
    EnlightenedCounter,
    EonCounter,
    EruptionCounter,
    EverythingCounter,
    ExposureCounter,
    EyeballCounter,
    FadeCounter,
    FateCounter,
    FeatherCounter,
    FeedingCounter,
    FellowshipCounter,
    FetchCounter,
    FilibusterCounter,
    FilmCounter,
    FinalityCounter,
    FireCounter,
    FlameCounter,
    FloodCounter,
    ForeshadowCounter,
    FungusCounter,
    FuryCounter,
    FuseCounter,
    GemCounter,
    GhostformCounter,
    GlyphCounter,
    GoldCounter,
    GrowthCounter,
    HarmonyCounter,
    HatchingCounter,
    HatchlingCounter,
    HealingCounter,
    HitCounter,
    HoneCounter,
    HoofprintCounter,
    HopeCounter,
    HourCounter,
    HourglassCounter,
    HungerCounter,
    IceCounter,
    ImpostorCounter,
    IncarnationCounter,
    IncubationCounter,
    InfectionCounter,
    InfluenceCounter,
    IngenuityCounter,
    IngredientCounter,
    IntelCounter,
    InterventionCounter,
    InvasionCounter,
    InvitationCounter,
    IsolationCounter,
    JavelinCounter,
    JudgmentCounter,
    KiCounter,
    KickCounter,
    KnowledgeCounter,
    LandmarkCounter,
    LevelCounter,
    LootCounter,
    LuckCounter,
    MagnetCounter,
    ManifestationCounter,
    MannequinCounter,
    MatrixCounter,
    MemoryCounter,
    MidwayCounter,
    MineCounter,
    MiningCounter,
    MireCounter,
    MusicCounter,
    MusterCounter,
    NecrodermisCounter,
    NestCounter,
    NetCounter,
    NightCounter,
    OdorCounter,
    OilCounter,
    OmenCounter,
    OreCounter,
    PageCounter,
    PainCounter,
    PalliationCounter,
    ParalyzationCounter,
    PetalCounter,
    PetrificationCounter,
    PhylacteryCounter,
    PhyresisCounter,
    PinCounter,
    PlagueCounter,
    PlanCounter,
    PlotCounter,
    PointCounter,
    PolypCounter,
    PossessionCounter,
    PressureCounter,
    PreyCounter,
    PupaCounter,
    QuestCounter,
    RallyCounter,
    RefineCounter,
    RejectionCounter,
    ReprieveCounter,
    RevCounter,
    RevivalCounter,
    RibbonCounter,
    RitualCounter,
    RopeCounter,
    RustCounter,
    SamuraiCounter,
    SaurianCounter,
    ScreamCounter,
    ScrollCounter,
    ShellCounter,
    ShredCounter,
    SilverCounter,
    SkewerCounter,
    SleepCounter,
    SleightCounter,
    SlimeCounter,
    SlumberCounter,
    SootCounter,
    SoulCounter,
    SpiteCounter,
    SporeCounter,
    StashCounter,
    StorageCounter,
    StoryCounter,
    StrifeCounter,
    StudyCounter,
    SupplyCounter,
    SuspectCounter,
    TakeoverCounter,
    TaskCounter,
    TheftCounter,
    TideCounter,
    TimeCounter,
    TowerCounter,
    TrapCounter,
    TreasureCounter,
    UnityCounter,
    UnlockCounter,
    ValorCounter,
    VelocityCounter,
    VerseCounter,
    VitalityCounter,
    VoidCounter,
    VortexCounter,
    VowCounter,
    VoyageCounter,
    WageCounter,
    WinchCounter,
    WindCounter,
    WishCounter,
    WreckCounter,
    ShieldCounter,
    StunCounter,
    PeaceCounter,
    DontCounter,
    StyleCounter,
    SinCounter,
    RecordingCounter,
    GravyCounter,
    DeceitCounter,
    TransformationCounter,
    /// A marker from before the Training keyword (Sensei Golden-Tail). Unlike a flying or
    /// trample counter, it grants no ability.
    TrainingCounter,
    Custom(String),
}

#[inline]
pub fn lower(value: &CounterType) -> CounterKind {
    match value {
        CounterType::PTCounter(_, _)
        | CounterType::ExperienceCounter
        | CounterType::PoisonCounter
        | CounterType::RadCounter
        | CounterType::ContractCounter
        | CounterType::DefenseCounter
        | CounterType::LoreCounter
        | CounterType::LoyaltyCounter
        | CounterType::DeathtouchCounter
        | CounterType::DoubleStrikeCounter
        | CounterType::ExaltedCounter
        | CounterType::FirstStrikeCounter
        | CounterType::FlyingCounter
        | CounterType::HasteCounter
        | CounterType::HexproofCounter
        | CounterType::IndestructibleCounter
        | CounterType::LifelinkCounter
        | CounterType::MenaceCounter
        | CounterType::ReachCounter
        | CounterType::ShadowCounter
        | CounterType::TrampleCounter
        | CounterType::VigilanceCounter
        | CounterType::DecayedCounter
        | CounterType::PromotionCounter
        | CounterType::AcornCounter
        | CounterType::AegisCounter
        | CounterType::AgeCounter
        | CounterType::AimCounter
        | CounterType::ArrowCounter
        | CounterType::ArrowheadCounter
        | CounterType::AwakeningCounter
        | CounterType::BaitCounter
        | CounterType::BlazeCounter
        | CounterType::BlessingCounter
        | CounterType::BlightCounter
        | CounterType::BloodCounter
        | CounterType::BloodlineCounter
        | CounterType::BloodstainCounter
        | CounterType::BookCounter
        | CounterType::BoreCounter
        | CounterType::BountyCounter
        | CounterType::BrainCounter
        | CounterType::BriberyCounter
        | CounterType::BrickCounter
        | CounterType::BurdenCounter
        | CounterType::CageCounter
        | CounterType::CarrionCounter
        | CounterType::CellCounter
        | CounterType::ChargeCounter
        | CounterType::ChorusCounter
        | CounterType::CoinCounter
        | CounterType::CollectionCounter
        | CounterType::ComponentCounter
        | CounterType::ConquerorCounter
        | CounterType::ContestedCounter
        | CounterType::CorpseCounter
        | CounterType::CorruptionCounter
        | CounterType::CreditCounter
        | CounterType::CroakCounter
        | CounterType::CrystalCounter
        | CounterType::CubeCounter
        | CounterType::CurrencyCounter
        | CounterType::DeathCounter
        | CounterType::DelayCounter
        | CounterType::DepletionCounter
        | CounterType::DescentCounter
        | CounterType::DespairCounter
        | CounterType::DevotionCounter
        | CounterType::DiscoveryCounter
        | CounterType::DivinityCounter
        | CounterType::DoomCounter
        | CounterType::DreadCounter
        | CounterType::DreamCounter
        | CounterType::DutyCounter
        | CounterType::EchoCounter
        | CounterType::EggCounter
        | CounterType::ElixirCounter
        | CounterType::EmberCounter
        | CounterType::EnlightenedCounter
        | CounterType::EonCounter
        | CounterType::EruptionCounter
        | CounterType::EverythingCounter
        | CounterType::ExposureCounter
        | CounterType::EyeballCounter
        | CounterType::FadeCounter
        | CounterType::FateCounter
        | CounterType::FeatherCounter
        | CounterType::FeedingCounter
        | CounterType::FellowshipCounter
        | CounterType::FetchCounter
        | CounterType::FilibusterCounter
        | CounterType::FilmCounter
        | CounterType::FinalityCounter
        | CounterType::FireCounter
        | CounterType::FlameCounter
        | CounterType::FloodCounter
        | CounterType::ForeshadowCounter
        | CounterType::FungusCounter
        | CounterType::FuryCounter
        | CounterType::FuseCounter
        | CounterType::GemCounter
        | CounterType::GhostformCounter
        | CounterType::GlyphCounter
        | CounterType::GoldCounter
        | CounterType::GrowthCounter
        | CounterType::HarmonyCounter
        | CounterType::HatchingCounter
        | CounterType::HatchlingCounter => lower_case_0(value),
        _ => lower_dispatch_1(value),
    }
}

#[inline]
fn lower_dispatch_1(value: &CounterType) -> CounterKind {
    match value {
        CounterType::HealingCounter
        | CounterType::HitCounter
        | CounterType::HoneCounter
        | CounterType::HoofprintCounter
        | CounterType::HopeCounter
        | CounterType::HourCounter
        | CounterType::HourglassCounter
        | CounterType::HungerCounter
        | CounterType::IceCounter
        | CounterType::ImpostorCounter
        | CounterType::IncarnationCounter
        | CounterType::IncubationCounter
        | CounterType::InfectionCounter
        | CounterType::InfluenceCounter
        | CounterType::IngenuityCounter
        | CounterType::IngredientCounter
        | CounterType::IntelCounter
        | CounterType::InterventionCounter
        | CounterType::InvasionCounter
        | CounterType::InvitationCounter
        | CounterType::IsolationCounter
        | CounterType::JavelinCounter
        | CounterType::JudgmentCounter
        | CounterType::KiCounter
        | CounterType::KickCounter
        | CounterType::KnowledgeCounter
        | CounterType::LandmarkCounter
        | CounterType::LevelCounter
        | CounterType::LootCounter
        | CounterType::LuckCounter
        | CounterType::MagnetCounter
        | CounterType::ManifestationCounter
        | CounterType::MannequinCounter
        | CounterType::MatrixCounter
        | CounterType::MemoryCounter
        | CounterType::MidwayCounter
        | CounterType::MineCounter
        | CounterType::MiningCounter
        | CounterType::MireCounter
        | CounterType::MusicCounter
        | CounterType::MusterCounter
        | CounterType::NecrodermisCounter
        | CounterType::NestCounter
        | CounterType::NetCounter
        | CounterType::NightCounter
        | CounterType::OdorCounter
        | CounterType::OilCounter
        | CounterType::OmenCounter
        | CounterType::OreCounter
        | CounterType::PageCounter
        | CounterType::PainCounter
        | CounterType::PalliationCounter
        | CounterType::ParalyzationCounter
        | CounterType::PetalCounter
        | CounterType::PetrificationCounter
        | CounterType::PhylacteryCounter
        | CounterType::PhyresisCounter
        | CounterType::PinCounter
        | CounterType::PlagueCounter
        | CounterType::PlanCounter
        | CounterType::PlotCounter
        | CounterType::PointCounter
        | CounterType::PolypCounter
        | CounterType::PossessionCounter
        | CounterType::PressureCounter
        | CounterType::PreyCounter
        | CounterType::PupaCounter
        | CounterType::PeaceCounter
        | CounterType::DontCounter
        | CounterType::StyleCounter
        | CounterType::QuestCounter
        | CounterType::RallyCounter
        | CounterType::RefineCounter
        | CounterType::RejectionCounter
        | CounterType::ReprieveCounter
        | CounterType::RevCounter
        | CounterType::RevivalCounter
        | CounterType::RibbonCounter
        | CounterType::RitualCounter
        | CounterType::RopeCounter
        | CounterType::RustCounter
        | CounterType::SamuraiCounter
        | CounterType::SaurianCounter
        | CounterType::ScreamCounter
        | CounterType::ScrollCounter
        | CounterType::ShellCounter
        | CounterType::ShredCounter
        | CounterType::SilverCounter
        | CounterType::SkewerCounter
        | CounterType::SleepCounter
        | CounterType::SleightCounter
        | CounterType::SlimeCounter
        | CounterType::SlumberCounter
        | CounterType::SootCounter
        | CounterType::SoulCounter
        | CounterType::SpiteCounter
        | CounterType::SporeCounter
        | CounterType::StashCounter
        | CounterType::StorageCounter
        | CounterType::StoryCounter
        | CounterType::StrifeCounter
        | CounterType::StudyCounter
        | CounterType::SupplyCounter
        | CounterType::SuspectCounter
        | CounterType::TakeoverCounter
        | CounterType::TaskCounter
        | CounterType::TheftCounter
        | CounterType::TideCounter
        | CounterType::TimeCounter
        | CounterType::TowerCounter
        | CounterType::TrapCounter
        | CounterType::TreasureCounter
        | CounterType::UnityCounter => lower_case_1(value),
        _ => lower_dispatch_2(value),
    }
}

#[inline]
fn lower_dispatch_2(value: &CounterType) -> CounterKind {
    match value {
        CounterType::UnlockCounter
        | CounterType::ValorCounter
        | CounterType::VelocityCounter
        | CounterType::VerseCounter
        | CounterType::VitalityCounter
        | CounterType::VoidCounter
        | CounterType::VortexCounter
        | CounterType::VowCounter
        | CounterType::VoyageCounter
        | CounterType::WageCounter
        | CounterType::WinchCounter
        | CounterType::WindCounter
        | CounterType::WishCounter
        | CounterType::WreckCounter
        | CounterType::ShieldCounter
        | CounterType::SinCounter
        | CounterType::RecordingCounter
        | CounterType::GravyCounter
        | CounterType::DeceitCounter
        | CounterType::TransformationCounter
        | CounterType::StunCounter => lower_case_2(value),
        _ => unreachable!("all current variants were dispatched"),
    }
}

fn lower_case_0(value: &CounterType) -> CounterKind {
    match value {
        CounterType::PTCounter(power, toughness) => CounterKind::PowerToughness(*power, *toughness),
        CounterType::ExperienceCounter => CounterKind::Named(CounterName::ExperienceCounter),
        CounterType::PoisonCounter => CounterKind::Named(CounterName::PoisonCounter),
        CounterType::RadCounter => CounterKind::Named(CounterName::RadCounter),
        CounterType::ContractCounter => CounterKind::Named(CounterName::ContractCounter),
        CounterType::DefenseCounter => CounterKind::Named(CounterName::DefenseCounter),
        CounterType::LoreCounter => CounterKind::Named(CounterName::LoreCounter),
        CounterType::LoyaltyCounter => CounterKind::Named(CounterName::LoyaltyCounter),
        CounterType::DeathtouchCounter => CounterKind::Named(CounterName::DeathtouchCounter),
        CounterType::DoubleStrikeCounter => CounterKind::Named(CounterName::DoubleStrikeCounter),
        CounterType::ExaltedCounter => CounterKind::Named(CounterName::ExaltedCounter),
        CounterType::FirstStrikeCounter => CounterKind::Named(CounterName::FirstStrikeCounter),
        CounterType::FlyingCounter => CounterKind::Named(CounterName::FlyingCounter),
        CounterType::HasteCounter => CounterKind::Named(CounterName::HasteCounter),
        CounterType::HexproofCounter => CounterKind::Named(CounterName::HexproofCounter),
        CounterType::IndestructibleCounter => {
            CounterKind::Named(CounterName::IndestructibleCounter)
        }
        CounterType::LifelinkCounter => CounterKind::Named(CounterName::LifelinkCounter),
        CounterType::MenaceCounter => CounterKind::Named(CounterName::MenaceCounter),
        CounterType::ReachCounter => CounterKind::Named(CounterName::ReachCounter),
        CounterType::ShadowCounter => CounterKind::Named(CounterName::ShadowCounter),
        CounterType::TrampleCounter => CounterKind::Named(CounterName::TrampleCounter),
        CounterType::VigilanceCounter => CounterKind::Named(CounterName::VigilanceCounter),
        CounterType::DecayedCounter => CounterKind::Named(CounterName::DecayedCounter),
        CounterType::PromotionCounter => CounterKind::Named(CounterName::PromotionCounter),
        CounterType::AcornCounter => CounterKind::Named(CounterName::AcornCounter),
        CounterType::AegisCounter => CounterKind::Named(CounterName::AegisCounter),
        CounterType::AgeCounter => CounterKind::Named(CounterName::AgeCounter),
        CounterType::AimCounter => CounterKind::Named(CounterName::AimCounter),
        CounterType::ArrowCounter => CounterKind::Named(CounterName::ArrowCounter),
        CounterType::ArrowheadCounter => CounterKind::Named(CounterName::ArrowheadCounter),
        CounterType::AwakeningCounter => CounterKind::Named(CounterName::AwakeningCounter),
        CounterType::BaitCounter => CounterKind::Named(CounterName::BaitCounter),
        CounterType::BlazeCounter => CounterKind::Named(CounterName::BlazeCounter),
        CounterType::BlessingCounter => CounterKind::Named(CounterName::BlessingCounter),
        CounterType::BlightCounter => CounterKind::Named(CounterName::BlightCounter),
        CounterType::BloodCounter => CounterKind::Named(CounterName::BloodCounter),
        CounterType::BloodlineCounter => CounterKind::Named(CounterName::BloodlineCounter),
        CounterType::BloodstainCounter => CounterKind::Named(CounterName::BloodstainCounter),
        CounterType::BookCounter => CounterKind::Named(CounterName::BookCounter),
        CounterType::BoreCounter => CounterKind::Named(CounterName::BoreCounter),
        CounterType::BountyCounter => CounterKind::Named(CounterName::BountyCounter),
        CounterType::BrainCounter => CounterKind::Named(CounterName::BrainCounter),
        CounterType::BriberyCounter => CounterKind::Named(CounterName::BriberyCounter),
        CounterType::BrickCounter => CounterKind::Named(CounterName::BrickCounter),
        CounterType::BurdenCounter => CounterKind::Named(CounterName::BurdenCounter),
        CounterType::CageCounter => CounterKind::Named(CounterName::CageCounter),
        CounterType::CarrionCounter => CounterKind::Named(CounterName::CarrionCounter),
        CounterType::CellCounter => CounterKind::Named(CounterName::CellCounter),
        CounterType::ChargeCounter => CounterKind::Named(CounterName::ChargeCounter),
        CounterType::ChorusCounter => CounterKind::Named(CounterName::ChorusCounter),
        CounterType::CoinCounter => CounterKind::Named(CounterName::CoinCounter),
        CounterType::CollectionCounter => CounterKind::Named(CounterName::CollectionCounter),
        CounterType::ComponentCounter => CounterKind::Named(CounterName::ComponentCounter),
        CounterType::ConquerorCounter => CounterKind::Named(CounterName::ConquerorCounter),
        CounterType::ContestedCounter => CounterKind::Named(CounterName::ContestedCounter),
        CounterType::CorpseCounter => CounterKind::Named(CounterName::CorpseCounter),
        CounterType::CorruptionCounter => CounterKind::Named(CounterName::CorruptionCounter),
        CounterType::CreditCounter => CounterKind::Named(CounterName::CreditCounter),
        CounterType::CroakCounter => CounterKind::Named(CounterName::CroakCounter),
        CounterType::CrystalCounter => CounterKind::Named(CounterName::CrystalCounter),
        CounterType::CubeCounter => CounterKind::Named(CounterName::CubeCounter),
        CounterType::CurrencyCounter => CounterKind::Named(CounterName::CurrencyCounter),
        CounterType::DeathCounter => CounterKind::Named(CounterName::DeathCounter),
        CounterType::DelayCounter => CounterKind::Named(CounterName::DelayCounter),
        CounterType::DepletionCounter => CounterKind::Named(CounterName::DepletionCounter),
        CounterType::DescentCounter => CounterKind::Named(CounterName::DescentCounter),
        CounterType::DespairCounter => CounterKind::Named(CounterName::DespairCounter),
        CounterType::DevotionCounter => CounterKind::Named(CounterName::DevotionCounter),
        CounterType::DiscoveryCounter => CounterKind::Named(CounterName::DiscoveryCounter),
        CounterType::DivinityCounter => CounterKind::Named(CounterName::DivinityCounter),
        CounterType::DoomCounter => CounterKind::Named(CounterName::DoomCounter),
        CounterType::DreadCounter => CounterKind::Named(CounterName::DreadCounter),
        CounterType::DreamCounter => CounterKind::Named(CounterName::DreamCounter),
        CounterType::DutyCounter => CounterKind::Named(CounterName::DutyCounter),
        CounterType::EchoCounter => CounterKind::Named(CounterName::EchoCounter),
        CounterType::EggCounter => CounterKind::Named(CounterName::EggCounter),
        CounterType::ElixirCounter => CounterKind::Named(CounterName::ElixirCounter),
        CounterType::EmberCounter => CounterKind::Named(CounterName::EmberCounter),
        CounterType::EnlightenedCounter => CounterKind::Named(CounterName::EnlightenedCounter),
        CounterType::EonCounter => CounterKind::Named(CounterName::EonCounter),
        CounterType::EruptionCounter => CounterKind::Named(CounterName::EruptionCounter),
        CounterType::EverythingCounter => CounterKind::Named(CounterName::EverythingCounter),
        CounterType::ExposureCounter => CounterKind::Named(CounterName::ExposureCounter),
        CounterType::EyeballCounter => CounterKind::Named(CounterName::EyeballCounter),
        CounterType::FadeCounter => CounterKind::Named(CounterName::FadeCounter),
        CounterType::FateCounter => CounterKind::Named(CounterName::FateCounter),
        CounterType::FeatherCounter => CounterKind::Named(CounterName::FeatherCounter),
        CounterType::FeedingCounter => CounterKind::Named(CounterName::FeedingCounter),
        CounterType::FellowshipCounter => CounterKind::Named(CounterName::FellowshipCounter),
        CounterType::FetchCounter => CounterKind::Named(CounterName::FetchCounter),
        CounterType::FilibusterCounter => CounterKind::Named(CounterName::FilibusterCounter),
        CounterType::FilmCounter => CounterKind::Named(CounterName::FilmCounter),
        CounterType::FinalityCounter => CounterKind::Named(CounterName::FinalityCounter),
        CounterType::FireCounter => CounterKind::Named(CounterName::FireCounter),
        CounterType::FlameCounter => CounterKind::Named(CounterName::FlameCounter),
        CounterType::FloodCounter => CounterKind::Named(CounterName::FloodCounter),
        CounterType::ForeshadowCounter => CounterKind::Named(CounterName::ForeshadowCounter),
        CounterType::FungusCounter => CounterKind::Named(CounterName::FungusCounter),
        CounterType::FuryCounter => CounterKind::Named(CounterName::FuryCounter),
        CounterType::FuseCounter => CounterKind::Named(CounterName::FuseCounter),
        CounterType::GemCounter => CounterKind::Named(CounterName::GemCounter),
        CounterType::GhostformCounter => CounterKind::Named(CounterName::GhostformCounter),
        CounterType::GlyphCounter => CounterKind::Named(CounterName::GlyphCounter),
        CounterType::GoldCounter => CounterKind::Named(CounterName::GoldCounter),
        CounterType::GrowthCounter => CounterKind::Named(CounterName::GrowthCounter),
        CounterType::HarmonyCounter => CounterKind::Named(CounterName::HarmonyCounter),
        CounterType::HatchingCounter => CounterKind::Named(CounterName::HatchingCounter),
        CounterType::HatchlingCounter => CounterKind::Named(CounterName::HatchlingCounter),
        _ => unreachable!("validated dispatch"),
    }
}

fn lower_case_1(value: &CounterType) -> CounterKind {
    match value {
        CounterType::HealingCounter => CounterKind::Named(CounterName::HealingCounter),
        CounterType::HitCounter => CounterKind::Named(CounterName::HitCounter),
        CounterType::HoneCounter => CounterKind::Named(CounterName::HoneCounter),
        CounterType::HoofprintCounter => CounterKind::Named(CounterName::HoofprintCounter),
        CounterType::HopeCounter => CounterKind::Named(CounterName::HopeCounter),
        CounterType::HourCounter => CounterKind::Named(CounterName::HourCounter),
        CounterType::HourglassCounter => CounterKind::Named(CounterName::HourglassCounter),
        CounterType::HungerCounter => CounterKind::Named(CounterName::HungerCounter),
        CounterType::IceCounter => CounterKind::Named(CounterName::IceCounter),
        CounterType::ImpostorCounter => CounterKind::Named(CounterName::ImpostorCounter),
        CounterType::IncarnationCounter => CounterKind::Named(CounterName::IncarnationCounter),
        CounterType::IncubationCounter => CounterKind::Named(CounterName::IncubationCounter),
        CounterType::InfectionCounter => CounterKind::Named(CounterName::InfectionCounter),
        CounterType::InfluenceCounter => CounterKind::Named(CounterName::InfluenceCounter),
        CounterType::IngenuityCounter => CounterKind::Named(CounterName::IngenuityCounter),
        CounterType::IngredientCounter => CounterKind::Named(CounterName::IngredientCounter),
        CounterType::IntelCounter => CounterKind::Named(CounterName::IntelCounter),
        CounterType::InterventionCounter => CounterKind::Named(CounterName::InterventionCounter),
        CounterType::InvasionCounter => CounterKind::Named(CounterName::InvasionCounter),
        CounterType::InvitationCounter => CounterKind::Named(CounterName::InvitationCounter),
        CounterType::IsolationCounter => CounterKind::Named(CounterName::IsolationCounter),
        CounterType::JavelinCounter => CounterKind::Named(CounterName::JavelinCounter),
        CounterType::JudgmentCounter => CounterKind::Named(CounterName::JudgmentCounter),
        CounterType::KiCounter => CounterKind::Named(CounterName::KiCounter),
        CounterType::KickCounter => CounterKind::Named(CounterName::KickCounter),
        CounterType::KnowledgeCounter => CounterKind::Named(CounterName::KnowledgeCounter),
        CounterType::LandmarkCounter => CounterKind::Named(CounterName::LandmarkCounter),
        CounterType::LevelCounter => CounterKind::Named(CounterName::LevelCounter),
        CounterType::LootCounter => CounterKind::Named(CounterName::LootCounter),
        CounterType::LuckCounter => CounterKind::Named(CounterName::LuckCounter),
        CounterType::MagnetCounter => CounterKind::Named(CounterName::MagnetCounter),
        CounterType::ManifestationCounter => CounterKind::Named(CounterName::ManifestationCounter),
        CounterType::MannequinCounter => CounterKind::Named(CounterName::MannequinCounter),
        CounterType::MatrixCounter => CounterKind::Named(CounterName::MatrixCounter),
        CounterType::MemoryCounter => CounterKind::Named(CounterName::MemoryCounter),
        CounterType::MidwayCounter => CounterKind::Named(CounterName::MidwayCounter),
        CounterType::MineCounter => CounterKind::Named(CounterName::MineCounter),
        CounterType::MiningCounter => CounterKind::Named(CounterName::MiningCounter),
        CounterType::MireCounter => CounterKind::Named(CounterName::MireCounter),
        CounterType::MusicCounter => CounterKind::Named(CounterName::MusicCounter),
        CounterType::MusterCounter => CounterKind::Named(CounterName::MusterCounter),
        CounterType::NecrodermisCounter => CounterKind::Named(CounterName::NecrodermisCounter),
        CounterType::NestCounter => CounterKind::Named(CounterName::NestCounter),
        CounterType::NetCounter => CounterKind::Named(CounterName::NetCounter),
        CounterType::NightCounter => CounterKind::Named(CounterName::NightCounter),
        CounterType::OdorCounter => CounterKind::Named(CounterName::OdorCounter),
        CounterType::OilCounter => CounterKind::Named(CounterName::OilCounter),
        CounterType::OmenCounter => CounterKind::Named(CounterName::OmenCounter),
        CounterType::OreCounter => CounterKind::Named(CounterName::OreCounter),
        CounterType::PageCounter => CounterKind::Named(CounterName::PageCounter),
        CounterType::PainCounter => CounterKind::Named(CounterName::PainCounter),
        CounterType::PalliationCounter => CounterKind::Named(CounterName::PalliationCounter),
        CounterType::ParalyzationCounter => CounterKind::Named(CounterName::ParalyzationCounter),
        CounterType::PetalCounter => CounterKind::Named(CounterName::PetalCounter),
        CounterType::PetrificationCounter => CounterKind::Named(CounterName::PetrificationCounter),
        CounterType::PhylacteryCounter => CounterKind::Named(CounterName::PhylacteryCounter),
        CounterType::PhyresisCounter => CounterKind::Named(CounterName::PhyresisCounter),
        CounterType::PinCounter => CounterKind::Named(CounterName::PinCounter),
        CounterType::PlagueCounter => CounterKind::Named(CounterName::PlagueCounter),
        CounterType::PlanCounter => CounterKind::Named(CounterName::PlanCounter),
        CounterType::PlotCounter => CounterKind::Named(CounterName::PlotCounter),
        CounterType::PointCounter => CounterKind::Named(CounterName::PointCounter),
        CounterType::PolypCounter => CounterKind::Named(CounterName::PolypCounter),
        CounterType::PossessionCounter => CounterKind::Named(CounterName::PossessionCounter),
        CounterType::PressureCounter => CounterKind::Named(CounterName::PressureCounter),
        CounterType::PreyCounter => CounterKind::Named(CounterName::PreyCounter),
        CounterType::PupaCounter => CounterKind::Named(CounterName::PupaCounter),
        CounterType::PeaceCounter => CounterKind::Named(CounterName::PeaceCounter),
        CounterType::DontCounter => CounterKind::Named(CounterName::DontCounter),
        CounterType::StyleCounter => CounterKind::Named(CounterName::StyleCounter),
        CounterType::QuestCounter => CounterKind::Named(CounterName::QuestCounter),
        CounterType::RallyCounter => CounterKind::Named(CounterName::RallyCounter),
        CounterType::RefineCounter => CounterKind::Named(CounterName::RefineCounter),
        CounterType::RejectionCounter => CounterKind::Named(CounterName::RejectionCounter),
        CounterType::ReprieveCounter => CounterKind::Named(CounterName::ReprieveCounter),
        CounterType::RevCounter => CounterKind::Named(CounterName::RevCounter),
        CounterType::RevivalCounter => CounterKind::Named(CounterName::RevivalCounter),
        CounterType::RibbonCounter => CounterKind::Named(CounterName::RibbonCounter),
        CounterType::RitualCounter => CounterKind::Named(CounterName::RitualCounter),
        CounterType::RopeCounter => CounterKind::Named(CounterName::RopeCounter),
        CounterType::RustCounter => CounterKind::Named(CounterName::RustCounter),
        CounterType::SamuraiCounter => CounterKind::Named(CounterName::SamuraiCounter),
        CounterType::SaurianCounter => CounterKind::Named(CounterName::SaurianCounter),
        CounterType::ScreamCounter => CounterKind::Named(CounterName::ScreamCounter),
        CounterType::ScrollCounter => CounterKind::Named(CounterName::ScrollCounter),
        CounterType::ShellCounter => CounterKind::Named(CounterName::ShellCounter),
        CounterType::ShredCounter => CounterKind::Named(CounterName::ShredCounter),
        CounterType::SilverCounter => CounterKind::Named(CounterName::SilverCounter),
        CounterType::SkewerCounter => CounterKind::Named(CounterName::SkewerCounter),
        CounterType::SleepCounter => CounterKind::Named(CounterName::SleepCounter),
        CounterType::SleightCounter => CounterKind::Named(CounterName::SleightCounter),
        CounterType::SlimeCounter => CounterKind::Named(CounterName::SlimeCounter),
        CounterType::SlumberCounter => CounterKind::Named(CounterName::SlumberCounter),
        CounterType::SootCounter => CounterKind::Named(CounterName::SootCounter),
        CounterType::SoulCounter => CounterKind::Named(CounterName::SoulCounter),
        CounterType::SpiteCounter => CounterKind::Named(CounterName::SpiteCounter),
        CounterType::SporeCounter => CounterKind::Named(CounterName::SporeCounter),
        CounterType::StashCounter => CounterKind::Named(CounterName::StashCounter),
        CounterType::StorageCounter => CounterKind::Named(CounterName::StorageCounter),
        CounterType::StoryCounter => CounterKind::Named(CounterName::StoryCounter),
        CounterType::StrifeCounter => CounterKind::Named(CounterName::StrifeCounter),
        CounterType::StudyCounter => CounterKind::Named(CounterName::StudyCounter),
        CounterType::SupplyCounter => CounterKind::Named(CounterName::SupplyCounter),
        CounterType::SuspectCounter => CounterKind::Named(CounterName::SuspectCounter),
        CounterType::TakeoverCounter => CounterKind::Named(CounterName::TakeoverCounter),
        CounterType::TaskCounter => CounterKind::Named(CounterName::TaskCounter),
        CounterType::TheftCounter => CounterKind::Named(CounterName::TheftCounter),
        CounterType::TideCounter => CounterKind::Named(CounterName::TideCounter),
        CounterType::TimeCounter => CounterKind::Named(CounterName::TimeCounter),
        CounterType::TowerCounter => CounterKind::Named(CounterName::TowerCounter),
        CounterType::TrapCounter => CounterKind::Named(CounterName::TrapCounter),
        CounterType::TreasureCounter => CounterKind::Named(CounterName::TreasureCounter),
        CounterType::UnityCounter => CounterKind::Named(CounterName::UnityCounter),
        _ => unreachable!("validated dispatch"),
    }
}

fn lower_case_2(value: &CounterType) -> CounterKind {
    match value {
        CounterType::UnlockCounter => CounterKind::Named(CounterName::UnlockCounter),
        CounterType::ValorCounter => CounterKind::Named(CounterName::ValorCounter),
        CounterType::VelocityCounter => CounterKind::Named(CounterName::VelocityCounter),
        CounterType::VerseCounter => CounterKind::Named(CounterName::VerseCounter),
        CounterType::VitalityCounter => CounterKind::Named(CounterName::VitalityCounter),
        CounterType::VoidCounter => CounterKind::Named(CounterName::VoidCounter),
        CounterType::VortexCounter => CounterKind::Named(CounterName::VortexCounter),
        CounterType::VowCounter => CounterKind::Named(CounterName::VowCounter),
        CounterType::VoyageCounter => CounterKind::Named(CounterName::VoyageCounter),
        CounterType::WageCounter => CounterKind::Named(CounterName::WageCounter),
        CounterType::WinchCounter => CounterKind::Named(CounterName::WinchCounter),
        CounterType::WindCounter => CounterKind::Named(CounterName::WindCounter),
        CounterType::WishCounter => CounterKind::Named(CounterName::WishCounter),
        CounterType::WreckCounter => CounterKind::Named(CounterName::WreckCounter),
        CounterType::ShieldCounter => CounterKind::Named(CounterName::ShieldCounter),
        CounterType::StunCounter => CounterKind::Named(CounterName::StunCounter),
        CounterType::SinCounter => CounterKind::Named(CounterName::SinCounter),
        CounterType::RecordingCounter => CounterKind::Named(CounterName::RecordingCounter),
        CounterType::GravyCounter => CounterKind::Named(CounterName::GravyCounter),
        CounterType::DeceitCounter => CounterKind::Named(CounterName::DeceitCounter),
        CounterType::TransformationCounter => {
            CounterKind::Named(CounterName::TransformationCounter)
        }
        _ => unreachable!("validated dispatch"),
    }
}
