use crate::{grammar, model::ir_schema::Schema, tokens::Token};

/// A rule with one alternative answers from its rule's first tokens: shared with a
/// wrapped rule, held as a bitset once the set is large, open classes still admit, and
/// an alternative that can derive nothing starts anywhere.
#[test]
fn single_alternative_rules_start_where_their_rule_starts() {
    let words: Vec<String> = (0..20).map(|i| format!("word{i}")).collect();
    let many: Vec<String> = words
        .iter()
        .map(|word| format!("/* @sem Expr::Constant(1) */\nmany_{word} ::= \"{word}\" \".\""))
        .collect();
    let choices: Vec<String> = words.iter().map(|word| format!("many_{word}")).collect();
    let source = format!(
        r#"
root ::= wrapper | wide | counted | optional
wrapper ::= inner
/* @sem Expr::Constant(1) */
inner ::= "draw" "a" "card" "." | "gain" "life" "."
wide ::= wide_inner
wide_inner ::= {}
{}
/* @sem Expr::Constant(2) */
counted ::= NUMBER "life" "."
/* @sem Expr::Constant(3) */
optional ::= article? "end" "."
/* @sem Expr::Constant(4) */
article ::= "the"
maybe ::= article?
"#,
        choices.join(" | "),
        many.join("\n"),
    );
    let grammar = grammar::load(
        include_str!("../../grammar/lexical.ebnf"),
        &[("test", &source)],
        &Schema::of_ir().unwrap(),
    )
    .unwrap();
    let starts = |rule: &str, token: Option<Token>| {
        let look = grammar.starts.look(token.as_ref());
        grammar
            .starts
            .candidates(grammar.names[rule], look)
            .to_vec()
    };
    let at = |rule: &str, word: &str| starts(rule, Some(Token::Word(word.into())));
    assert_eq!(at("wrapper", "draw"), [0]);
    assert_eq!(at("wrapper", "gain"), [0]);
    assert_eq!(at("wrapper", "the"), Vec::<u32>::new());
    assert_eq!(starts("wrapper", None), Vec::<u32>::new());
    for word in &words {
        assert_eq!(at("wide", word), [0], "{word}");
    }
    assert_eq!(at("wide", "draw"), Vec::<u32>::new());
    assert_eq!(starts("counted", Some(Token::Number(3))), [0]);
    assert_eq!(at("counted", "life"), Vec::<u32>::new());
    assert_eq!(at("optional", "the"), [0]);
    assert_eq!(at("optional", "end"), [0]);
    assert_eq!(at("optional", "draw"), Vec::<u32>::new());
    assert_eq!(at("maybe", "draw"), [0]);
    assert_eq!(starts("maybe", None), [0]);
    assert_eq!(at("root", "draw"), [0]);
    assert_eq!(at("root", "word7"), [1]);
    assert_eq!(starts("root", Some(Token::Number(3))), [2]);
}
