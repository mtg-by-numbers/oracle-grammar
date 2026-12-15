use crate::display::{AstPath, DisplayError, DisplayPrintLimits, DisplayRole, PathStep, WordForm};
use crate::engine::{PrintedPowerToughness, empty_card_characteristics};
use crate::model::mtg_types::{CardType, SubType};
use crate::model::{
    ir::Ability,
    value::{Value, from_value},
};

fn source_template(name: &str, text: &str, card_type: CardType) -> crate::display::FaceTemplate {
    let engine = crate::test_support::engine();
    let mut characteristics = empty_card_characteristics();
    characteristics.card_types.push(card_type);
    let context = engine
        .card_input_context(name, text, &characteristics, PrintedPowerToughness::Absent)
        .unwrap();
    let parsed = engine.parse_card_with_source(name, text, &context).unwrap();
    assert_eq!(parsed.readings.len(), 1);
    engine
        .display_source(name, text, &context, &parsed.readings[0])
        .unwrap()
}

#[test]
fn display_source_landwalk_and_color_follow_the_selected_ast() {
    let text = "Islandwalk\nProtection from blue";
    let template = source_template("Example", text, CardType::Creature);
    assert_eq!(template.text, text);
    assert_eq!(template.nodes.len(), 2, "{:?}", template.nodes);
    let vocabulary: Vec<_> = template
        .spans
        .iter()
        .map(|span| (&text[span.bytes.clone()], span))
        .collect();
    let (word, island) = vocabulary[0];
    assert_eq!(word, "Islandwalk");
    assert_eq!(
        island.role,
        DisplayRole::BasicLandType {
            value: "Island".into(),
            form: WordForm::Walk
        }
    );
    assert_eq!(island.operands.len(), 1);
    assert!(
        island.operands[0]
            .relative_to(&template.nodes[0].path)
            .is_some()
    );
    let (word, blue) = vocabulary[1];
    assert_eq!(word, "blue");
    assert_eq!(
        blue.role,
        DisplayRole::Color {
            value: "Blue".into(),
            form: WordForm::Invariant
        }
    );
    assert_eq!(blue.operands.len(), 1);
    assert!(
        blue.operands[0]
            .relative_to(&template.nodes[1].path)
            .is_some()
    );
}

#[test]
fn display_source_distinguishes_two_occurrences_with_one_semantic_value() {
    let text = "Protection from blue\nProtection from blue";
    let template = source_template("Example", text, CardType::Creature);
    let spans = template.spans;
    assert_eq!(spans.len(), 2, "{spans:?}");
    assert_ne!(spans[0].operands, spans[1].operands);
    assert_eq!(&text[spans[0].bytes.clone()], "blue");
    assert_eq!(&text[spans[1].bytes.clone()], "blue");
}

#[test]
fn display_source_follows_two_target_filters_to_their_own_slots() {
    let text = "Target green creature you control gets +2/+2 until end of turn. It fights target green creature an opponent controls.";
    let template = source_template("Hunt the Hunter", text, CardType::Sorcery);
    let greens = template
        .spans
        .iter()
        .filter(|span| &text[span.bytes.clone()] == "green")
        .collect::<Vec<_>>();
    assert_eq!(greens.len(), 2, "{:?}", template.spans);
    for (index, span) in greens.into_iter().enumerate() {
        let [operand] = span.operands.as_slice() else {
            panic!("expected one operand for target {index}, found {span:?}")
        };
        assert!(
            operand.0.windows(2).any(|path| matches!(
                path,
                [PathStep::Field(field), PathStep::Index(slot)]
                if field == "targets" && *slot == index
            )),
            "{operand:?}"
        );
    }
}

#[test]
fn display_source_keeps_a_granted_ability_target_in_its_own_announcement() {
    let text = "All Slivers have \"{T}: Target Sliver creature gets +X/+0 until end of turn, where X is the number of Slivers on the battlefield.\"";
    let template = source_template("Magma Sliver", text, CardType::Creature);
    let target = template
        .spans
        .iter()
        .find(|span| &text[span.bytes.clone()] == "Sliver")
        .unwrap();
    assert!(
        target.operands.iter().any(|path| {
            path.0
                .iter()
                .any(|step| matches!(step, PathStep::Variant(name) if name == "GrantAbility"))
                && path
                    .0
                    .iter()
                    .any(|step| matches!(step, PathStep::Field(name) if name == "targets"))
        }),
        "{target:?}"
    );
}

#[test]
fn display_source_keeps_the_same_written_token_in_both_cast_branches() {
    let text = "Kicker {5} (You may pay an additional {5} as you cast this spell.)\nCreate a 7/1 red Elemental creature token with trample and haste. Exile it at the beginning of the next end step. If this spell was kicked, that creature gets +7/+0 until end of turn.";
    let template = source_template("Elemental Appeal", text, CardType::Sorcery);
    let red = template
        .spans
        .iter()
        .find(|span| &text[span.bytes.clone()] == "red")
        .unwrap();
    assert_eq!(red.operands.len(), 2, "{red:?}");
    for branch in ["paid", "unpaid"] {
        assert!(
            red.operands.iter().any(|path| {
                path.0
                    .iter()
                    .any(|step| matches!(step, PathStep::Field(field) if field == branch))
            }),
            "{red:?}"
        );
    }
}

#[test]
fn display_source_tracks_canonical_color_order_and_spells_split_for_reminders() {
    let text = "Spells you control can't be countered by blue or black spells this turn, and creatures you control can't be the targets of blue or black spells this turn.";
    let template = source_template("Autumn's Veil", text, CardType::Instant);
    for (word, canonical_index) in [("blue", 1), ("black", 0)] {
        let spans = template
            .spans
            .iter()
            .filter(|span| &text[span.bytes.clone()] == word)
            .collect::<Vec<_>>();
        assert_eq!(spans.len(), 2, "{word}: {:?}", template.spans);
        assert_ne!(spans[0].operands, spans[1].operands);
        for span in spans {
            assert!(
                span.operands.iter().all(|operand| operand.0.ends_with(&[
                    PathStep::Index(canonical_index),
                    PathStep::Variant("Color".into()),
                    PathStep::Index(0),
                ])),
                "{word}: {span:?}"
            );
        }
    }
    let text = "Create a 0/3 blue Crab creature token.\nInvestigate. (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")";
    let template = source_template("Hard Evidence", text, CardType::Sorcery);
    for word in ["blue", "Crab"] {
        assert!(
            template
                .spans
                .iter()
                .any(|span| { &text[span.bytes.clone()] == word && !span.operands.is_empty() }),
            "{word}: {:?}",
            template.spans
        );
    }
}

#[test]
fn display_source_keeps_words_through_a_deferred_return_and_shared_count() {
    let text = "Return all nonblue creatures to their owners' hands.";
    let template = source_template("Inundate", text, CardType::Sorcery);
    assert!(
        template.spans.iter().any(|span| {
            &text[span.bytes.clone()] == "nonblue"
                && span.role
                    == DisplayRole::Color {
                        value: "Blue".into(),
                        form: WordForm::Non,
                    }
                && span.operands.len() == 1
        }),
        "{:?}",
        template.spans
    );

    let text = "Equipped creature gets +1/+1 for each Swamp you control.";
    let template = source_template("Lashwrithe", text, CardType::Artifact);
    let swamp = template
        .spans
        .iter()
        .find(|span| &text[span.bytes.clone()] == "Swamp")
        .unwrap();
    assert_eq!(swamp.operands.len(), 2, "{swamp:?}");
    for field in ["power", "toughness"] {
        assert!(
            swamp.operands.iter().any(|path| path
                .0
                .iter()
                .any(|step| matches!(step, PathStep::Field(name) if name == field))),
            "{swamp:?}"
        );
    }
}

#[test]
fn display_source_uses_context_for_subtypes_with_invariant_spelling() {
    let text = "Protection from Kavu";
    let template = source_template("Shoreline Raider", text, CardType::Creature);
    assert!(
        template
            .spans
            .iter()
            .any(|span| { &text[span.bytes.clone()] == "Kavu" && !span.operands.is_empty() }),
        "{:?}",
        template.spans
    );

    let text = "Kicker {1}{U} (You may pay an additional {1}{U} as you cast this spell.)\nWhen Slinn Voda enters, if it was kicked, return all creatures to their owners' hands except for Merfolk, Krakens, Leviathans, Octopuses, and Serpents.";
    let template = source_template("Slinn Voda, the Rising Deep", text, CardType::Creature);
    assert!(
        template.spans.iter().any(|span| {
            &text[span.bytes.clone()] == "Merfolk"
                && span.role
                    == DisplayRole::CreatureType {
                        value: "Merfolk".into(),
                        form: WordForm::Plural,
                    }
                && !span.operands.is_empty()
        }),
        "{:?}",
        template.spans
    );
}

#[test]
fn display_source_preserves_the_amount_definition_and_other_words() {
    let text = "Create X 2/2 black Zombie Berserker creature tokens, where X is the number of nontoken creatures that died this turn.\nForetell {B} (During your turn, you may pay {2} and exile this card from your hand face down. Cast it on a later turn for its foretell cost.)";
    let template = source_template("Rise of the Dread Marn", text, CardType::Instant);
    for word in ["black", "Zombie", "Berserker"] {
        assert!(
            template
                .spans
                .iter()
                .any(|span| { &text[span.bytes.clone()] == word && !span.operands.is_empty() }),
            "{word}: {:?}",
            template.spans
        );
    }
}

#[test]
fn display_source_keeps_colors_in_typed_vocabulary_and_retained_animation() {
    let text = "{1}{W}: Target permanent you control gains protection from white until end of turn.\n{1}: Target spell or permanent becomes white until end of turn.";
    let template = source_template("Eight-and-a-Half-Tails", text, CardType::Creature);
    let whites = template
        .spans
        .iter()
        .filter(|span| &text[span.bytes.clone()] == "white")
        .collect::<Vec<_>>();
    assert_eq!(whites.len(), 2, "{:?}", template.spans);
    assert!(
        whites[1].operands.iter().any(|path| {
            path.0.ends_with(&[
                PathStep::Variant("Vocabulary".into()),
                PathStep::Field("form".into()),
            ])
        }),
        "{:?}",
        whites[1]
    );

    let text = "If you control two or more other lands, this land enters tapped.\n{T}: Add {U}.\n{5}{U}: Until end of turn, this land becomes a 7/7 blue Giant creature with ward {3}. It's still a land. (Whenever it becomes the target of a spell or ability an opponent controls, counter it unless that player pays {3}.)";
    let template = source_template("Hall of Storm Giants", text, CardType::Land);
    for word in ["blue", "Giant"] {
        assert!(
            template
                .spans
                .iter()
                .any(|span| { &text[span.bytes.clone()] == word && !span.operands.is_empty() }),
            "{word}: {:?}",
            template.spans
        );
    }
}

#[test]
fn display_source_finds_landwalk_in_a_keyword_with_shared_reminder_text() {
    let text = "First strike, forestwalk, vigilance (This creature deals combat damage before creatures without first strike, it can't be blocked as long as defending player controls a Forest, and attacking doesn't cause this creature to tap.)";
    let template = source_template("Mirri, Cat Warrior", text, CardType::Creature);
    assert!(
        template.spans.iter().any(|span| {
            &text[span.bytes.clone()] == "forestwalk"
                && span.role
                    == DisplayRole::BasicLandType {
                        value: "Forest".into(),
                        form: WordForm::Walk,
                    }
                && !span.operands.is_empty()
        }),
        "{:?}",
        template.spans
    );

    let text = "{T}: Destroy target creature with islandwalk.";
    let template = source_template("Merfolk Assassin", text, CardType::Creature);
    assert!(template.spans.iter().any(|span| {
        &text[span.bytes.clone()] == "islandwalk"
            && span.role
                == DisplayRole::BasicLandType {
                    value: "Island".into(),
                    form: WordForm::Walk,
                }
            && !span.operands.is_empty()
    }));
}

#[test]
fn display_source_keeps_class_level_and_entry_replacement_vocabulary() {
    let class = "(Gain the next level as a sorcery to add its ability.)\nWhen this Class enters, create a 1/1 blue and red Otter creature token with prowess.\n{3}{U}: Level 2\nWhen this Class becomes level 2, return target instant or sorcery card from your graveyard to your hand.\n{5}{U}: Level 3\nWhenever you cast an instant or sorcery spell, create a 1/1 blue and red Otter creature token with prowess.";
    let template = source_template("Stormchaser's Talent", class, CardType::Enchantment);
    for word in ["blue", "red", "Otter"] {
        let spans = template
            .spans
            .iter()
            .filter(|span| &class[span.bytes.clone()] == word)
            .collect::<Vec<_>>();
        assert_eq!(spans.len(), 2, "{word}: {:?}", template.spans);
        assert_ne!(spans[0].operands, spans[1].operands);
    }
    let land = "As this land enters, you may reveal a Mountain or Forest card from your hand. If you don't, this land enters tapped.\n{T}: Add {R} or {G}.";
    let template = source_template("Game Trail", land, CardType::Land);
    for word in ["Mountain", "Forest"] {
        assert!(
            template
                .spans
                .iter()
                .any(|span| { &land[span.bytes.clone()] == word && !span.operands.is_empty() }),
            "{word}: {:?}",
            template.spans
        );
    }
}

#[test]
fn display_source_tracks_attached_forms_and_article_agreement() {
    let text = "Until end of turn, whenever a player taps an Island for mana, that player adds an additional {U}.";
    let template = source_template("High Tide", text, CardType::Instant);
    let island = template
        .spans
        .iter()
        .find(|span| &text[span.bytes.clone()] == "Island")
        .unwrap();
    assert_eq!(&text[island.article.clone().unwrap()], "an");
    assert!(!island.operands.is_empty());
    assert!(
        !template
            .spans
            .iter()
            .any(|span| &text[span.bytes.clone()] == "U")
    );
    let engine = crate::test_support::engine();
    let swamp = engine
        .display_vocabulary()
        .iter()
        .find(|entry| entry.value == "Swamp")
        .unwrap();
    assert_eq!(
        crate::tokens::indefinite_article(swamp.spelling(WordForm::Singular).unwrap()),
        "a"
    );
    let text = "Destroy target nonblack creature.";
    let template = source_template("Doom Blade", text, CardType::Instant);
    assert!(
        template
            .spans
            .iter()
            .any(|span| &text[span.bytes.clone()] == "nonblack"
                && span.role
                    == DisplayRole::Color {
                        value: "Black".into(),
                        form: WordForm::Non
                    }
                && !span.operands.is_empty())
    );
}

#[test]
fn display_source_modes_keep_individual_paths() {
    let text = "Choose one —\n• Counter target red spell.\n• Destroy target red permanent.";
    let template = source_template("Blue Elemental Blast", text, CardType::Instant);
    let modes: Vec<_> = template
        .nodes
        .iter()
        .filter(|node| node.kind == crate::display::DisplayNodeKind::Mode)
        .collect();
    assert_eq!(modes.len(), 2, "{:?}", template.nodes);
    let first = template.at(&modes[0].path).unwrap();
    let second = template.at(&modes[1].path).unwrap();
    assert!(first.text.contains("Counter target red spell."));
    assert!(second.text.contains("Destroy target red permanent."));
    for node in [first, second] {
        assert!(
            node.spans
                .iter()
                .any(|span| &node.text[span.bytes.clone()] == "red" && !span.operands.is_empty())
        );
    }
}

#[test]
fn display_source_nested_token_distinguishes_granter_and_holder() {
    let text = "Whenever a nontoken creature you control dies, put a slime counter on this enchantment, then create a green Ooze creature token with \"This token's power and toughness are each equal to the number of slime counters on Gutter Grime.\"";
    let template = source_template("Gutter Grime", text, CardType::Enchantment);
    let nested = template
        .nodes
        .iter()
        .find(|node| {
            node.path.0.len() > 1 && text[node.bytes.clone()].contains("This token's power")
        })
        .unwrap();
    let ability = template.at(&nested.path).unwrap();
    let origin = ability
        .spans
        .iter()
        .find(|span| span.role == DisplayRole::GrantingName)
        .unwrap();
    assert_eq!(&ability.text[origin.bytes.clone()], "Gutter Grime");
    assert!(!origin.operands.is_empty());
    assert!(
        template
            .spans
            .iter()
            .any(|span| &text[span.bytes.clone()] == "Ooze"
                && span.role
                    == DisplayRole::CreatureType {
                        value: "Ooze".into(),
                        form: WordForm::Singular
                    })
    );
}

#[test]
fn display_source_only_marks_declared_reminders() {
    let text = "Flying (This creature can't be blocked except by creatures with flying or reach.)";
    let template = source_template("Example", text, CardType::Creature);
    let reminder = template
        .spans
        .iter()
        .find(|span| span.role == DisplayRole::Reminder)
        .unwrap();
    assert_eq!(
        &text[reminder.bytes.clone()],
        "(This creature can't be blocked except by creatures with flying or reach.)"
    );
}

#[test]
fn display_print_verifies_current_operands_and_reports_spent_budget() {
    let engine = crate::test_support::engine();
    let source = "Protection from blue";
    let mut characteristics = empty_card_characteristics();
    characteristics.card_types.push(CardType::Creature);
    let context = engine
        .card_input_context(
            "Example",
            source,
            &characteristics,
            PrintedPowerToughness::Absent,
        )
        .unwrap();
    let parsed = engine
        .parse_card_with_source("Example", source, &context)
        .unwrap();
    let mut ir = parsed.readings[0].abilities[0].clone();
    let predicate = ir.pointer_mut("/args/args/Objects/filter/args").unwrap();
    assert_eq!(*predicate, "Blue");
    *predicate = Value::from("Red");
    let ability: Ability = from_value(ir).unwrap();
    let default = DisplayPrintLimits::default();
    let print = || {
        engine
            .print_display_ability("Example", &ability, &context, &[], default)
            .unwrap()
    };
    let first = print();
    assert_eq!(first, print());
    assert_eq!(first.text, "Protection from red");
    assert_eq!(
        first.spans[0].role,
        DisplayRole::Color {
            value: "Red".into(),
            form: WordForm::Invariant
        }
    );
    assert_eq!(&first.text[first.spans[0].bytes.clone()], "red");
    let sourced = engine
        .display_source("Example", source, &context, &parsed.readings[0])
        .unwrap();
    let original = sourced.at(&AstPath(vec![PathStep::Index(0)])).unwrap();
    let mut substituted = original.text;
    substituted.replace_range(original.spans[0].bytes.clone(), "red");
    assert_eq!(substituted, first.text);
    assert!(matches!(
        engine.print_display_ability(
            "Example",
            &ability,
            &context,
            &[],
            DisplayPrintLimits {
                render_work: 1,
                ..default
            }
        ),
        Err(DisplayError::LimitExceeded(_))
    ));
    assert!(matches!(
        engine.print_display_ability(
            "Example",
            &ability,
            &context,
            &["unknown-rule.0".into()],
            default
        ),
        Err(DisplayError::InvalidKey)
    ));
    assert!(matches!(
        engine.print_display_ability(
            "Example",
            &ability,
            &context,
            &[],
            DisplayPrintLimits {
                verify_steps: 1,
                ..default
            }
        ),
        Err(DisplayError::LimitExceeded(_))
    ));
}

#[test]
fn display_trace_keeps_conditionals_and_multiple_created_token_operands() {
    let text = "When Beza enters, create a Treasure token if an opponent controls more lands than you. You gain 4 life if an opponent has more life than you. Create two 1/1 blue Fish creature tokens if an opponent controls more creatures than you. Draw a card if an opponent has more cards in hand than you.";
    let template = source_template("Beza, the Bounding Spring", text, CardType::Creature);
    let spans = |expected| {
        template
            .spans
            .iter()
            .find(|span| {
                &template.text[span.bytes.clone()] == expected && !span.operands.is_empty()
            })
            .unwrap_or_else(|| panic!("unattributed {expected:?} in {:?}", template.spans))
    };
    assert!(matches!(spans("blue").role, DisplayRole::Color { .. }));
    assert!(matches!(
        spans("Fish").role,
        DisplayRole::CreatureType { .. }
    ));
    // The token's intrinsic rules are not written out in this ability.
    assert_eq!(template.nodes.len(), 1);
}

#[test]
fn display_trace_protects_named_cards_and_preserves_explanation_boundaries() {
    let text = "{T}: Choose a card name that hasn't been chosen from among Disenchant, Braingeyser, Terror, Shivan Dragon, Regrowth, and Black Lotus. Create a copy of the card with the chosen name. You may cast the copy. (You still pay its costs.)";
    let template = source_template("Garth One-Eye", text, CardType::Creature);
    let black_lotus = template
        .spans
        .iter()
        .find(|span| &text[span.bytes.clone()] == "Black Lotus")
        .unwrap();
    assert_eq!(black_lotus.role, DisplayRole::ProtectedName);
    assert!(!black_lotus.operands.is_empty());
    assert!(
        !template
            .spans
            .iter()
            .any(|span| matches!(span.role, DisplayRole::Color { .. }))
    );
    assert!(
        template
            .spans
            .iter()
            .any(|span| span.role == DisplayRole::Reminder
                && &text[span.bytes.clone()] == "(You still pay its costs.)")
    );
}

#[test]
fn display_reminder_does_not_steal_the_keywords_or_subtypes_it_explains() {
    let text = "Other Merfolk get +1/+1 and have islandwalk. (They can't be blocked as long as defending player controls an Island.)";
    let template = source_template("Lord of Atlantis", text, CardType::Creature);
    let spans = |expected| {
        template
            .spans
            .iter()
            .find(|span| &text[span.bytes.clone()] == expected)
    };
    assert!(matches!(
        spans("Merfolk").unwrap().role,
        DisplayRole::CreatureType { .. }
    ));
    assert!(matches!(
        spans("islandwalk").unwrap().role,
        DisplayRole::BasicLandType { .. }
    ));
    assert!(spans("Island").is_none());
    assert_eq!(
        spans("(They can't be blocked as long as defending player controls an Island.)")
            .unwrap()
            .role,
        DisplayRole::Reminder
    );
}

#[test]
fn display_source_marks_a_declared_label_and_keeps_operands_after_it() {
    let text = "Landfall — Whenever a land you control enters, destroy target black creature.";
    let template = source_template("Example", text, CardType::Creature);
    assert!(
        template.spans.iter().any(
            |span| span.role == DisplayRole::Label && &text[span.bytes.clone()] == "Landfall —"
        )
    );
    assert!(
        template
            .spans
            .iter()
            .any(|span| matches!(span.role, DisplayRole::Color { .. })
                && &text[span.bytes.clone()] == "black"
                && !span.operands.is_empty())
    );
}

#[test]
fn display_dungeon_uses_room_body_paths_and_protects_layout_names() {
    let text = "Entrance — Scry 1. (Leads to: Red Room)\nRed Room — Create a 1/1 red Goblin creature token.";
    let template = source_template("Display Dungeon", text, CardType::Dungeon);
    let room = AstPath(vec![PathStep::Index(1)]);
    let room = template.at(&room).unwrap();
    assert_eq!(
        room.text,
        "Red Room — Create a 1/1 red Goblin creature token."
    );
    assert!(
        room.spans
            .iter()
            .any(|s| s.role == DisplayRole::ProtectedName)
    );
    assert!(
        room.spans
            .iter()
            .any(|s| matches!(s.role, DisplayRole::Color { .. })
                && &room.text[s.bytes.clone()] == "red"
                && s.operands[0].0.starts_with(&[
                    PathStep::Variant("DungeonRoom".into()),
                    PathStep::Field("body".into())
                ]))
    );
}

#[test]
fn display_granted_activation_can_be_read_on_its_own() {
    let name = "Hermetic Study";
    let text = "Enchant creature\nEnchanted creature has \"{T}: This creature deals 1 damage to any target.\"";
    let engine = crate::test_support::engine();
    let mut characteristics = empty_card_characteristics();
    characteristics.card_types.push(CardType::Enchantment);
    let context = engine
        .card_input_context(name, text, &characteristics, PrintedPowerToughness::Absent)
        .unwrap();
    let parsed = engine.parse_card_with_source(name, text, &context).unwrap();
    let template = engine
        .display_source(name, text, &context, &parsed.readings[0])
        .unwrap();
    let ability = template
        .nodes
        .iter()
        .find(|node| {
            node.path.0.len() > 1
                && node.path.0.iter().any(
                    |step| matches!(step, PathStep::Variant(variant) if variant == "GrantAbility"),
                )
        })
        .unwrap_or_else(|| panic!("{:?}", template.nodes));
    let info = template.at(&ability.path).unwrap();
    assert_eq!(
        engine
            .display_source_node(name, text, &context, &parsed.readings[0], &ability.path)
            .unwrap(),
        info
    );
    assert!(
        info.text
            .contains("{T}: This creature deals 1 damage to any target.")
    );
    assert!(!info.text.contains("Enchanted creature has"));
}

#[test]
fn display_dungeon_inverse_composes_verified_rooms_in_one_budget() {
    let engine = crate::test_support::engine();
    let name = "Display Dungeon";
    let raw = "Entrance — Scry 1. (Leads to: Red Room)\nRed Room — Create a 1/1 red Goblin creature token.";
    let mut characteristics = empty_card_characteristics();
    characteristics.card_types.push(CardType::Dungeon);
    let context = engine
        .card_input_context(name, raw, &characteristics, PrintedPowerToughness::Absent)
        .unwrap();
    let reading = engine
        .parse_card_with_source(name, raw, &context)
        .unwrap()
        .readings
        .remove(0);
    let printed = engine
        .print_display(name, &reading, &context, &[], DisplayPrintLimits::default())
        .unwrap();
    assert!(
        engine
            .parse_card_with_source(name, &printed.text, &context)
            .unwrap()
            .readings
            .contains(&reading)
    );
    assert!(
        printed
            .at(&AstPath(vec![PathStep::Index(1)]))
            .unwrap()
            .text
            .contains("red Goblin")
    );
    assert!(matches!(
        engine.print_display(
            name,
            &reading,
            &context,
            &[],
            DisplayPrintLimits {
                candidates: 1,
                ..DisplayPrintLimits::default()
            }
        ),
        Err(DisplayError::LimitExceeded(_))
    ));
}

#[test]
fn display_loaded_creature_type_uses_declared_irregular_plural() {
    use crate::model::mtg_types::SubtypeDomain;
    let mut vocabulary = crate::vocabulary::CustomVocabulary::new();
    vocabulary
        .add_subtype(
            SubtypeDomain::Creature,
            "Aetherchild",
            Some("Aetherchildren"),
        )
        .unwrap();
    let engine = crate::engine::Engine::load_custom(&vocabulary).unwrap();
    let mut characteristics = empty_card_characteristics();
    characteristics.card_types.push(CardType::Creature);
    let source = "Other Aetherchildren get +1/+1.";
    let context = engine
        .card_input_context(
            "Example",
            source,
            &characteristics,
            PrintedPowerToughness::Absent,
        )
        .unwrap();
    let reading = engine
        .parse_card_with_source("Example", source, &context)
        .unwrap()
        .readings
        .remove(0);
    let template = engine
        .display_source("Example", source, &context, &reading)
        .unwrap();
    let span = template
        .spans
        .iter()
        .find(|span| &source[span.bytes.clone()] == "Aetherchildren")
        .unwrap();
    assert_eq!(
        span.role,
        DisplayRole::CreatureType {
            value: "Aetherchild".into(),
            form: WordForm::Plural
        }
    );
    assert_eq!(span.operands.len(), 1);
    let word = engine
        .display_vocabulary()
        .iter()
        .find(|entry| entry.value == "Aetherchild")
        .unwrap();
    assert_eq!(word.spelling(WordForm::Plural), Some("Aetherchildren"));
    assert_eq!(word.spelling(WordForm::Singular), Some("Aetherchild"));
}

#[test]
fn display_saga_keeps_chapter_notes_and_quoted_grants_separate() {
    use crate::model::mtg_types::SubType;
    let engine = crate::test_support::engine();
    let raw = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — This Saga gains \"{T}: Add {C}.\"\nII — This Saga gains \"{2}, {T}: Create a 0/0 colorless Construct artifact creature token with 'This token gets +1/+1 for each artifact you control.'\"\nIII — Search your library for an artifact card with mana cost {0} or {1}, put it onto the battlefield, then shuffle.";
    let name = "Urza's Saga";
    let mut characteristics = empty_card_characteristics();
    characteristics
        .card_types
        .extend([CardType::Enchantment, CardType::Land]);
    characteristics.subtypes.push(SubType::Saga);
    let context = engine
        .card_input_context(name, raw, &characteristics, PrintedPowerToughness::Absent)
        .unwrap();
    let reading = engine
        .parse_card_with_source(name, raw, &context)
        .unwrap()
        .readings
        .remove(0);
    let face = engine
        .display_source(name, raw, &context, &reading)
        .unwrap();
    assert!(
        face.spans
            .iter()
            .any(|span| span.role == DisplayRole::Reminder
                && raw[span.bytes.clone()].contains("Sacrifice after III"))
    );
    assert!(
        face.spans
            .iter()
            .any(|span| &raw[span.bytes.clone()] == "Construct"
                && matches!(span.role, DisplayRole::CreatureType { .. }))
    );
    assert!(face.nodes.iter().any(|node| {
        node.path
            .0
            .iter()
            .any(|step| matches!(step, PathStep::Variant(tag) if tag == "GrantAbility"))
            && &raw[node.bytes.clone()] == "{T}: Add {C}."
    }));
    assert!(face.nodes.iter().any(|node| {
        node.path
            .0
            .iter()
            .any(|step| matches!(step, PathStep::Field(field) if field == "chapters"))
            && raw[node.bytes.clone()].starts_with("III —")
    }));
}

#[test]
fn display_color_examples_are_not_rules_operands() {
    let text = "Change the text of target spell or permanent by replacing all instances of one color word with another. (For example, you may change \"target black spell\" to \"target blue spell.\" This effect lasts indefinitely.)";
    let face = source_template("Sleight of Mind", text, CardType::Instant);
    assert!(
        face.spans
            .iter()
            .any(|span| span.role == DisplayRole::Reminder
                && text[span.bytes.clone()].starts_with("(For example,"))
    );
    assert!(
        !face
            .spans
            .iter()
            .any(|span| matches!(span.role, DisplayRole::Color { .. }))
    );
}

#[test]
fn display_vocab_word_is_identified_by_its_family_even_inside_an_operand() {
    let text = "As an additional cost to cast this spell, tap an untapped Vampire you control.\nGain control of target creature. Change the text of that creature by replacing all instances of one creature type with Vampire.";
    let template = source_template("New Blood", text, CardType::Sorcery);
    let words: Vec<_> = template
        .spans
        .iter()
        .filter(|span| &text[span.bytes.clone()] == "Vampire")
        .collect();
    assert_eq!(words.len(), 2);
    assert_ne!(words[0].operands, words[1].operands);
    assert!(words[1].operands.iter().any(|path| path.0.ends_with(&[
        PathStep::Variant("Vocabulary".into()),
        PathStep::Field("form".into()),
    ])));
}

#[test]
fn display_face_names_remain_live_where_canonicalization_elides_the_reference() {
    let text = "Yorvo enters with four +1/+1 counters on it.\nWhenever another green creature you control enters, put a +1/+1 counter on Yorvo. Then if that creature's power is greater than Yorvo's power, put another +1/+1 counter on Yorvo.";
    let template = source_template("Yorvo, Lord of Garenbrig", text, CardType::Creature);
    assert!(
        template.spans.iter().any(
            |span| span.role == DisplayRole::SourceName && &text[span.bytes.clone()] == "Yorvo"
        )
    );
    assert!(
        template
            .spans
            .iter()
            .any(|span| matches!(span.role, DisplayRole::Color { .. })
                && &text[span.bytes.clone()] == "green")
    );
}

#[test]
fn display_joined_triggers_keep_each_written_event_operand() {
    let text = "This creature enters with four -1/-1 counters on it.\n{U/R}: Target creature can't block this creature this turn.\nWhenever you cast a blue spell, remove a -1/-1 counter from this creature.\nWhenever you cast a red spell, remove a -1/-1 counter from this creature.";
    let template = source_template("Shrewd Hatchling", text, CardType::Creature);
    let trigger = template.at(&AstPath(vec![PathStep::Index(2)])).unwrap();
    assert!(trigger.text.contains("blue spell") && trigger.text.contains("red spell"));
    let paths: Vec<_> = trigger
        .spans
        .iter()
        .filter_map(|span| matches!(span.role, DisplayRole::Color { .. }).then_some(&span.operands))
        .collect();
    assert_eq!(paths.len(), 2);
    assert_ne!(paths[0], paths[1]);
}

#[test]
fn display_source_keeps_granting_name_in_a_written_count_definition() {
    let text = "Enchant creature\nAt the beginning of your upkeep, you may put an arrow counter on this Aura.\nEnchanted creature has \"{T}: This creature deals X damage to target attacking or blocking creature, where X is the number of arrow counters on Archery Training.\"";
    let engine = crate::test_support::engine();
    let mut characteristics = empty_card_characteristics();
    characteristics.card_types.push(CardType::Enchantment);
    characteristics.subtypes.push(SubType::Aura);
    let context = engine
        .card_input_context(
            "Archery Training",
            text,
            &characteristics,
            PrintedPowerToughness::Absent,
        )
        .unwrap();
    let reading = engine
        .parse_card_with_source("Archery Training", text, &context)
        .unwrap();
    let template = engine
        .display_source("Archery Training", text, &context, &reading.readings[0])
        .unwrap();
    assert!(template.spans.iter().any(|span| {
        &text[span.bytes.clone()] == "Archery Training"
            && span.role == DisplayRole::GrantingName
            && !span.operands.is_empty()
    }));
}

#[test]
fn display_flattens_die_result_rows_without_aliasing_same_color() {
    let text = "Exile target creature, then roll a d20.\n1—9 | Its controller creates a 4/4 green Ox creature token.\n10—19 | Its controller creates a 2/2 green Boar creature token.\n20 | Its controller creates a 0/1 white Goat creature token.";
    let template = source_template("Contraband Livestock", text, CardType::Instant);
    let greens: Vec<_> = template
        .spans
        .iter()
        .filter(|span| &text[span.bytes.clone()] == "green")
        .collect();
    assert_eq!(greens.len(), 2);
    assert_eq!(greens[0].operands.len(), 1);
    assert_eq!(greens[1].operands.len(), 1);
    assert_ne!(greens[0].operands, greens[1].operands);
}

#[test]
fn display_repeated_modal_restriction_addresses_the_owning_ability() {
    let text = "{X}, {T}: Choose one —\n• Prevent the next X damage that would be dealt to target creature this turn. Spend only white mana on X.\n• You gain X life. Spend only white mana on X.";
    let template = source_template("Atalya, Samite Master", text, CardType::Creature);
    let modes: Vec<_> = template
        .nodes
        .iter()
        .filter(|node| node.kind == crate::display::DisplayNodeKind::Mode)
        .map(|node| template.at(&node.path).unwrap())
        .collect();
    assert_eq!(modes.len(), 2);
    let paths: Vec<_> = modes
        .iter()
        .map(|mode| {
            let white = mode
                .spans
                .iter()
                .find(|span| &mode.text[span.bytes.clone()] == "white")
                .unwrap();
            assert!(white.operands.is_empty());
            assert_eq!(white.enclosing_operands.len(), 1);
            &white.enclosing_operands[0]
        })
        .collect();
    assert_eq!(paths[0], paths[1]);
}

#[test]
fn display_repeated_mana_source_noun_points_to_one_filter() {
    let text = "At the beginning of each upkeep, count the number of permanents. If the number is odd, until end of turn, red creatures get +1/+1 and whenever a player taps a Mountain for mana, that player adds an additional {R}. If the number is even, until end of turn, red creatures get -1/-1 and if a player taps a Mountain for mana, that Mountain produces colorless mana instead of any other type.";
    let template = source_template("Chaos Moon", text, CardType::Enchantment);
    let mountains: Vec<_> = template
        .spans
        .iter()
        .filter(|span| &text[span.bytes.clone()] == "Mountain")
        .collect();
    assert_eq!(mountains.len(), 3);
    assert_eq!(mountains[1].operands.len(), 1);
    assert_ne!(mountains[0].operands, mountains[1].operands);
    assert_eq!(mountains[1].operands, mountains[2].operands);
}

#[test]
fn display_source_keeps_a_fixed_self_name_path_and_the_mechanic_reminder() {
    let text = "Violent Echoes deals 6 damage to target creature or planeswalker. If excess damage was dealt to that permanent this way, empower Jace X, where X is that excess damage. (Put that many loyalty counters on a Jace token you control. If you don't control one, first create a blue Jace planeswalker token with \"[−1]: Surveil 1\" and \"[−3]: Draw a card.\")";
    let template = source_template("Violent Echoes", text, CardType::Sorcery);
    assert!(template.spans.iter().any(|span| {
        &text[span.bytes.clone()] == "Violent Echoes"
            && span.role == DisplayRole::SourceName
            && !span.operands.is_empty()
    }));
    assert!(template.spans.iter().any(|span| {
        span.role == DisplayRole::Reminder && text[span.bytes.clone()].contains("blue Jace")
    }));
}

#[test]
fn attachment_resolution_prints_through_reminders_and_ability_labels() {
    let engine = crate::test_support::engine();
    for (name, text, ty, subtype) in [
        (
            "Regeneration",
            "Enchant creature (Target a creature as you cast this. This card enters attached to that creature.)\n{G}: Regenerate enchanted creature. (The next time that creature would be destroyed this turn, instead tap it, remove it from combat, and heal all damage on it.)",
            CardType::Enchantment,
            SubType::Aura,
        ),
        (
            "Robe of Stars",
            "Equipped creature gets +0/+3.\nAstral Projection — {1}{W}: Equipped creature phases out. (Treat it and anything attached to it as though they don't exist until its controller's next turn.)\nEquip {1}",
            CardType::Artifact,
            SubType::Equipment,
        ),
    ] {
        let mut characteristics = empty_card_characteristics();
        characteristics.card_types.push(ty);
        characteristics.subtypes.push(subtype);
        let context = engine
            .card_input_context(name, text, &characteristics, PrintedPowerToughness::Absent)
            .unwrap();
        let parsed = engine.parse_card_with_source(name, text, &context).unwrap();
        assert_eq!(parsed.readings.len(), 1, "{name}");
        let reading = &parsed.readings[0];
        let printed = engine
            .print_card_keyed_with_source(name, reading, &context, &[])
            .unwrap()
            .unwrap_or_else(|| panic!("{name}"));
        let template = engine
            .print_display(name, reading, &context, &[], DisplayPrintLimits::default())
            .unwrap();
        for generated in [printed, template.text] {
            let reparsed = engine
                .parse_card_with_source(name, &generated, &context)
                .unwrap();
            assert!(reparsed.readings.contains(reading), "{name}: {generated}");
        }
    }
}

#[test]
fn entry_prohibition_owns_the_whole_clause() {
    let lands = "Lands can't enter the battlefield.";
    let play = "Players can't play lands.";
    let upkeep = "At the beginning of each upkeep, any player may sacrifice two lands of their choice or have this enchantment deal 5 damage to that player. If a player does either, destroy this enchantment.";
    for lines in [vec![lands], vec![lands, play], vec![play, lands, upkeep]] {
        let text = lines.join("\n");
        let face = source_template("Worms of the Earth", &text, CardType::Enchantment);
        for (index, line) in lines.iter().enumerate() {
            let node = face.at(&AstPath(vec![PathStep::Index(index)])).unwrap();
            assert_eq!(node.text.trim_end_matches('.'), line.trim_end_matches('.'));
        }
    }
}

#[test]
fn entry_prohibition_preserves_subject_attribution_and_origin() {
    let text = "Red creature cards in graveyards can't enter the battlefield.";
    let engine = crate::test_support::engine();
    let mut characteristics = empty_card_characteristics();
    characteristics.card_types.push(CardType::Enchantment);
    let context = engine
        .card_input_context(
            "Example",
            text,
            &characteristics,
            PrintedPowerToughness::Absent,
        )
        .unwrap();
    let parsed = engine
        .parse_card_with_source("Example", text, &context)
        .unwrap();
    let [reading] = parsed.readings.as_slice() else {
        panic!("expected exactly one zone-qualified prohibition");
    };
    let ability = &reading.abilities[0];
    assert_eq!(ability["kind"], "CantEnter");
    assert_eq!(ability["args"]["from"]["Players"]["zone"], "Graveyard");
    let face = engine
        .display_source("Example", text, &context, reading)
        .unwrap();
    let node = face.at(&AstPath(vec![PathStep::Index(0)])).unwrap();
    assert_eq!(node.text.trim_end_matches('.'), text.trim_end_matches('.'));
    let color = node
        .spans
        .iter()
        .find(|span| matches!(span.role, DisplayRole::Color { .. }))
        .unwrap();
    assert_eq!(&node.text[color.bytes.clone()], "Red");
    assert!(
        color
            .operands
            .iter()
            .any(|path| path.0.contains(&PathStep::Field("cards".into())))
    );
}

#[test]
fn repeated_static_selectors_keep_each_color_and_each_change() {
    let engine = crate::test_support::engine();
    let mut characteristics = empty_card_characteristics();
    characteristics.card_types.push(CardType::Enchantment);
    let green = "Green creatures get +1/+1.";
    let blue = "Blue creatures get +1/+1.";
    for (text, counts) in [
        (green.to_owned(), vec![1]),
        (format!("{green}\n{green}"), vec![2]),
        (format!("{green}\n{blue}"), vec![1, 1]),
    ] {
        let context = engine
            .card_input_context(
                "Probe",
                &text,
                &characteristics,
                PrintedPowerToughness::Absent,
            )
            .unwrap();
        let parse = |source: &str| {
            let parsed = engine
                .parse_card_with_source("Probe", source, &context)
                .unwrap();
            assert_eq!(parsed.readings.len(), 1);
            parsed.readings.into_iter().next().unwrap()
        };
        let reading = parse(&text);
        let abilities = reading.abilities.as_array().unwrap();
        assert_eq!(abilities.len(), counts.len());
        for (ability, count) in abilities.iter().zip(&counts) {
            let changes = ability["args"]["changes"].as_array().unwrap();
            assert_eq!(changes.len(), *count);
            for change in changes {
                assert_eq!(change["kind"], "Pump");
                assert_eq!(change["args"]["power"]["args"], 1);
                assert_eq!(change["args"]["toughness"]["args"], 1);
            }
        }
        let face = engine
            .display_source("Probe", &text, &context, &reading)
            .unwrap();
        let colors: Vec<_> = face
            .spans
            .iter()
            .filter(|s| matches!(s.role, DisplayRole::Color { .. }))
            .collect();
        assert_eq!(colors.len(), text.lines().count());
        if counts == [2] {
            assert_eq!(colors[0].bytes, 0..5);
            assert_eq!(colors[1].bytes, 27..32);
            assert_eq!(colors[0].operands.len(), 1);
            assert_eq!(colors[0].operands, colors[1].operands);
            let mut edited = text.clone();
            for span in colors.iter().rev() {
                edited.replace_range(span.bytes.clone(), "Blue");
            }
            let changed = parse(&edited);
            assert_eq!(
                changed.abilities[0]["args"]["changes"],
                abilities[0]["args"]["changes"]
            );
            let selector =
                &changed.abilities[0]["args"]["affected"]["Objects"]["args"]["filter"]["args"];
            let colors: Vec<_> = selector
                .as_array()
                .unwrap()
                .iter()
                .filter(|f| f["kind"] == "Color")
                .map(|f| f["args"].as_str().unwrap())
                .collect();
            assert_eq!(colors, ["Blue"]);
        } else if counts.len() == 2 {
            assert_ne!(colors[0].operands, colors[1].operands);
        }
        let printed = engine
            .print_display(
                "Probe",
                &reading,
                &context,
                &[],
                DisplayPrintLimits::default(),
            )
            .unwrap();
        assert_eq!(parse(&printed.text), reading);
        assert_eq!(
            printed.text.matches("Green").count(),
            text.matches("Green").count()
        );
    }
}
