//! Conservative original-provider metadata conversion, independent of gold IR.
use super::SourceFace;
use crate::engine::{PrintedPowerToughness, PrintedStat};
use crate::model::mtg_types::{CardType, CustomSubtype, SubType, SubtypeDomain, SuperType};
use crate::model::value::{Input, Value, node};
use crate::model::{
    ir,
    ir_schema::{Fields, Schema, TypeDef},
};
use crate::vocabulary::{CustomVocabulary, key as word_key};
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::sync::OnceLock;

type Words = HashMap<String, Option<String>>;
type Vocabulary = HashMap<&'static str, Words>;

fn source_vocabulary() -> Result<&'static Vocabulary, String> {
    static VOCABULARY: OnceLock<Result<Vocabulary, String>> = OnceLock::new();
    VOCABULARY
        .get_or_init(|| {
            let schema = Schema::source_vocabulary()?;
            let mut vocabulary = HashMap::new();
            for family in ["CardType", "SuperType", "SubType"] {
                let Some(TypeDef::Enum { variants, .. }) = schema.types.get(family) else {
                    return Err(format!("missing vocabulary {family}"));
                };
                let mut words = Words::new();
                for (name, fields) in variants {
                    if matches!(fields, Fields::Unit) {
                        words
                            .entry(word_key(name))
                            .and_modify(|previous| *previous = None)
                            .or_insert_with(|| Some(name.clone()));
                    }
                }
                vocabulary.insert(family, words);
            }
            Ok(vocabulary)
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn vocabulary<T: DeserializeOwned>(family: &str, word: &str) -> Result<T, String> {
    let name = source_vocabulary()?[family]
        .get(&word_key(word))
        .and_then(Option::as_ref)
        .ok_or_else(|| format!("unsupported {family}: {word}"))?;
    typed_name(name)
}

fn typed_name<T: DeserializeOwned>(name: &str) -> Result<T, String> {
    T::deserialize(serde::de::value::StrDeserializer::<serde::de::value::Error>::new(name))
        .map_err(|error| error.to_string())
}

#[derive(Clone, Copy)]
enum SubtypeSpelling<'a> {
    Known(&'a str),
    Custom(&'a CustomSubtype),
}

impl SubtypeSpelling<'_> {
    fn typed(self) -> Result<SubType, String> {
        match self {
            Self::Known(name) => typed_name(name),
            Self::Custom(subtype) => Ok(SubType::Custom(subtype.clone())),
        }
    }
}

fn subtype_spelling<'a>(
    key: &str,
    known: &'a Words,
    card_types: &[CardType],
    custom: Option<&'a CustomVocabulary>,
) -> Option<SubtypeSpelling<'a>> {
    if let Some(name) = known.get(key) {
        return name.as_deref().map(SubtypeSpelling::Known);
    }
    let subtype = custom?.subtype(key)?;
    card_types
        .iter()
        .any(|ty| SubtypeDomain::for_card_type(ty) == Some(subtype.domain))
        .then_some(SubtypeSpelling::Custom(subtype))
}

fn subtypes(
    text: &str,
    card_types: &[CardType],
    custom: Option<&CustomVocabulary>,
) -> Result<Vec<SubType>, String> {
    const MAX_WORDS: usize = 32;
    if text.len() > 1024 {
        return Err("printed subtype byte limit".into());
    }
    let words: Vec<_> = text
        .split_whitespace()
        .take(MAX_WORDS + 1)
        .map(word_key)
        .collect();
    if words.len() > MAX_WORDS || words.iter().any(String::is_empty) {
        return Err("invalid printed subtype words".into());
    }
    let known = &source_vocabulary()?["SubType"];
    if matches!(card_types, [CardType::Plane]) && !text.is_empty() {
        let spelling = subtype_spelling(&word_key(text), known, card_types, custom)
            .ok_or_else(|| format!("unsupported SubType: {text}"))?;
        return Ok(vec![spelling.typed()?]);
    }
    // Count complete segmentations, saturating at two. A multiword subtype
    // can share a type line with other subtypes and must consume whole words.
    let mut counts = vec![0; words.len() + 1];
    let mut successors = vec![None; words.len()];
    counts[words.len()] = 1;
    for start in (0..words.len()).rev() {
        let mut key = String::new();
        for (end, word) in words.iter().enumerate().skip(start) {
            key.push_str(word);
            if counts[end + 1] == 0 {
                continue;
            }
            if let Some(name) = subtype_spelling(&key, known, card_types, custom) {
                counts[start] += counts[end + 1];
                if counts[start] > 1 {
                    counts[start] = 2;
                    break;
                }
                successors[start] = Some((name, end + 1));
            }
        }
    }
    match counts[0] {
        0 => return Err(subtype_error(text, card_types, known, custom)),
        1 => {}
        _ => return Err(format!("ambiguous SubType sequence: {text}")),
    }
    let mut out = Vec::new();
    let mut start = 0;
    while let Some(Some((name, next))) = successors.get(start) {
        out.push(name.typed()?);
        start = *next;
    }
    Ok(out)
}

fn subtype_error(
    text: &str,
    card_types: &[CardType],
    known: &Words,
    custom: Option<&CustomVocabulary>,
) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    let mut covered = [false; 32];
    for start in 0..words.len() {
        let mut key = String::new();
        for (end, word) in words.iter().enumerate().skip(start) {
            key.push_str(&word_key(word));
            if subtype_spelling(&key, known, card_types, custom).is_some() {
                covered[start..=end].fill(true);
            }
        }
    }
    let unfamiliar = words
        .iter()
        .zip(covered)
        .filter_map(|(word, covered)| (!covered).then_some(*word))
        .collect::<Vec<_>>();
    if unfamiliar.is_empty() {
        return format!("unsupported SubType sequence: {text}");
    }
    format!(
        "Unknown or incompatible subtype spelling in {text:?}: {}. Declare a custom subtype with its card-type domain using CustomVocabulary::add_subtype",
        unfamiliar.join(" ")
    )
}

fn color(word: &str) -> Result<ir::ManaColor, String> {
    Ok(match word {
        "W" => ir::ManaColor::White,
        "U" => ir::ManaColor::Blue,
        "B" => ir::ManaColor::Black,
        "R" => ir::ManaColor::Red,
        "G" => ir::ManaColor::Green,
        "C" => ir::ManaColor::Colorless,
        _ => return Err(format!("unsupported mana color {word}")),
    })
}

fn mana(mut text: &str) -> Result<Vec<ir::ManaSymbol>, String> {
    use ir::ManaSymbol as M;
    let mut out = Vec::new();
    while !text.is_empty() {
        let rest = text
            .strip_prefix('{')
            .ok_or("mana symbol must start with brace")?;
        let (symbol, rest) = rest.split_once('}').ok_or("unclosed mana symbol")?;
        let parts: Vec<_> = symbol.split('/').collect();
        out.push(match parts.as_slice() {
            ["X"] => M::X,
            ["S"] => M::Snow,
            ["Z"] => M::Rainbow,
            [n] if n.parse::<u32>().is_ok() => M::Generic(n.parse().map_err(|_| "mana number")?),
            [c] => M::Color(color(c)?),
            ["2", c] => M::MonocoloredHybrid(color(c)?),
            [a, "P"] => M::Phyrexian(vec![color(a)?]),
            [a, b, "P"] => M::Phyrexian(vec![color(a)?, color(b)?]),
            [a, b] => M::Hybrid(color(a)?, color(b)?),
            _ => return Err(format!("unsupported mana symbol {symbol}")),
        });
        text = rest;
    }
    Ok(out)
}

fn integer(face: &Value, field: &str) -> Result<Option<i32>, String> {
    match face.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => s
            .parse()
            .map(Some)
            .map_err(|_| format!("unsupported printed {field}: {s}")),
        _ => Err(format!("printed {field} must be a string")),
    }
}

fn type_line(face: &Value) -> Result<(&str, &str), String> {
    let types = face["type_line"]
        .as_str()
        .ok_or("missing source type_line")?;
    split_type_line(types)
}

fn split_type_line(types: &str) -> Result<(&str, &str), String> {
    if types.len() > 4096 {
        return Err("printed type line byte limit".into());
    }
    Ok(types
        .split_once('—')
        .map_or((types, ""), |(a, b)| (a.trim(), b.trim())))
}

fn printed_types(prefix: &str) -> Result<(Vec<SuperType>, Vec<CardType>), String> {
    let mut supertypes = Vec::new();
    let mut card_types = Vec::new();
    for word in prefix.split_whitespace() {
        if let Ok(ty) = vocabulary("SuperType", word) {
            supertypes.push(ty);
        } else {
            card_types.push(vocabulary("CardType", word)?);
        }
    }
    if card_types.is_empty() {
        return Err("missing source card type".into());
    }
    Ok((supertypes, card_types))
}

pub(crate) fn infer_type_line(custom: &mut CustomVocabulary, line: &str) -> Result<(), String> {
    let (head, tail) = split_type_line(line)?;
    let (_, card_types) = printed_types(head)?;
    if subtypes(tail, &card_types, Some(custom)).is_ok() {
        return Ok(());
    }
    let mut domains: Vec<_> = card_types
        .iter()
        .filter_map(SubtypeDomain::for_card_type)
        .collect();
    domains.dedup();
    let [domain] = domains.as_slice() else {
        return Err("declare the custom subtype's category for this type line".into());
    };
    let words = tail.split_whitespace().collect::<Vec<_>>();
    if words.len() > 32 || tail.len() > 1024 {
        return Err("printed subtype limit".into());
    }
    let candidates = if *domain == SubtypeDomain::Plane {
        vec![tail]
    } else {
        words
    };
    let known = &source_vocabulary()?["SubType"];
    let mut solution = None;
    for candidate in candidates {
        let key = word_key(candidate);
        if known.contains_key(&key) || custom.subtype(&key).is_some() {
            continue;
        }
        let mut attempt = custom.clone();
        if attempt.add_subtype(*domain, candidate, None).is_ok()
            && subtypes(tail, &card_types, Some(&attempt)).is_ok()
        {
            if solution
                .as_ref()
                .is_some_and(|existing| *existing != candidate)
            {
                return Err(format!("ambiguous custom subtype in {tail:?}"));
            }
            solution = Some(candidate);
        }
    }
    let name = solution.ok_or_else(|| format!("declare the custom subtypes in {tail:?}"))?;
    custom.add_subtype(*domain, name, None)
}

fn printed_stat(value: &Value, field: &str) -> Result<Option<PrintedStat>, String> {
    if value.is_null() {
        return Ok(None);
    }
    let value = value
        .as_str()
        .ok_or_else(|| format!("printed {field} must be a string"))?;
    if let Ok(fixed) = value.parse() {
        return Ok(Some(PrintedStat::Fixed(fixed)));
    }
    if value == "*" {
        return Ok(Some(PrintedStat::Star {
            offset: 0,
            subtract: false,
        }));
    }
    let shifted = value
        .strip_suffix("+*")
        .or_else(|| value.strip_prefix("*+"));
    let (offset, subtract) = shifted
        .map(|n| (n, false))
        .or_else(|| value.strip_suffix("-*").map(|n| (n, true)))
        .ok_or_else(|| format!("unsupported printed {field}: {value}"))?;
    let offset = offset
        .parse::<u32>()
        .ok()
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(|| format!("unsupported printed {field}: {value}"))?;
    Ok(Some(PrintedStat::Star { offset, subtract }))
}

fn printed_stats(face: &Value) -> Result<PrintedPowerToughness, String> {
    if face["power"] == "?" && face["toughness"] == "?" {
        return Ok(PrintedPowerToughness::Indeterminate);
    }
    match (
        printed_stat(&face["power"], "power")?,
        printed_stat(&face["toughness"], "toughness")?,
    ) {
        (None, None) => Ok(PrintedPowerToughness::Absent),
        (Some(PrintedStat::Fixed(power)), Some(PrintedStat::Fixed(toughness))) => {
            Ok(PrintedPowerToughness::Known { power, toughness })
        }
        (Some(power), Some(toughness)) => Ok(PrintedPowerToughness::Variable { power, toughness }),
        _ => Err("incomplete printed P/T".into()),
    }
}

fn characteristics(
    face: &Value,
    custom: Option<&CustomVocabulary>,
) -> Result<(ir::Characteristics, PrintedPowerToughness), String> {
    let mut out = crate::engine::empty_card_characteristics();
    let (head, tail) = type_line(face)?;
    (out.supertypes, out.card_types) = printed_types(head)?;
    out.subtypes = subtypes(tail, &out.card_types, custom)?;
    out.mana_cost = face
        .get("mana_cost")
        .filter(|v| !v.is_null() && v.as_str() != Some(""))
        .map(|v| mana(v.as_str().ok_or("mana_cost must be a string")?))
        .transpose()?;
    if let Some(colors) = face.get("color_indicator") {
        for item in colors
            .as_array()
            .ok_or("color_indicator must be an array")?
        {
            out.color_indicator
                .push(color(item.as_str().ok_or("color_indicator member")?)?);
        }
    }
    let printed = printed_stats(face)?;
    out.power_toughness = printed.base();
    out.loyalty = if face["loyalty"] == "X"
        && out
            .card_types
            .iter()
            .any(|kind| matches!(kind, CardType::Planeswalker))
        && out.mana_cost.as_ref().is_some_and(|cost| {
            cost.iter()
                .any(|symbol| matches!(symbol, ir::ManaSymbol::X))
        }) {
        Some(ir::Expr::AnnouncedX)
    } else {
        integer(face, "loyalty")?.map(|n| ir::Expr::Constant(i64::from(n)))
    };
    out.defense = integer(face, "defense")?;
    Ok((out, printed))
}

fn adventure_partner_types(layout: &str, faces: &[Value], face_index: usize) -> Vec<CardType> {
    if layout != "adventure" || faces.len() != 2 {
        return Vec::new();
    }
    let Some((head, _)) = faces
        .get(face_index ^ 1)
        .and_then(|face| type_line(face).ok())
    else {
        return Vec::new();
    };
    head.split_whitespace()
        .filter_map(|word| vocabulary("CardType", word).ok())
        .collect()
}

pub(super) fn scryfall(
    records: &[impl Input],
    custom: Option<&CustomVocabulary>,
) -> Result<Vec<SourceFace>, String> {
    let mut out = Vec::new();
    for (record_index, record) in records.iter().enumerate() {
        let semantic = record.semantic();
        let record = semantic.as_ref();
        if !record.is_object() {
            return Err(format!("record {record_index} is not an object"));
        }
        let id = record["oracle_id"]
            .as_str()
            .or_else(|| record["id"].as_str())
            .ok_or_else(|| format!("record {record_index} has no provider identity"))?;
        let layout = record["layout"].as_str().ok_or("record has no layout")?;
        let faces = match record.get("card_faces") {
            Some(value) => value
                .as_array()
                .filter(|v| !v.is_empty())
                .ok_or("empty or invalid card_faces")?
                .as_slice(),
            None => std::slice::from_ref(record),
        };
        for (face_index, face) in faces.iter().enumerate() {
            let name = face["name"]
                .as_str()
                .ok_or("source face has no name")?
                .to_owned();
            let text = match face.get("oracle_text") {
                None => "",
                Some(value) => value.as_str().ok_or("oracle_text must be a string")?,
            }
            .to_owned();
            let mut source = face.clone();
            source
                .as_object_mut()
                .ok_or("face must be an object")?
                .remove("card_faces");
            let context = characteristics(face, custom);
            let transform_front = if layout == "transform" && face_index == 1 && faces.len() == 2 {
                faces[0]["name"].as_str().map(str::to_owned)
            } else {
                None
            };
            out.push(SourceFace {
                identity: node!({"provider_id":id,"record_index":record_index,"face_index":face_index,"layout":layout,"record_name":record["name"]}),
                name, text, source, context,
                adventure_partner_types: adventure_partner_types(layout, faces, face_index),
                transform_front,
            });
        }
    }
    Ok(out)
}
