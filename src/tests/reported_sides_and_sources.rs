//! Whose side an evasion word reads, the source of a countered ability, the
//! turn a history names, choices that must be made and types that are set.
use super::reported_reader_corrections::{found, read};

#[test]
fn a_blocker_read_as_having_shadow_is_not_an_attacker_read_as_lacking_it() {
    let rule = |words: &str| {
        read(
            "Shade Warden",
            "Creature — Spirit",
            "{W}",
            &format!("This creature can block creatures with shadow {words}."),
        )
    };
    let holder = rule("as though it had shadow");
    let attackers = rule("as though they didn't have shadow");
    assert_eq!(found(&holder, "BlocksAsThoughHas")[0]["evasion"], "Shadow");
    assert!(found(&holder, "BlocksDespite").is_empty());
    assert_eq!(found(&attackers, "BlocksDespite")[0]["evasion"], "Shadow");
    assert!(found(&attackers, "BlocksAsThoughHas").is_empty());
}
