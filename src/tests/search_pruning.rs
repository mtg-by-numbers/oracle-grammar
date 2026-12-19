use crate::{
    grammar,
    heads::Values,
    model::{ir_schema::Schema, value::node},
    parse::{Limits, Parser, RuleSet, Search},
    print_trace,
    render::memo::remember_rejections,
    tokens::{self, Names},
};
use std::cell::Cell;

#[test]
fn precomputed_inverse_parents_preserve_choices_and_dependencies() {
    let grammar = &crate::test_support::engine().grammar;
    let dynamic = crate::heads::Net::with_inverses(&grammar.rules, |id| grammar.inverse(id), None);
    for value in [
        node!([]),
        node!([{"kind":"Effect","args":{"operation":{"kind":"Draw"}}}]),
        node!({"kind":"AllOf","args":[{"kind":"CardType","args":"Land"}]}),
        node!({"kind":"Source"}),
        node!(4),
    ] {
        let lookup = |net| print_trace::record(|| Values::default().id(net, &value).1);
        let (before, old_trace) = lookup(&dynamic);
        let (after, new_trace) = lookup(&grammar.net);
        assert_eq!(before.fits, after.fits);
        assert!(old_trace.rules == new_trace.rules);
        for (id, rule) in (0u32..).zip(&grammar.rules) {
            assert_eq!(
                dynamic.reaches(&before, id),
                grammar.net.reaches(&after, id),
                "{}",
                rule.name
            );
            assert_eq!(
                dynamic.alternatives(&before, id),
                grammar.net.alternatives(&after, id),
                "{}",
                rule.name
            );
        }
    }
}

#[test]
fn required_tokens_keep_both_meanings_and_restore_the_failure_frontier() {
    let grammar = grammar::load(
        include_str!("../../grammar/lexical.ebnf"),
        &[(
            "test",
            r#"
root ::= first | second | missing
/* @sem Expr::Constant(1) */
first ::= "draw" "a" "card" "."
/* @sem Expr::Constant(2) */
second ::= "draw" "a" "card" "."
/* @sem Expr::Constant(3) */
missing ::= "draw" "a" "blue" "card" "."
"#,
        )],
        &Schema::of_ir().unwrap(),
    )
    .unwrap();
    let root = grammar.names["root"];
    let run = |text: &str, search, limits, off: &RuleSet| {
        let tokens = tokens::tokenize(text, &Names::of("Test"), &grammar.vocabulary).unwrap();
        let mut p = Parser::new(&grammar, &tokens, limits).without(off);
        let result = p.recognize(root, search);
        (result, p.furthest, p.counters.steps)
    };
    let limits = Limits::default();
    let on = RuleSet::default();
    let ordinary = run("Draw a card.", Search::Exhaustive, limits, &on);
    let pruned = run("Draw a card.", Search::Read, limits, &on);
    assert_eq!(ordinary.0, pruned.0);
    assert_eq!(pruned.0.unwrap().len(), 2);
    assert!(pruned.2 < ordinary.2);
    let off = RuleSet::from_iter([grammar.names["second"]]);
    let one = run("Draw a card.", Search::Read, limits, &off);
    assert_eq!(one.0.unwrap().len(), 1);
    let ordinary = run("Draw a", Search::Exhaustive, limits, &on);
    let fast = run("Draw a", Search::Verify, limits, &on);
    let public = run("Draw a", Search::Read, limits, &on);
    assert!(public.0.unwrap().is_empty());
    assert_eq!(public.1, ordinary.1);
    assert_eq!(public.1, 2);
    assert!(fast.1 < public.1);
    assert_eq!(public.2, ordinary.2 + fast.2);
    let short = Limits {
        steps: public.2 - 1,
        ..limits
    };
    assert_eq!(
        run("Draw a", Search::Read, short, &on).0.unwrap_err(),
        "step limit"
    );
}

#[test]
fn list_pruning_preserves_trace_dependencies_and_unguided_lookups() {
    let engine = crate::test_support::engine();
    let grammar = &engine.grammar;
    let value = node!([{"kind":"Effect","args":{"operation":{"kind":"Draw"}}}]);
    let mut ids = Values::default();
    let ((_, plain), plain_trace) = print_trace::record(|| ids.id(&grammar.net, &value));
    let ((_, guided), guided_trace) = print_trace::record(|| ids.guided_id(grammar, &value));
    let differences: Vec<_> = plain_trace
        .rules
        .symmetric_difference(&guided_trace.rules)
        .map(|id| &grammar.rules[*id as usize].name)
        .collect();
    assert!(differences.is_empty(), "{differences:?}");
    assert_eq!(plain.fits, guided.fits);
    let mut skipped = 0;
    for &rule in &plain.fits {
        if !grammar.net.reaches(&guided, rule) {
            assert!(grammar.net.reaches(&plain, rule));
            assert!(grammar.print_unify_guided(rule, &value, true).is_empty());
            assert!(grammar.print_unify_guided(rule, &value, false).is_empty());
            skipped += 1;
        }
    }
    assert!(skipped > 0);
    // Reverse lookup order, including thread-local cache hits.
    let mut other = Values::default();
    let (_, again) = other.guided_id(grammar, &value);
    let (_, original) = other.id(&grammar.net, &value);
    for &rule in &plain.fits {
        assert_eq!(
            grammar.net.reaches(&guided, rule),
            grammar.net.reaches(&again, rule)
        );
        assert!(grammar.net.reaches(&original, rule));
    }
}

#[test]
fn rejection_memory_is_bounded_and_request_local() {
    let calls = Cell::new(0);
    let check = |text: &str| {
        calls.set(calls.get() + 1);
        text == "pass"
    };
    let mut verify = remember_rejections(check);
    assert!(!verify("rejected"));
    assert!(!verify("rejected"));
    assert_eq!(calls.get(), 1);
    assert!(verify("pass"));
    assert!(verify("pass"));
    assert_eq!(calls.get(), 3);
    let long = "x".repeat(512 * 1024);
    assert!(!verify(&long));
    assert!(!verify(&long));
    assert_eq!(calls.get(), 5);
    for i in 0..1024 {
        assert!(!verify(&i.to_string()));
    }
    let before = calls.get();
    assert!(!verify("1023"));
    assert!(!verify("rejected"));
    assert_eq!(calls.get(), before + 1);
    let mut another = remember_rejections(|_| true);
    assert!(another("rejected"));
}
