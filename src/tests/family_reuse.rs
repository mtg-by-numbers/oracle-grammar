use super::*;
use oracle_ir_grammar::model::value::{from_value_serde, node};
use std::io::Cursor;

fn case() -> Case {
    from_value_serde(&node!({"name": "Example", "text": "Draw a card.", "default":true})).unwrap()
}

fn identity() -> Identity {
    Identity {
        schema: SCHEMA_VERSION,
        executable: [1; 32],
        grammar: [2; 32],
    }
}

fn prior_result(case: &Case, mode: bool, value: &str) -> Reuse<'static> {
    let key = Sha256::digest(serde_json::to_vec(&(case, mode)).unwrap()).into();
    let mut observation = Observation(Some(Sha256::new()));
    observation.add(value).unwrap();
    let pass = Pass {
        readings: 1,
        observation: observation.finish().unwrap(),
        trace: None,
    };
    Reuse {
        input: Some(identity()),
        previous: Some(Receipt {
            input: identity(),
            core: Vec::new(),
            passes: [(key, pass)].into_iter().collect(),
        }),
        changes: None,
        exact: true,
        shadow: false,
        traces: false,
        record_path: None,
        unavailable: None,
    }
}

#[test]
fn reuse_is_specific_to_assertions_and_effective_mode() {
    let mut case = case();
    let reuse = prior_result(&case, true, "original");
    let reused = reuse.check(&case, true, |_| panic!("unchanged case was checked again"));
    assert_eq!(reused.result, Ok(1));
    assert!(matches!(reused.decision, Decision::Reused));

    let different_mode = reuse.check(&case, false, |_| Ok(2));
    assert_eq!(different_mode.result, Ok(2));
    assert!(matches!(different_mode.decision, Decision::Rerun(_)));

    case.expected = Some(node!([]));
    let different_assertion = reuse.check(&case, true, |_| Err("new failure".into()));
    assert_eq!(different_assertion.result, Err("new failure".into()));
    assert!(matches!(different_assertion.decision, Decision::Rerun(_)));
}

#[test]
fn shadow_reruns_and_detects_a_changed_observation_with_the_same_count() {
    let case = case();
    let mut reuse = prior_result(&case, true, "original");
    reuse.shadow = true;
    let same = reuse.check(&case, true, |observed| {
        observed.add("original")?;
        Ok(1)
    });
    assert!(matches!(same.decision, Decision::Confirmed));
    let changed = reuse.check(&case, true, |observed| {
        observed.add("changed")?;
        Ok(1)
    });
    assert!(matches!(changed.decision, Decision::Contradicted));
    assert!(reuse.finish(&[changed], &[&case]).is_err());
}

#[test]
fn changed_evaluator_cannot_carry_a_pass() {
    let case = case();
    let mut reuse = prior_result(&case, true, "original");
    reuse.unavailable = Some("evaluator or schema changed");
    let changed = reuse.check(&case, true, |_| Ok(2));
    assert_eq!(changed.result, Ok(2));
    assert!(matches!(
        changed.decision,
        Decision::Rerun("evaluator or schema changed")
    ));
}

#[test]
fn receipt_reader_requires_bounded_terminated_records() {
    let mut bytes = Vec::new();
    let mut reader = Cursor::new(vec![b' '; MAX_LINE + 1]);
    assert!(read_entry(&mut reader, &mut bytes).is_err());
    let mut reader = Cursor::new(br#"{"kind":"complete","passed":1}"#);
    assert!(read_entry(&mut reader, &mut bytes).is_err());
    let mut reader = Cursor::new(b"{\"kind\":\"complete\",\"passed\":1}\n");
    assert!(matches!(
        read_entry(&mut reader, &mut bytes),
        Ok(Some(Entry::Complete { passed: 1 }))
    ));
}

#[test]
fn receipt_requires_a_successful_footer_and_no_trailing_data() {
    let path = std::env::temp_dir().join(format!(
        "oracle-family-receipt-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    ));
    let mut recorder = Recorder::create(path.to_str().unwrap(), identity(), String::new()).unwrap();
    let pass = Pass {
        readings: 1,
        observation: [3; 32],
        trace: None,
    };
    recorder
        .write(&Entry::Passed { key: [4; 32], pass })
        .unwrap();
    recorder.stream.flush().unwrap();
    assert!(Receipt::load(path.to_str().unwrap()).is_err());
    recorder.write(&Entry::Complete { passed: 1 }).unwrap();
    recorder.stream.flush().unwrap();
    let receipt = Receipt::load(path.to_str().unwrap()).unwrap();
    assert_eq!(receipt.input, identity());
    assert_eq!(receipt.passes[&[4; 32]].readings, 1);
    recorder.write(&Entry::Complete { passed: 1 }).unwrap();
    recorder.stream.flush().unwrap();
    assert!(Receipt::load(path.to_str().unwrap()).is_err());
    drop(recorder);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn reuse_options_allow_cross_grammar_reuse_and_gate_evaluator_trust() {
    let args = |items: &[&str]| items.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
    assert!(Options::from_args(&args(&["--reuse-grammar=old"])).is_err());
    assert!(
        Options::from_args(&args(&[
            "--reuse-results=prev",
            "--verified-same-evaluator"
        ]))
        .is_err()
    );
    let direct_args = args(&["--reuse-results=prev", "--reuse-grammar=old"]);
    let direct =
        Options::from_args(&direct_args).expect("cross-grammar reuse works without shadow mode");
    assert_eq!(direct.previous, Some("prev"));
    assert_eq!(direct.previous_grammar, Some("old"));
    assert!(!direct.shadow);
    assert!(!direct.verified_same_evaluator);
    let verified_args = args(&[
        "--reuse-results=prev",
        "--reuse-grammar=old",
        "--verified-same-evaluator",
    ]);
    let verified = Options::from_args(&verified_args)
        .expect("verified-same-evaluator pairs with --reuse-results and --reuse-grammar");
    assert!(verified.verified_same_evaluator);
}

#[test]
fn cross_grammar_reuse_skips_unaffected_cases_and_carries_renumbered_traces() {
    let temp = std::env::temp_dir().join(format!(
        "oracle-family-cross-reuse-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    ));
    std::fs::create_dir_all(&temp).unwrap();
    let base_card = oracle_ir_grammar::engine::module_source("card")
        .unwrap()
        .replacen(
            "ability ::=",
            "ability ::= reuse_probe_draw | reuse_probe_life |",
            1,
        );
    let old_card = format!(
        "{base_card}\n\
         /* @sem Ability::Spell{{announcement:_{{targets:[]}}, body:_{{instructions:[Effect{{result:7, operation:Draw{{players:One(AbilityController), amount:Constant(1)}}}}]}}}} */\n\
         reuse_probe_draw ::= \"reuseprobedraw\" \".\"\n\
         /* @sem Ability::Spell{{announcement:_{{targets:[]}}, body:_{{instructions:[Effect{{result:7, operation:GainLife{{players:One(AbilityController), amount:Constant(1)}}}}]}}}} */\n\
         reuse_probe_life ::= \"reuseprobelife\" \".\"\n"
    );
    let new_card = old_card.replace(
        "GainLife{players:One(AbilityController), amount:Constant(1)}}",
        "GainLife{players:One(AbilityController), amount:Constant(2)}}",
    );
    assert_ne!(old_card, new_card);

    let old_engine = Engine::load_with(&[("card".into(), old_card)]).unwrap();
    let new_engine = Engine::load_with(&[("card".into(), new_card)]).unwrap();
    let draw_case: Case = from_value_serde(&node!({
        "name": "Example",
        "text": "Reuseprobedraw.",
        "default": true
    }))
    .unwrap();
    let life_case: Case = from_value_serde(&node!({
        "name": "Life",
        "text": "Reuseprobelife.",
        "default": true
    }))
    .unwrap();
    let old_receipt = temp.join("old.jsonl");
    let new_receipt = temp.join("new.jsonl");
    let off = oracle_ir_grammar::parse::RuleSet::default();

    let record_args = [
        format!("--record-results={}", old_receipt.display()),
        "--record-traces".to_string(),
    ];
    let record_opts = Options::from_args(&record_args).unwrap();
    let recorder = Reuse::open(record_opts, &old_engine, None).unwrap();
    let recorded = [
        recorder.check(&draw_case, false, |obs| {
            crate::check(&old_engine, &off, &draw_case, obs)
        }),
        recorder.check(&life_case, false, |obs| {
            crate::check(&old_engine, &off, &life_case, obs)
        }),
    ];
    assert!(recorded.iter().all(|c| c.result == Ok(1)));
    recorder
        .finish(&recorded, &[&draw_case, &life_case])
        .unwrap();

    let reuse_args = [
        format!("--reuse-results={}", old_receipt.display()),
        "--reuse-grammar=synthetic-old".to_string(),
        format!("--record-results={}", new_receipt.display()),
        "--record-traces".to_string(),
    ];
    let reuse_opts = Options::from_args(&reuse_args).unwrap();
    let reuse = Reuse::open(reuse_opts, &new_engine, Some(&old_engine)).unwrap();
    let reused_draw = reuse.check(&draw_case, false, |_| {
        panic!("unaffected draw case was re-checked")
    });
    assert_eq!(reused_draw.result, Ok(1));
    assert!(matches!(reused_draw.decision, Decision::Reused));
    let rerun_life = reuse.check(&life_case, false, |obs| {
        crate::check(&new_engine, &off, &life_case, obs)
    });
    assert_eq!(rerun_life.result, Ok(1));
    assert!(matches!(rerun_life.decision, Decision::Rerun(_)));
    reuse
        .finish(&[reused_draw, rerun_life], &[&draw_case, &life_case])
        .unwrap();

    let carried = Receipt::load(new_receipt.to_str().unwrap()).unwrap();
    assert_eq!(carried.passes.len(), 2);
    assert!(carried.passes.values().all(|pass| pass.trace.is_some()));

    // A different executable hash blocks reuse unless --verified-same-evaluator is given,
    // and a schema change always blocks reuse even when --verified-same-evaluator is set.
    let mut bad_exe = Receipt::load(old_receipt.to_str().unwrap()).unwrap();
    bad_exe.input.executable = [9; 32];
    let bad_exe_path = temp.join("bad-exe.jsonl");
    write_receipt(&bad_exe_path, &bad_exe);
    let blocked_args = [
        format!("--reuse-results={}", bad_exe_path.display()),
        "--reuse-grammar=synthetic-old".to_string(),
    ];
    let blocked = Reuse::open(
        Options::from_args(&blocked_args).unwrap(),
        &new_engine,
        Some(&old_engine),
    )
    .unwrap();
    assert_eq!(blocked.unavailable, Some("evaluator or schema changed"));
    let checked = blocked.check(&draw_case, false, |_| Ok(1));
    assert!(matches!(
        checked.decision,
        Decision::Rerun("evaluator or schema changed")
    ));

    let trusted_args = [
        format!("--reuse-results={}", bad_exe_path.display()),
        "--reuse-grammar=synthetic-old".to_string(),
        "--verified-same-evaluator".to_string(),
    ];
    let trusted = Reuse::open(
        Options::from_args(&trusted_args).unwrap(),
        &new_engine,
        Some(&old_engine),
    )
    .unwrap();
    assert_eq!(trusted.unavailable, None);
    let reused = trusted.check(&draw_case, false, |_| {
        panic!("verified-same-evaluator should reuse unaffected case")
    });
    assert!(matches!(reused.decision, Decision::Reused));

    let mut bad_schema = bad_exe;
    bad_schema.input.schema = SCHEMA_VERSION.wrapping_add(1);
    let bad_schema_path = temp.join("bad-schema.jsonl");
    write_receipt(&bad_schema_path, &bad_schema);
    let schema_args = [
        format!("--reuse-results={}", bad_schema_path.display()),
        "--reuse-grammar=synthetic-old".to_string(),
        "--verified-same-evaluator".to_string(),
    ];
    let schema_blocked = Reuse::open(
        Options::from_args(&schema_args).unwrap(),
        &new_engine,
        Some(&old_engine),
    )
    .unwrap();
    assert_eq!(
        schema_blocked.unavailable,
        Some("evaluator or schema changed")
    );
    let schema_checked = schema_blocked.check(&draw_case, false, |_| Ok(1));
    assert!(matches!(
        schema_checked.decision,
        Decision::Rerun("evaluator or schema changed")
    ));

    std::fs::remove_dir_all(temp).unwrap();
}

fn write_receipt(path: &std::path::Path, receipt: &Receipt) {
    let mut recorder = Recorder::create(
        path.to_str().unwrap(),
        Identity {
            schema: receipt.input.schema,
            executable: receipt.input.executable,
            grammar: receipt.input.grammar,
        },
        pack_ids(&receipt.core),
    )
    .unwrap();
    for (&key, pass) in &receipt.passes {
        recorder
            .write(&Entry::Passed {
                key,
                pass: Pass {
                    readings: pass.readings,
                    observation: pass.observation,
                    trace: pass.trace.clone(),
                },
            })
            .unwrap();
    }
    recorder
        .write(&Entry::Complete {
            passed: receipt.passes.len(),
        })
        .unwrap();
    recorder.stream.flush().unwrap();
}
