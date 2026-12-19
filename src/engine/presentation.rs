//! Presentation removal is allowlisted by the grammar, never guessed from a dash.
use super::Engine;

pub(super) fn builtin(text: &str) -> String {
    let labels = super::syntax(&[])
        .and_then(|modules| {
            let modules = || {
                modules
                    .iter()
                    .map(|(name, text)| (name.as_str(), text.as_str()))
            };
            let tables = crate::lexicon::tables(modules())?;
            let (_, labels) = modules()
                .find(|(name, _)| *name == "labels")
                .ok_or("no labels module")?;
            crate::grammar::presentation_labels_with(labels, &tables)
        })
        .unwrap_or_default();
    strip(text, &labels)
}

impl Engine {
    /// Rules text according to this engine's current, possibly hot-loaded grammar.
    pub fn presentation_free(&self, text: &str) -> String {
        strip(text, &self.grammar.presentation_labels)
    }
}

fn strip(text: &str, labels: &[String]) -> String {
    let mut lines = Vec::new();
    for line in text.split('\n') {
        let mut kept = String::new();
        let mut depth = 0usize;
        for c in line.chars() {
            match c {
                '(' => depth += 1,
                ')' if depth > 0 => depth -= 1,
                _ if depth == 0 => kept.push(c),
                _ => {}
            }
        }
        let kept = kept.trim_end();
        let kept = crate::tokens::presentation_heading(kept, labels).map_or(kept, |(_, body)| body);
        // A label such as "Throw ..." owns its punctuation. Remove the
        // classified heading before closing gaps left by reminder text.
        let kept = if line.contains('(') {
            kept.replace("  ", " ")
                .replace(" .", ".")
                .replace(" ,", ",")
        } else {
            kept.to_string()
        };
        if !kept.trim().is_empty() {
            lines.push(kept.trim_start().to_string());
        }
    }
    lines.join("\n")
}
