//! Original Scryfall bulk JSON -> one explicit native outcome per face.
use oracle_ir_grammar::{corpus, engine::Engine, export, vocabulary::CustomVocabulary};
use std::ffi::OsString;
use std::io::{BufWriter, Write};
use std::path::Path;

#[path = "native_export/display.rs"]
mod display;
#[path = "native_export/quality.rs"]
mod quality;
#[path = "native_export/rule_knockout.rs"]
mod rule_knockout;
#[path = "native_export/rule_usage.rs"]
mod rule_usage;
#[path = "native_export/sidecar.rs"]
mod sidecar;

fn load(options: &[OsString]) -> Result<Engine, String> {
    match options {
        [] => Engine::load(),
        [flag, path] if flag == "--custom-vocabulary" => {
            let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
            Engine::load_custom(&CustomVocabulary::from_json(file)?)
        }
        #[cfg(feature = "compiled-grammar")]
        [flag, path] if flag == "--compiled-table" => {
            let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
            Engine::from_compiled_reader(file)
        }
        _ => Err(usage().into()),
    }
}

fn usage() -> &'static str {
    if cfg!(feature = "compiled-grammar") {
        "usage: native-export <scryfall-oracle.json> <outcomes.jsonl> [--compiled-table <file> | --custom-vocabulary <file>]\n       native-export <print-quality|display-templates|rule-usage> <outcomes.jsonl> <sidecar.jsonl> [--compiled-table <file> | --custom-vocabulary <file>]\n       native-export rule-knockout <outcomes.jsonl> <rules.json> <report.json> [--compiled-table <file> | --custom-vocabulary <file>]"
    } else {
        "usage: native-export <scryfall-oracle.json> <outcomes.jsonl> [--custom-vocabulary <file>]\n       native-export <print-quality|display-templates|rule-usage> <outcomes.jsonl> <sidecar.jsonl> [--custom-vocabulary <file>]\n       native-export rule-knockout <outcomes.jsonl> <rules.json> <report.json> [--custom-vocabulary <file>]"
    }
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [command, input, output, options @ ..] = args.as_slice()
        && (command == "print-quality" || command == "display-templates" || command == "rule-usage")
    {
        let engine = load(options)?;
        let mut output = output_file(output)?;
        if command == "print-quality" {
            quality::write(&engine, Path::new(input), &mut output)?;
        } else if command == "rule-usage" {
            rule_usage::write(&engine, Path::new(input), &mut output)?;
        } else {
            display::write(&engine, Path::new(input), &mut output)?;
        }
        return output.flush().map_err(|e| e.to_string());
    }
    if let [command, input, candidates, output, options @ ..] = args.as_slice()
        && command == "rule-knockout"
    {
        let engine = load(options)?;
        let mut output = output_file(output)?;
        rule_knockout::write(
            &engine,
            Path::new(input),
            Path::new(candidates),
            &mut output,
        )?;
        return output.flush().map_err(|e| e.to_string());
    }
    let [input, output, options @ ..] = args.as_slice() else {
        return Err(usage().into());
    };
    let bytes = std::fs::read(input).map_err(|e| e.to_string())?;
    let records: Vec<oracle_ir_grammar::model::value::Value> =
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let (engine, faces) = match options {
        [flag, path] if flag == "--custom-vocabulary" => {
            let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
            let vocabulary = CustomVocabulary::from_json(file)?;
            let engine = Engine::load_custom(&vocabulary)?;
            (
                engine,
                export::scryfall_with_vocabulary(&records, &vocabulary)?,
            )
        }
        _ => (load(options)?, export::scryfall(&records)?),
    };
    let outcomes = corpus::parallel(&faces, |face| export::outcome(&engine, face))?;
    let mut stream = output_file(output)?;
    for row in outcomes {
        serde_json::to_writer(&mut stream, &row).map_err(|e| e.to_string())?;
        stream.write_all(b"\n").map_err(|e| e.to_string())?;
    }
    stream.flush().map_err(|e| e.to_string())
}
fn output_file(path: impl AsRef<Path>) -> Result<BufWriter<std::fs::File>, String> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map(BufWriter::new)
        .map_err(|e| e.to_string())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
