use super::*;
use rustc_hash::FxHashSet;

const NAMES: &str = "# Other cards.\n@list names\n@prefix name_\n@sem String::$text\n\n";

fn expanded(tables: &[&str], known: &[&str]) -> Result<Expansion, String> {
    let modules: Vec<(String, &str)> = (0..)
        .zip(tables)
        .map(|(at, text)| (format!("lexicon/{at}"), *text))
        .collect();
    let tables = super::tables(modules.iter().map(|(name, text)| (name.as_str(), *text)))?;
    let ir = Schema::of_ir()?;
    let cards = Schema::source_vocabulary()?;
    let known: FxHashSet<String> = known.iter().map(|word| word.to_string()).collect();
    expand(&tables, &[&ir, &cards], known)
}

/// Each rule as its name and its spellings.
fn spelled(expansion: &Expansion) -> Vec<(String, Vec<String>)> {
    let text = |alt: &Vec<Element>| match &alt[0].kind {
        Kind::Term { literal, .. } => literal.clone(),
        _ => panic!("a table entry is spelled in words"),
    };
    let rule = |(rule, _): &Declared| (rule.name.clone(), rule.alts.iter().map(text).collect());
    expansion.rules.iter().map(rule).collect()
}

fn one(name: &str, text: &str) -> (String, Vec<String>) {
    (name.into(), vec![text.into()])
}

#[test]
fn a_line_becomes_a_rule_whatever_order_it_is_added_in() {
    let first = format!("{NAMES}Urza's Mine\nMind Stone\n");
    let second = format!("{NAMES}Mind Stone\n# A comment.\nUrza's Mine\n");
    let want = vec![
        one("name_mind_stone", "Mind Stone"),
        one("name_urzas_mine", "Urza's Mine"),
    ];
    for table in [first, second] {
        let found = expanded(&[&table], &[]).unwrap();
        assert_eq!(spelled(&found), want);
        assert_eq!(found.lists["names"].len(), 2);
    }
}

#[test]
fn a_capital_after_a_comma_folds_only_when_a_rule_knows_the_word() {
    let table = format!("{NAMES}Ajani, Valiant Protector\n");
    let found = expanded(&[&table], &["valiant"]).unwrap();
    assert_eq!(
        spelled(&found),
        [one(
            "name_ajani_valiant_protector",
            "Ajani, \u{2191}valiant Protector"
        )]
    );
    let ability = "@initial folded\n@list words\n@prefix label_\n@sem ()\nValiant\n";
    let found = expanded(&[&table, ability], &[]).unwrap();
    assert_eq!(spelled(&found)[0].1, ["Ajani, \u{2191}valiant Protector"]);
    let found = expanded(&[&table], &["protector"]).unwrap();
    assert_eq!(
        spelled(&found),
        [one(
            "name_ajani_valiant_protector",
            "Ajani, Valiant Protector"
        )]
    );
}

#[test]
fn headings_fold_their_first_letter_as_a_sentence_start_does() {
    let heading = |initial: &str| {
        let table = format!("@initial {initial}\n{NAMES}Acid Breath\n");
        spelled(&expanded(&[&table], &[]).unwrap()).remove(0).1
    };
    assert_eq!(heading("printed"), ["Acid Breath"]);
    assert_eq!(heading("folded"), ["acid Breath"]);
    assert_eq!(heading("either"), ["Acid Breath", "acid Breath"]);
}

#[test]
fn spellings_that_share_a_rule_name_are_both_kept() {
    let found = expanded(&[&format!("{NAMES}Throw ...\nThrow\n")], &[]).unwrap();
    assert_eq!(
        spelled(&found),
        [one("name_throw", "Throw"), one("name_throw_2", "Throw ...")]
    );
}

#[test]
fn a_mistake_names_its_file_and_line() {
    let wrong = |lines: &str| expanded(&[&format!("{NAMES}{lines}")], &[]).err().unwrap();
    assert_eq!(
        wrong("Mind Stone\nMind Stone\n"),
        "lexicon/0 line 7: \"Mind Stone\" is already on line 6"
    );
    assert_eq!(
        wrong("\"Mox\"\n"),
        "lexicon/0 line 6: \"\\\"Mox\\\"\" is not a spelling"
    );
    assert_eq!(
        wrong("Elf -> Elves\n"),
        "lexicon/0 line 6: only an @each table takes `=`, `|` or `->`"
    );
    assert_eq!(
        wrong("@sems x\n"),
        "lexicon/0 line 6: unknown directive @sems"
    );
    let odd = "@each CounterName\n@list c\n@prefix c_\n@sem CounterKind::Named($member)\nWidget\n";
    assert_eq!(
        expanded(&[odd], &[]).err().unwrap(),
        "lexicon/0 line 5: the model's CounterName has no \"Widget\"; add it there first"
    );
}

#[test]
fn a_new_subtype_needs_a_line_only_when_it_is_irregular() {
    let table = "@each SubType\n@list subtype\n@prefix st_\n\
                 @sem ObjectFilter::Subtype($member)\nElf -> Elves\nCity in a Bottle\n";
    let found = expanded(&[table], &[]).unwrap();
    let rules = spelled(&found);
    for (name, text) in [
        ("st_elf", "Elf"),
        ("st_elf_pl", "Elves"),
        ("st_elf_non", "non-Elf"),
        ("st_faerie_pl", "Faeries"),
        ("st_ally_pl", "Allies"),
        ("st_cityinabottle", "City in a Bottle"),
    ] {
        assert!(rules.contains(&one(name, text)), "{name} is not {text}");
    }
    assert!(!rules.iter().any(|(name, _)| name == "st_cityinabottle_non"));
    assert!(found.lists["creature_type_plural_word"].len() > 300);
}

#[test]
fn a_type_can_have_a_second_spelling_and_a_second_plural() {
    let table = "@each SubType\n@list subtype\n@prefix st_\n@sem ObjectFilter::Subtype($member)\n\
                 Assembly-Worker | Assembly Worker\nDjinn -> Djinn | Djinns\n";
    let found = expanded(&[table], &[]).unwrap();
    let rules = spelled(&found);
    let both = |name: &str, texts: [&str; 2]| (name.to_string(), texts.map(String::from).to_vec());
    for rule in [
        both("st_assemblyworker", ["Assembly-Worker", "Assembly Worker"]),
        both(
            "st_assemblyworker_pl",
            ["Assembly-Workers", "Assembly Workers"],
        ),
        one("st_assemblyworker_non", "non-Assembly-Worker"),
        one("st_djinn", "Djinn"),
        one("st_djinn_pl", "Djinns"),
    ] {
        assert!(rules.contains(&rule), "no {rule:?}");
    }
}
