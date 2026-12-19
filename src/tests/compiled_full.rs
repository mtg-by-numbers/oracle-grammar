use crate::engine::Engine;
use crate::test_support::engine;

#[test]
fn full_table_preserves_rule_ids_and_verified_printing() {
    let source = engine();
    let table = source.compile_full().expect("compile full grammar");
    let compiled = Engine::from_compiled_reader(table.as_slice()).expect("load full table");

    assert_eq!(compiled.rule_count(), source.rule_count());
    assert_eq!(compiled.grammar.names, source.grammar.names);
    assert_eq!(compiled.grammar.fingerprint, source.grammar.fingerprint);
    assert_eq!(
        compiled.grammar.presentation_labels,
        source.grammar.presentation_labels,
    );
    #[cfg(feature = "cli")]
    assert_eq!(compiled.grammar.input_sha256, source.grammar.input_sha256);

    let name = "Compiled Draw";
    let text = "Draw a card.";
    let original = source.parse(name, text).expect("source reading");
    let parsed = compiled.parse(name, text).expect("compiled reading");
    assert_eq!(parsed.readings, original.readings);
    assert_eq!(
        compiled
            .parse(name, "Draw two cards.")
            .expect("edited reading")
            .readings,
        source
            .parse(name, "Draw two cards.")
            .expect("source edited reading")
            .readings,
    );
    for reading in &original.readings {
        let trail = source
            .trail_of(name, reading, text)
            .expect("generate spelling trail")
            .expect("source spelling trail");
        assert_eq!(
            compiled
                .trail_of(name, reading, text)
                .expect("replay trail"),
            Some(trail),
        );
        assert_eq!(
            compiled
                .print_keyed(name, reading, &[], &[])
                .expect("verified print"),
            Some(text.to_owned()),
        );
    }

    use crate::engine::{PrintedPowerToughness, empty_card_characteristics};
    let text = "Protection from blue";
    let context = source
        .card_input_context(
            name,
            text,
            &empty_card_characteristics(),
            PrintedPowerToughness::Absent,
        )
        .unwrap();
    let reading = source
        .parse_card_with_source(name, text, &context)
        .unwrap()
        .readings
        .remove(0);
    assert_eq!(
        compiled
            .display_source(name, text, &context, &reading)
            .unwrap(),
        source
            .display_source(name, text, &context, &reading)
            .unwrap()
    );
    assert_eq!(compiled.display_vocabulary(), source.display_vocabulary());
}

#[test]
fn full_table_reloads_to_the_same_bytes_and_refuses_damaged_tables() {
    let table = engine().compile_full().expect("compile full grammar");
    let compiled = Engine::from_compiled(&table).expect("load full table");
    assert!(compiled.compile_full().expect("compile again") == table);
    for cut in (17..table.len())
        .step_by(table.len() / 61)
        .chain([table.len() - 1])
    {
        assert!(
            Engine::from_compiled(&table[..cut]).is_err(),
            "cut at {cut}"
        );
    }
    let mut longer = table.clone();
    longer.push(0);
    assert!(Engine::from_compiled(&longer).is_err());
    let mut other = table.clone();
    other[15] = b'2';
    assert!(Engine::from_compiled(&other).is_err());
}

#[test]
fn slice_tables_read_their_selected_spellings() {
    let source = engine();
    let (name, text) = ("Compiled Draw", "Draw a card.");
    let original = source.parse(name, text).expect("source reading");
    let mut steps = Vec::new();
    for reading in &original.readings {
        steps.extend(
            source
                .trail_of(name, reading, text)
                .expect("generate spelling trail")
                .expect("source spelling trail"),
        );
    }
    let table = source.compile_slice(&steps, &[]).expect("compile slice");
    let slice = Engine::from_compiled(&table).expect("load slice");
    assert!(slice.rule_count() < source.rule_count());
    assert_eq!(
        slice.parse(name, text).expect("slice reading").readings,
        original.readings
    );
}
