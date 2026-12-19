//! Every spelling of the model's subtypes: singular, plural and negated.
use super::{Expansion, Table, reference, spaced, variants, word};
use crate::model::ir_schema::Schema;
use rustc_hash::FxHashSet;
use tabnas_ebnf::Element;

/// The regular English plural of a word. Anything else is a line in the table.
fn plural(word: &str) -> String {
    if word.ends_with(['s', 'x']) || word.ends_with("ch") || word.ends_with("sh") {
        return format!("{word}es");
    }
    match word.strip_suffix('y') {
        Some(stem) if !stem.ends_with(['a', 'e', 'i', 'o', 'u']) => format!("{stem}ies"),
        _ => format!("{word}s"),
    }
}

/// The plural of a name whose last word is the noun.
fn plural_phrase(text: &str) -> String {
    match text.rsplit_once(' ') {
        Some((head, last)) => format!("{head} {}", plural(last)),
        None => plural(text),
    }
}

fn spell(texts: &[String]) -> Vec<Vec<Element>> {
    texts.iter().map(|text| vec![word(text)]).collect()
}

pub(super) fn expand(
    table: &Table<'_>,
    schemas: &[&Schema],
    out: &mut Expansion,
) -> Result<(), String> {
    let members = variants(schemas, "SubType")?;
    let creatures: FxHashSet<String> = variants(schemas, "CreatureType")?.into_iter().collect();
    let odd = table.members(&members)?;
    for variant in &members {
        let line = odd.get(variant.as_str());
        let mut one = vec![line.map_or_else(|| spaced(variant), |line| line.text.to_string())];
        one.extend(
            line.iter()
                .flat_map(|line| &line.others)
                .map(|text| text.to_string()),
        );
        let mut many: Vec<String> = line
            .iter()
            .flat_map(|line| &line.plurals)
            .map(|text| text.to_string())
            .collect();
        if many.is_empty() {
            many = one.iter().map(|text| plural_phrase(text)).collect();
        }
        let sem = table.sem.replace("$member", variant);
        let name = format!("{}{}", table.prefix, variant.to_lowercase());
        let name = out.declare(name, sem.clone(), spell(&one));
        out.offer(table.list, vec![reference(&name)]);
        // A plural like the singular, as `Merfolk`, is the same rule.
        if many.iter().any(|text| one.contains(text)) {
            out.offer("subtype_plural", vec![reference(&name)]);
        }
        let own: Vec<String> = many.iter().filter(|m| !one.contains(m)).cloned().collect();
        if !own.is_empty() {
            let several = out.declare(format!("{name}_pl"), sem.clone(), spell(&own));
            out.offer("subtype_plural", vec![reference(&several)]);
        }
        let hyphenated: Vec<String> = one
            .iter()
            .filter(|text| !text.contains(' '))
            .map(|text| format!("non-{text}"))
            .collect();
        if !hyphenated.is_empty() {
            let filter = sem.strip_prefix("ObjectFilter::").unwrap_or(&sem);
            let not = format!("ObjectFilter::Not(ObjectFilter::{filter})");
            let non = out.declare(format!("{name}_non"), not, spell(&hyphenated));
            out.offer("subtype_negated", vec![reference(&non)]);
        }
        let domain = if creatures.contains(variant) {
            out.offer("creature_subtype", vec![reference(&name)]);
            "creature_type"
        } else {
            "other_subtype"
        };
        for text in &one {
            out.offer("subtype_word", vec![word(text)]);
            out.offer(&format!("{domain}_word"), vec![word(text)]);
        }
        for text in &many {
            out.offer(&format!("{domain}_plural_word"), vec![word(text)]);
        }
    }
    Ok(())
}
