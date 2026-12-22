//! Case-level receipts for identical inputs and traced cross-grammar reuse.
use super::{Case, MAX_TOTAL_CASES};
use oracle_ir_grammar::corpus;
use oracle_ir_grammar::engine::Engine;
use oracle_ir_grammar::model::ir::SCHEMA_VERSION;
use oracle_ir_grammar::print_reuse::pack::{core_ids, pack_ids, unpack_ids};
use oracle_ir_grammar::print_reuse::{Changes, Packed, Saved};
use oracle_ir_grammar::print_trace;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::Path;

const FORMAT: u32 = 2;
const MAX_LINE: usize = 1024 * 1024;
const MAX_RECEIPT: u64 = 2 * 1024 * 1024 * 1024;

type Hash = [u8; 32];

#[derive(Default)]
pub(super) struct Observation(Option<Sha256>);

impl Observation {
    pub(super) fn add(&mut self, value: &(impl Serialize + ?Sized)) -> Result<(), String> {
        if let Some(digest) = &mut self.0 {
            digest.update(serde_json::to_vec(value).map_err(|error| error.to_string())?);
            digest.update(b"\n");
        }
        Ok(())
    }

    fn finish(self) -> Option<Hash> {
        self.0.map(|digest| digest.finalize().into())
    }
}

#[derive(Default)]
pub(super) struct Options<'a> {
    pub previous: Option<&'a str>,
    pub previous_grammar: Option<&'a str>,
    pub record: Option<&'a str>,
    traces: bool,
    shadow: bool,
    verified_same_evaluator: bool,
}

impl<'a> Options<'a> {
    pub(super) fn from_args(args: &'a [String]) -> Result<Self, String> {
        let mut options = Self::default();
        for arg in args {
            if let Some(path) = arg.strip_prefix("--reuse-results=") {
                set_path(&mut options.previous, path)?;
            } else if let Some(path) = arg.strip_prefix("--reuse-grammar=") {
                set_path(&mut options.previous_grammar, path)?;
            } else if let Some(path) = arg.strip_prefix("--record-results=") {
                set_path(&mut options.record, path)?;
            } else if arg == "--record-traces" {
                options.traces = true;
            } else if arg == "--shadow-reuse" {
                options.shadow = true;
            } else if arg == "--verified-same-evaluator" {
                options.verified_same_evaluator = true;
            }
        }
        if options.traces && options.record.is_none() {
            return Err("--record-traces requires --record-results".into());
        }
        if (options.shadow || options.previous_grammar.is_some()) && options.previous.is_none() {
            return Err("--shadow-reuse and --reuse-grammar require --reuse-results".into());
        }
        if options.verified_same_evaluator && options.previous_grammar.is_none() {
            return Err(
                "--verified-same-evaluator requires --reuse-results and --reuse-grammar".into(),
            );
        }
        Ok(options)
    }
}

fn set_path<'a>(slot: &mut Option<&'a str>, path: &'a str) -> Result<(), String> {
    if path.is_empty() || slot.replace(path).is_some() {
        return Err("receipt options each require one nonempty path".into());
    }
    Ok(())
}

pub(super) fn accepts(arg: &str) -> bool {
    matches!(
        arg,
        "--record-traces" | "--shadow-reuse" | "--verified-same-evaluator"
    ) || ["--reuse-results=", "--reuse-grammar=", "--record-results="]
        .iter()
        .any(|prefix| arg.starts_with(prefix))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    schema: u32,
    executable: Hash,
    grammar: Hash,
}

impl Identity {
    fn of(engine: &Engine) -> Result<Self, String> {
        #[cfg(target_os = "linux")]
        let executable = File::open("/proc/self/exe");
        #[cfg(not(target_os = "linux"))]
        let executable = std::env::current_exe().and_then(File::open);
        let mut executable = executable.map_err(|error| error.to_string())?;
        let mut hash = Sha256::new();
        std::io::copy(&mut executable, &mut hash).map_err(|error| error.to_string())?;
        Ok(Self {
            schema: SCHEMA_VERSION,
            executable: hash.finalize().into(),
            grammar: engine
                .grammar
                .input_sha256
                .ok_or("missing grammar identity")?,
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pass {
    readings: usize,
    observation: Hash,
    trace: Option<Packed>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Entry {
    Header {
        format: u32,
        input: Identity,
        #[serde(default)]
        core: Option<String>,
    },
    Passed {
        key: Hash,
        pass: Pass,
    },
    Complete {
        passed: usize,
    },
}

struct Receipt {
    input: Identity,
    core: Vec<u32>,
    passes: FxHashMap<Hash, Pass>,
}

impl Receipt {
    fn load(path: &str) -> Result<Self, String> {
        let file = File::open(path).map_err(|error| format!("{path}: {error}"))?;
        if !file
            .metadata()
            .map_err(|error| error.to_string())?
            .is_file()
        {
            return Err("family receipt must be a regular file".into());
        }
        let mut reader = BufReader::new(file).take(MAX_RECEIPT + 1);
        let mut line = Vec::new();
        let Some(Entry::Header {
            format: FORMAT,
            input,
            core: Some(core),
        }) = read_entry(&mut reader, &mut line)?
        else {
            return Err("unrecognized family receipt header".into());
        };
        let core = unpack_ids(&core)?;
        let mut passes: FxHashMap<Hash, Pass> = FxHashMap::default();
        for index in 0..=MAX_TOTAL_CASES {
            match read_entry(&mut reader, &mut line)? {
                Some(Entry::Passed { key, pass }) if index < MAX_TOTAL_CASES => {
                    if let Some(before) = passes.get(&key)
                        && (before.observation != pass.observation
                            || before.readings != pass.readings)
                    {
                        return Err("conflicting passes for one family case".into());
                    }
                    passes.insert(key, pass);
                }
                Some(Entry::Complete { passed }) if passed == index && index > 0 => {
                    if reader.limit() == 0
                        || !reader.fill_buf().map_err(|e| e.to_string())?.is_empty()
                    {
                        return Err("trailing data or byte limit in family receipt".into());
                    }
                    return Ok(Self {
                        input,
                        core,
                        passes,
                    });
                }
                _ => return Err("incomplete or invalid family receipt".into()),
            }
        }
        Err("family receipt exceeds case limit".into())
    }
}

fn read_entry(reader: &mut impl BufRead, line: &mut Vec<u8>) -> Result<Option<Entry>, String> {
    line.clear();
    let len = reader
        .take(MAX_LINE as u64 + 1)
        .read_until(b'\n', line)
        .map_err(|error| error.to_string())?;
    if len == 0 {
        return Ok(None);
    }
    if len > MAX_LINE || line.last() != Some(&b'\n') {
        return Err("family receipt line is oversized or incomplete".into());
    }
    serde_json::from_slice(line)
        .map(Some)
        .map_err(|error| error.to_string())
}

struct Recorder {
    stream: BufWriter<File>,
    bytes: u64,
}

impl Recorder {
    fn create(path: &str, input: Identity, core: String) -> Result<Self, String> {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| format!("{path}: {error}"))?;
        let mut recorder = Self {
            stream: BufWriter::new(file),
            bytes: 0,
        };
        recorder.write(&Entry::Header {
            format: FORMAT,
            input,
            core: Some(core),
        })?;
        Ok(recorder)
    }

    fn write(&mut self, entry: &Entry) -> Result<(), String> {
        let data = serde_json::to_vec(entry).map_err(|error| error.to_string())?;
        self.bytes += data.len() as u64 + 1;
        if data.len() + 1 > MAX_LINE || self.bytes > MAX_RECEIPT {
            return Err("family receipt exceeds byte limit".into());
        }
        self.stream
            .write_all(&data)
            .and_then(|()| self.stream.write_all(b"\n"))
            .map_err(|error| error.to_string())
    }
}

#[derive(Debug, Clone, Copy)]
enum Decision {
    Fresh,
    Rerun(&'static str),
    Reused,
    Confirmed,
    Contradicted,
}

pub(super) struct Checked {
    pub result: Result<usize, String>,
    decision: Decision,
    recorded: Option<(Hash, Pass)>,
}

pub(super) struct Reuse<'a> {
    input: Option<Identity>,
    previous: Option<Receipt>,
    changes: Option<Changes<'a>>,
    exact: bool,
    shadow: bool,
    traces: bool,
    record_path: Option<String>,
    unavailable: Option<&'static str>,
}

impl<'a> Reuse<'a> {
    pub(super) fn open(
        options: Options<'_>,
        engine: &'a Engine,
        old: Option<&'a Engine>,
    ) -> Result<Self, String> {
        if let Some(path) = options.record
            && Path::new(path).exists()
        {
            return Err(format!("{path}: receipt path already exists"));
        }
        let input = (options.record.is_some() || options.previous.is_some())
            .then(|| Identity::of(engine))
            .transpose()?;
        let previous = options.previous.map(Receipt::load).transpose()?;
        let mut unavailable = None;
        let mut exact = false;
        let mut changes = None;
        if let (Some(input), Some(previous)) = (&input, &previous) {
            if old.is_some_and(|old| old.grammar.input_sha256 != Some(previous.input.grammar)) {
                return Err("--reuse-grammar differs from the receipt".into());
            }
            let same_schema = previous.input.schema == input.schema;
            let same_evaluator = previous.input.executable == input.executable
                || (options.verified_same_evaluator && old.is_some());
            let same_grammar = previous.input.grammar == input.grammar;
            exact = same_schema && same_evaluator && same_grammar;
            if !same_schema || !same_evaluator {
                unavailable = Some("evaluator or schema changed");
            } else if !same_grammar && old.is_none() {
                unavailable = Some("grammar changed");
            }
            // Cross-grammar reuse proves unaffected passes through the grammar screen.
            // In shadow mode every case still runs even across evaluator/schema changes.
            if let Some(old) = old
                && !same_grammar
            {
                changes = Some(Changes::between(
                    &old.grammar,
                    &engine.grammar,
                    engine.limits,
                ));
            }
        }
        Ok(Self {
            input,
            previous,
            changes,
            exact,
            shadow: options.shadow,
            traces: options.traces,
            record_path: options.record.map(str::to_string),
            unavailable,
        })
    }

    pub(super) fn check(
        &self,
        case: &Case,
        mode: bool,
        run: impl FnOnce(&mut Observation) -> Result<usize, String>,
    ) -> Checked {
        let Some(key) = (self.previous.is_some() || self.record_path.is_some())
            .then(|| serde_json::to_vec(&(case, mode)).map(|data| Sha256::digest(&data).into()))
        else {
            return Checked {
                result: run(&mut Observation::default()),
                decision: Decision::Fresh,
                recorded: None,
            };
        };
        match key {
            Ok(key) => self.check_key(key, run),
            Err(error) => Checked {
                result: Err(error.to_string()),
                decision: Decision::Fresh,
                recorded: None,
            },
        }
    }

    fn can_reuse(&self) -> bool {
        self.previous.is_some() && !self.shadow && self.unavailable.is_none()
    }

    fn reusable_pass(&self, pass: &Pass, old_core: &[u32]) -> Result<Pass, &'static str> {
        if self.exact {
            let trace = if self.traces {
                let packed = pass.trace.as_ref().ok_or("missing trace")?;
                let raw = packed.toggle_rules(old_core).map_err(|_| "corrupt trace")?;
                Some(raw)
            } else {
                None
            };
            return Ok(Pass {
                readings: pass.readings,
                observation: pass.observation,
                trace,
            });
        }
        let packed = pass.trace.as_ref().ok_or("missing trace")?;
        let saved = packed.to_saved(old_core).map_err(|_| "corrupt trace")?;
        let changes = self.changes.as_ref().ok_or("grammar changed")?;
        if let Some(why) = changes.verdict(&saved) {
            return Err(why);
        }
        let trace = if self.traces {
            let rules = changes
                .renumber_rules(&saved.rules)
                .ok_or("corrupt trace")?;
            let carried = packed.with_rules(&rules);
            if carried.encoded_len() > MAX_LINE / 2 {
                return Err("trace size limit");
            }
            Some(carried)
        } else {
            None
        };
        Ok(Pass {
            readings: pass.readings,
            observation: pass.observation,
            trace,
        })
    }

    fn check_key(
        &self,
        key: Hash,
        run: impl FnOnce(&mut Observation) -> Result<usize, String>,
    ) -> Checked {
        let old_core = self
            .previous
            .as_ref()
            .map_or(&[][..], |receipt| receipt.core.as_slice());
        let previous = self
            .previous
            .as_ref()
            .and_then(|receipt| receipt.passes.get(&key));
        let verdict = if self.can_reuse() {
            match previous
                .ok_or("new or edited case")
                .and_then(|pass| self.reusable_pass(pass, old_core))
            {
                Ok(carried) => {
                    let readings = carried.readings;
                    let recorded = self.record_path.is_some().then_some((key, carried));
                    return Checked {
                        result: Ok(readings),
                        decision: Decision::Reused,
                        recorded,
                    };
                }
                Err(reason) => Err(reason),
            }
        } else {
            self.verdict(previous, old_core)
        };
        let observe = self.record_path.is_some() || verdict.is_ok();
        let mut observation = Observation(observe.then(Sha256::new));
        let (result, trace) = if self.traces {
            let (result, trace) = print_trace::record(|| run(&mut observation));
            let packed = result_trace(trace)
                .map(|saved| Packed::from_saved(&saved))
                .filter(|packed| packed.encoded_len() <= MAX_LINE / 2);
            (result, packed)
        } else {
            (run(&mut observation), None)
        };
        let observation = observation.finish();
        let decision = match (verdict, previous) {
            (Ok(()), Some(pass))
                if result.as_ref().ok() == Some(&pass.readings)
                    && observation == Some(pass.observation) =>
            {
                Decision::Confirmed
            }
            (Ok(()), _) => Decision::Contradicted,
            (Err(reason), _) if self.previous.is_some() => Decision::Rerun(reason),
            _ => Decision::Fresh,
        };
        let recorded = match (&result, observation) {
            (Ok(readings), Some(observation)) if self.record_path.is_some() => Some((
                key,
                Pass {
                    readings: *readings,
                    observation,
                    trace,
                },
            )),
            _ => None,
        };
        Checked {
            result,
            decision,
            recorded,
        }
    }

    fn verdict(&self, pass: Option<&Pass>, old_core: &[u32]) -> Result<(), &'static str> {
        if let Some(reason) = self.unavailable
            && (!self.shadow || self.changes.is_none())
        {
            return Err(reason);
        }
        let pass = pass.ok_or("new or edited case")?;
        if self.exact {
            return Ok(());
        }
        let packed = pass.trace.as_ref().ok_or("missing trace")?;
        let saved = packed.to_saved(old_core).map_err(|_| "corrupt trace")?;
        let changes = self.changes.as_ref().ok_or("grammar changed")?;
        changes.verdict(&saved).map_or(Ok(()), Err)
    }

    pub(super) fn finish(&self, checked: &[Checked], cases: &[&Case]) -> Result<(), String> {
        let mut reused = 0;
        let mut confirmed = 0;
        let mut contradicted = Vec::new();
        let mut rerun = BTreeMap::<&str, usize>::new();
        for (result, case) in checked.iter().zip(cases) {
            match result.decision {
                Decision::Reused => reused += 1,
                Decision::Confirmed => confirmed += 1,
                Decision::Contradicted => contradicted.push(&case.name),
                Decision::Rerun(reason) => *rerun.entry(reason).or_default() += 1,
                Decision::Fresh => {}
            }
        }
        if self.previous.is_some() {
            eprintln!(
                "{}",
                oracle_ir_grammar::model::value::node!({
                    "family_reuse": {
                        "reused": reused, "shadow_confirmed": confirmed, "shadow_contradicted": contradicted,
                        "rerun": rerun, "checked": checked.len() - reused,
                        "reuse_blocked": self.unavailable,
                    }
                })
            );
        }
        if checked.iter().all(|row| row.result.is_ok())
            && contradicted.is_empty()
            && let (Some(path), Some(input)) = (&self.record_path, &self.input)
        {
            write_records(path, input.clone(), checked)?;
        }
        if contradicted.is_empty() {
            Ok(())
        } else {
            Err("family shadow reuse contradicted by fresh checks".into())
        }
    }
}

fn write_records(path: &str, input: Identity, checked: &[Checked]) -> Result<(), String> {
    let records: Vec<&(Hash, Pass)> = checked
        .iter()
        .filter_map(|row| row.recorded.as_ref())
        .collect();
    let traced = records
        .iter()
        .filter(|(_, pass)| pass.trace.is_some())
        .count();
    let core = core_ids(
        records
            .iter()
            .filter_map(|(_, pass)| pass.trace.as_ref().map(|trace| trace.rules.as_str())),
        traced,
    )?;
    let prepared: Vec<Result<(Hash, Pass), String>> = corpus::parallel(&records, |(key, pass)| {
        let trace = pass
            .trace
            .as_ref()
            .map(|trace| trace.toggle_rules(&core))
            .transpose()?;
        Ok((
            *key,
            Pass {
                readings: pass.readings,
                observation: pass.observation,
                trace,
            },
        ))
    })?;
    let mut recorder = Recorder::create(path, input, pack_ids(&core))?;
    for entry in prepared {
        let (key, pass) = entry?;
        recorder.write(&Entry::Passed { key, pass })?;
    }
    recorder.write(&Entry::Complete {
        passed: records.len(),
    })?;
    recorder.stream.flush().map_err(|error| error.to_string())
}

fn result_trace(trace: print_trace::Trace) -> Option<Saved> {
    (!trace.words.is_empty()).then(|| Saved::from_trace(&trace))
}

#[cfg(test)]
#[path = "../../tests/family_reuse.rs"]
mod tests;
