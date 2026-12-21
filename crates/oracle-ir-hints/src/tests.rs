//! Synthetic abilities only: no fixture here is a card.
use crate::{Bound, Extents, ability_class, face_classes, face_extents};
use oracle_ir::ir::*;
use oracle_ir::ir_schema::{Fields, Schema, Ty, TypeDef};
use oracle_ir::mtg_types::CardType;
use oracle_ir::targets::TargetSelector;

const UNREAD: ResultId = ResultId(u32::MAX);

fn you() -> PlayerSet {
    PlayerSet::One(PlayerRef::AbilityController)
}

fn effect(operation: Operation) -> Instruction {
    Instruction::Effect {
        result: UNREAD,
        operation,
    }
}

fn draw(amount: i64) -> Instruction {
    effect(Operation::Draw {
        players: you(),
        amount: Expr::Constant(amount),
    })
}

fn discard(amount: i64) -> Instruction {
    effect(Operation::Discard {
        players: you(),
        amount: Expr::Constant(amount),
        random: false,
    })
}

fn spell(targets: Vec<TargetSpec>, instructions: Vec<Instruction>) -> Ability {
    Ability::Spell {
        announcement: Announcement {
            targets,
            modes: None,
        },
        body: Program { instructions },
    }
}

fn tap_for(color: ManaColor, amount: i64) -> Ability {
    Ability::Activated {
        origin: ActivationOrigin::Ordinary,
        cost: Cost {
            parts: vec![CostPart::TapSymbol],
        },
        limits: ActivationLimits::unrestricted(),
        announcement: Announcement::empty(),
        body: Program {
            instructions: vec![effect(Operation::AddMana {
                players: you(),
                mana: ManaProduction::Amount {
                    color,
                    amount: Expr::Constant(amount),
                },
                restriction: None,
            })],
        },
    }
}

fn mechanic(mechanic: Mechanic, generic: u32) -> Ability {
    Ability::Mechanic {
        mechanic,
        cost: Some(Cost {
            parts: vec![CostPart::Mana(vec![ManaSymbol::Generic(generic)])],
        }),
        amount: None,
        filter: None,
    }
}

fn slot(index: u16, count: Count) -> TargetSpec {
    let mut spec = TargetSelector::creature().into_spec(TargetSlot(index));
    spec.count = count;
    spec
}

fn mode(targets: Vec<TargetSpec>) -> Mode {
    Mode {
        announcement: Announcement {
            targets,
            modes: None,
        },
        body: Program {
            instructions: vec![draw(1)],
        },
        weight: 1,
        requires: None,
    }
}

fn modal(maximum: Expr, repetition: ModeRepetition, options: Vec<Mode>) -> Ability {
    Ability::Spell {
        announcement: Announcement {
            targets: vec![slot(0, Count::Exactly(Expr::Constant(1)))],
            modes: Some(Box::new(ModeSelection {
                count: ModeCount {
                    minimum: Expr::Constant(1),
                    maximum,
                },
                options,
                rules: ModeRules {
                    repetition,
                    availability: ModeAvailability::Any,
                    surcharge: None,
                    targets: ModeTargetPolicy::MayShare,
                    acceptance: ModeAcceptance::Required,
                },
                mechanism: ModeMechanism::Announced {
                    chooser: ModeChooser::Controller,
                    method: ModePicking::PlayerChoice,
                },
                budget: None,
            })),
        },
        body: Program {
            instructions: vec![],
        },
    }
}

fn face(abilities: Vec<Ability>) -> Card {
    Card {
        schema_version: SCHEMA_VERSION,
        name: String::new(),
        characteristics: Characteristics {
            supertypes: vec![],
            card_types: vec![CardType::Sorcery],
            subtypes: vec![],
            mana_cost: None,
            color_indicator: vec![],
            power_toughness: None,
            loyalty: None,
            defense: None,
        },
        abilities,
    }
}

fn skeleton(ability: &Ability) -> String {
    ability_class(ability).unwrap().skeleton().to_string()
}

#[test]
fn a_class_names_the_kind_and_the_ordered_steps() {
    assert_eq!(
        skeleton(&Ability::Keyword(Keyword::Flying)),
        "Ability::Keyword(Keyword::Flying)"
    );
    assert_eq!(
        skeleton(&tap_for(ManaColor::Green, 1)),
        "Ability::Activated(CostPart::TapSymbol \
         Instruction::Effect(Operation::AddMana(ManaProduction::Amount)))"
    );
    assert_eq!(
        skeleton(&spell(vec![], vec![draw(2), discard(1)])),
        "Ability::Spell(Instruction::Effect(Operation::Draw) \
         Instruction::Effect(Operation::Discard))"
    );
}

#[test]
fn numbers_colors_and_filters_do_not_split_a_class() {
    assert_eq!(
        ability_class(&tap_for(ManaColor::Green, 1)).unwrap(),
        ability_class(&tap_for(ManaColor::Red, 3)).unwrap()
    );
    let narrow = slot(0, Count::Exactly(Expr::Constant(1)));
    let mut wide = slot(4, Count::UpTo(Expr::AnnouncedX));
    wide.filter = ObjectFilter::Any;
    assert_eq!(
        ability_class(&spell(vec![narrow], vec![draw(1)])).unwrap(),
        ability_class(&spell(vec![wide], vec![draw(7)])).unwrap()
    );
}

#[test]
fn the_order_of_steps_splits_a_class() {
    let one = ability_class(&spell(vec![], vec![draw(1), discard(1)])).unwrap();
    let other = ability_class(&spell(vec![], vec![discard(1), draw(1)])).unwrap();
    assert_ne!(one, other);
    assert_ne!(one.id(), other.id());
}

#[test]
fn a_target_kind_is_part_of_the_class() {
    let object = slot(0, Count::Exactly(Expr::Constant(1)));
    let player = TargetSelector::player().into_spec(TargetSlot(0));
    assert_eq!(
        skeleton(&spell(vec![object], vec![])),
        "Ability::Spell(TargetKind::Object)"
    );
    assert_eq!(
        skeleton(&spell(vec![player], vec![])),
        "Ability::Spell(TargetKind::Player)"
    );
}

#[test]
fn the_mechanic_name_is_kept_and_its_cost_amount_is_not() {
    assert_eq!(
        skeleton(&mechanic(Mechanic::Persist, 2)),
        "Ability::Mechanic(Mechanic::Persist CostPart::Mana)"
    );
    assert_eq!(
        ability_class(&mechanic(Mechanic::Persist, 2)).unwrap(),
        ability_class(&mechanic(Mechanic::Persist, 5)).unwrap()
    );
    assert_ne!(
        ability_class(&mechanic(Mechanic::Persist, 2)).unwrap(),
        ability_class(&mechanic(Mechanic::Storm, 2)).unwrap()
    );
}

#[test]
fn a_cost_branch_keeps_the_keyword_that_names_it() {
    let branch = |keyword: &str| Ability::CostBranch {
        keyword: keyword.to_string(),
        cost: Cost { parts: vec![] },
        paid: Box::new(spell(vec![], vec![draw(2)])),
        unpaid: Box::new(spell(vec![], vec![draw(1)])),
    };
    assert_eq!(
        skeleton(&branch("First")),
        "Ability::CostBranch(keyword=First \
         Ability::Spell(Instruction::Effect(Operation::Draw)) \
         Ability::Spell(Instruction::Effect(Operation::Draw)))"
    );
    assert_ne!(skeleton(&branch("First")), skeleton(&branch("Second")));
    // An edited string cannot pose as structure.
    assert!(skeleton(&branch("A) B(")).starts_with("Ability::CostBranch(keyword=\"A) B(\" "));
}

#[test]
fn presentation_adds_nothing_to_a_class() {
    let plain = Ability::Keyword(Keyword::Flying);
    let presented = Ability::WithPresentation {
        label: Some("Label".to_string()),
        reminder: true,
        ability: Box::new(Ability::Keyword(Keyword::WithReminder {
            keyword: Box::new(Keyword::Flying),
            reminder: true,
        })),
    };
    assert_eq!(
        ability_class(&plain).unwrap(),
        ability_class(&presented).unwrap()
    );
}

#[test]
fn an_id_is_a_fixed_function_of_the_skeleton() {
    let class = ability_class(&Ability::Keyword(Keyword::Flying)).unwrap();
    // FNV-1a 64 of the skeleton text, computed independently.
    assert_eq!(class.id().to_string(), "c1-658c4ec40214f8f3");
    let classes = face_classes(&face(vec![
        Ability::Keyword(Keyword::Flying),
        tap_for(ManaColor::Blue, 1),
    ]))
    .unwrap();
    assert_eq!(classes.len(), 2);
    assert_eq!(classes[0], class);
}

/// A rename in the IR must fail here, not silently drop a word from every class.
#[test]
fn every_kept_name_is_declared_as_the_class_reads_it() {
    let schema = Schema::of_ir().unwrap();
    for name in super::class::KEPT_TYPES {
        assert!(
            matches!(schema.types.get(*name), Some(TypeDef::Enum { .. })),
            "{name} is not a declared enum"
        );
    }
    for (ty, variant) in super::class::PRESENTATION {
        assert!(schema.variant(ty, variant).is_some(), "{ty}::{variant}");
    }
    for word in super::class::KEPT_WORDS {
        assert!(
            !schema.types.contains_key(*word),
            "{word} is now in the table: keep its variants as a kept type"
        );
    }
    let (_, fields) = schema.variant("Ability", "Mechanic").unwrap();
    let Fields::Named(fields) = fields else {
        panic!("Ability::Mechanic has named fields");
    };
    assert!(fields.contains(&("mechanic".to_string(), Ty::Named("Mechanic".to_string()))));
    for (owner, field) in super::class::KEPT_FIELDS {
        let (ty, variant) = owner.split_once("::").unwrap();
        let Some((_, Fields::Named(fields))) = schema.variant(ty, variant) else {
            panic!("{owner} has named fields");
        };
        let declared = fields.iter().find(|(name, _)| name == field);
        let name = match declared.map(|(_, ty)| ty) {
            Some(Ty::Named(name)) => name,
            Some(Ty::Option(inner)) if matches!(**inner, Ty::Named(_)) => {
                let Ty::Named(name) = &**inner else {
                    unreachable!()
                };
                name
            }
            other => panic!("{owner}.{field} is {other:?}"),
        };
        assert!(!super::class::KEPT_TYPES.contains(&name.as_str()));
        match schema.types.get(name) {
            None => assert_eq!(name, "String", "{owner}.{field}"),
            Some(TypeDef::Enum { variants, .. }) => assert!(
                variants
                    .iter()
                    .all(|(_, fields)| matches!(fields, Fields::Unit)),
                "{owner}.{field}: {name} has a variant with operands"
            ),
            Some(TypeDef::Struct(_)) => panic!("{owner}.{field} is a record"),
        }
    }
}

#[test]
fn a_zone_change_keeps_its_zones() {
    let moved = |from: Option<EventZone>, to: EventZone| Ability::Triggered {
        event: EventSpec::ZoneChange {
            objects: ObjectFilter::Any,
            from,
            to,
        },
        intervening_if: None,
        limits: TriggerLimits::default(),
        announcement: Announcement::empty(),
        body: Program {
            instructions: vec![draw(1)],
        },
    };
    assert_eq!(
        skeleton(&moved(None, EventZone::Battlefield)),
        "Ability::Triggered(EventSpec::ZoneChange(to=Battlefield) \
         Instruction::Effect(Operation::Draw))"
    );
    assert_eq!(
        skeleton(&moved(Some(EventZone::Battlefield), EventZone::Graveyard)),
        "Ability::Triggered(EventSpec::ZoneChange(from=Battlefield to=Graveyard) \
         Instruction::Effect(Operation::Draw))"
    );
}

#[test]
fn a_face_without_abilities_has_empty_extents() {
    assert_eq!(face_extents(&face(vec![])).unwrap(), Extents::EMPTY);
}

#[test]
fn slots_and_targets_are_summed_over_one_announcement() {
    let extents = face_extents(&face(vec![
        spell(
            vec![
                slot(0, Count::Exactly(Expr::Constant(1))),
                slot(1, Count::UpTo(Expr::Constant(2))),
            ],
            vec![draw(1)],
        ),
        spell(
            vec![slot(0, Count::Exactly(Expr::Constant(2)))],
            vec![draw(1), draw(1)],
        ),
    ]))
    .unwrap();
    assert_eq!(extents.abilities, 2);
    assert_eq!(extents.ability_nodes, 2);
    assert_eq!(extents.target_slots, Bound::AtMost(2));
    assert_eq!(extents.targets, Bound::AtMost(3));
    assert_eq!(extents.instructions, 2);
    assert_eq!(extents.effects, 2);
    assert!(!extents.depends_on_x);
}

#[test]
fn an_open_count_is_reported_as_open() {
    let on_x = face_extents(&face(vec![spell(
        vec![slot(0, Count::UpTo(Expr::AnnouncedX))],
        vec![],
    )]))
    .unwrap();
    assert_eq!(on_x.targets, Bound::Varies { on_x: true });
    assert_eq!(on_x.target_slots, Bound::AtMost(1));
    assert!(on_x.depends_on_x);

    let computed = face_extents(&face(vec![spell(
        vec![slot(0, Count::UpTo(Expr::ChosenNumber))],
        vec![],
    )]))
    .unwrap();
    assert_eq!(computed.targets, Bound::Varies { on_x: false });
    assert!(!computed.depends_on_x);

    let any = face_extents(&face(vec![spell(vec![slot(0, Count::AnyNumber)], vec![])])).unwrap();
    assert_eq!(any.targets, Bound::Unbounded);
}

#[test]
fn chosen_modes_add_their_targets_to_the_announcement() {
    let options = || {
        vec![
            mode(vec![slot(1, Count::Exactly(Expr::Constant(1)))]),
            mode(vec![slot(2, Count::UpTo(Expr::Constant(2)))]),
            mode(vec![]),
        ]
    };
    let once = face_extents(&face(vec![modal(
        Expr::Constant(2),
        ModeRepetition::OnceEach,
        options(),
    )]))
    .unwrap();
    assert_eq!(once.mode_options, 3);
    assert_eq!(once.modes_chosen, Bound::AtMost(2));
    // One own target, then the two largest modes: two targets and one.
    assert_eq!(once.targets, Bound::AtMost(4));
    assert_eq!(once.target_slots, Bound::AtMost(3));

    let repeated = face_extents(&face(vec![modal(
        Expr::Constant(3),
        ModeRepetition::MayRepeat,
        options(),
    )]))
    .unwrap();
    assert_eq!(repeated.modes_chosen, Bound::AtMost(3));
    assert_eq!(repeated.targets, Bound::AtMost(7));

    // Without repetition the options cap an open number of modes.
    let open = face_extents(&face(vec![modal(
        Expr::AnnouncedX,
        ModeRepetition::OnceEach,
        options(),
    )]))
    .unwrap();
    assert_eq!(open.modes_chosen, Bound::AtMost(3));
    assert_eq!(open.targets, Bound::AtMost(4));
    assert!(!open.depends_on_x);

    let open_repeated = face_extents(&face(vec![modal(
        Expr::AnnouncedX,
        ModeRepetition::MayRepeat,
        options(),
    )]))
    .unwrap();
    assert_eq!(open_repeated.modes_chosen, Bound::Varies { on_x: true });
    assert_eq!(open_repeated.targets, Bound::Varies { on_x: true });
    assert!(open_repeated.depends_on_x);
}

#[test]
fn nested_programs_count_toward_their_printed_ability() {
    let branch = Instruction::If {
        condition: Condition::Searched(ResultId(0)),
        then: Program {
            instructions: vec![draw(1)],
        },
        otherwise: Program {
            instructions: vec![draw(1), discard(1)],
        },
    };
    let flat = face_extents(&face(vec![spell(vec![], vec![draw(1)])])).unwrap();
    let nested = face_extents(&face(vec![spell(vec![], vec![branch])])).unwrap();
    assert_eq!(nested.instructions, 4);
    assert_eq!(nested.effects, 3);
    assert!(nested.tree_depth > flat.tree_depth);
}

#[test]
fn a_pool_is_covered_by_the_fold_of_its_faces() {
    let mut pool = Extents::EMPTY;
    for abilities in [
        vec![spell(vec![slot(0, Count::AnyNumber)], vec![])],
        vec![
            spell(vec![], vec![draw(1), draw(1), draw(1)]),
            Ability::Keyword(Keyword::Flying),
        ],
        vec![spell(vec![slot(0, Count::UpTo(Expr::AnnouncedX))], vec![])],
    ] {
        pool.cover(&face_extents(&face(abilities)).unwrap());
    }
    assert_eq!(pool.abilities, 2);
    assert_eq!(pool.instructions, 3);
    assert_eq!(pool.targets, Bound::Unbounded);
    assert!(pool.depends_on_x);
}
