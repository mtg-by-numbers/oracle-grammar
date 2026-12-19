//! What the style model makes of each text a render ranks. One text is ranked many
//! times: many derivations spell it, and each join that has to cut ranks its pieces
//! again. Its score depends only on its tokens, the style rules it can break and the
//! card's context, so it is computed once for each.
use rustc_hash::FxHashMap as HashMap;

/// The most texts whose scores are kept at once.
const MOST: usize = 1 << 17;

/// A text by its tokens' hash and length, the style rules its tokens can break, the
/// context it is read in, and whether the default weights score it.
type Key = (u64, usize, u64, usize, bool);

/// The style model's score of each text, and what the rules it breaks cost.
#[derive(Default)]
pub(super) struct Scores(HashMap<Key, (f32, f32)>);

impl Scores {
    pub(super) fn get_or(&mut self, key: Key, score: impl FnOnce() -> (f32, f32)) -> (f32, f32) {
        if let Some(&known) = self.0.get(&key) {
            return known;
        }
        if self.0.len() >= MOST {
            self.0.clear();
        }
        let known = score();
        self.0.insert(key, known);
        known
    }
}
