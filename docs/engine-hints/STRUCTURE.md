# Engine hints: where each one would live

This page answers one question about [GUIDE.md](GUIDE.md): if the grammar
gave an execution backend the hints of its section 6, and the pre-passes of
its sections 3 and 4, where in this repository would each one sit, what would
its Rust signature be, and how would it be tested? Two of the hints are
prototyped in `crates/oracle-ir-hints`. Nothing here changes the parser, the
wire schema or a release.

Measured on release `faces-oracle-20261219100206-s241-g0.25.0-r4` (grammar
0.25.0, schema 241) unless a line says otherwise.

## One-screen summary

- **Most of what the hints ask for is already decided by the tree; little of
  it is stated in the form a backend asks.** The contract crate already holds
  the machinery every hint needs: a schema-directed walk with JSON-pointer
  paths to every typed id (`binding_map::sites`), a per-position role table
  with a completeness test (`binding_roles`), the presentation eraser, the
  intrinsic land-mana projection and the bindings of each event.
- **The right home for almost every hint is a separate crate of pure
  functions over the owned IR**, placed after `oracle-ir-contract` and used by
  nothing in the parser. It keeps rules knowledge out of the text grammar,
  cannot affect a reading or a print, and needs no schema epoch. The prototype
  `crates/oracle-ir-hints` is that crate with two hints.
- **Three hints are tables, not functions.** Field roles, the part of a result
  each read position takes, and the layer of each `Change` are one row per
  schema position. They belong beside `binding_roles` in the contract crate,
  each with the same kind of test: every declared position has a row.
- **Two hints need a whole release, so they are sidecars.** Pool-wide extents
  and `changed_since` cannot be a function of one face. The release tool
  already writes one sidecar this way (`print-quality.jsonl.gz`).
- **No hint belongs in the parser, and only one argues for a schema change.**
  A single `Ref` node for result reads would touch 77 positions and every
  grammar pattern that writes one; a derived link list gives a backend the
  same thing and leaves the wire alone.
- **Prototype result.** The class and extents helpers are 760 lines with 16
  unit tests. Over all 34,848 ordinary faces they run in 15 seconds on one
  core in a debug build, with no failure, and every class is unchanged when
  the contract's own eraser removes presentation first. The release has
  17,110 classes; the 1,000 largest cover 65% of its 61,778 abilities.
- **Order of work, cheapest first:** result links, field roles, look-back and
  who-orders flags, idiom tags, mana-ability flag, release diff sidecar,
  layers, linked pairs, as-of, mechanic expansions. The last two carry the
  most rules content and the most risk.

## The four places a hint can live

| | Place | Fits when | Costs |
|---|---|---|---|
| (a) | A helper crate over the owned IR: pure functions, no parser | the hint is a function of one ability or one face | a fourth workspace package; rules tables need review by someone who knows the rules |
| (b) | A sidecar file in each face release, keyed by provider id, face index and node path | the hint needs the whole release or an earlier one, or a consumer does not use Rust | a new release asset and its checksum; a format to version |
| (c) | A table in the contract crate, one row per schema position | the hint is a fact about a type, variant or field, not about a card | every schema change must add its row, enforced by a test |
| (d) | Inside the parser, as new tree content | the text itself states the fact | a schema epoch, new grammar patterns, print and reparse for every affected face |

The repository's own rules decide most cases. The specification puts rules
execution outside the grammar (`SPEC.md:8`), so a fact the rules add is not
tree content: (d) is right only for what the words say, and the tree already
has those (before and after a result, current or last known, random order).
"Never choose semantics by first match" (`AGENTS.md:10`) means a hint must be
a function of the one validated reading, never a tie-break between readings,
and a tag list must return every tag that applies. Printing from current
operands with a verified reparse means a hint must never be an input to
printing: an edited tree would carry a stale hint. That rules out storing a
derived hint in the tree, and is the reason (a) recomputes it from the tree
on demand.

Node paths already have two forms here. The contract uses a JSON pointer over
the wire value (`binding_map.rs:55`, `value.rs:129`); the frontend's display
templates use a typed path (`src/display/path.rs:9`). A sidecar should use the
contract's form, since the model crates are what a consumer depends on. A face
is keyed by `identity.provider_id` and `identity.face_index`; the provider id
equals the source record's oracle id on every record that carries one.

## Hint by hint

"Exists today" names what the tree or the contract already holds. Signatures
use the IR's real type names; `Result<_, HintError>` is the prototype's error.

| # | Hint | Placement | Signature | Exists today? | Test | Cost |
|---|---|---|---|---|---|---|
| 1 | As-of on every reference | (a), over a (c) table of which operations move an object or change its controller | `fn as_of(ability: &Ability) -> Result<Vec<RefTime>, HintError>` with `RefTime { path: String, as_of: AsOf }`, `AsOf::{Now, Before(ResultId), After(ResultId), LastKnown, Announcement}`; table `fn disturbs(owner: &str) -> Disturbance { moves, changes_controller }` | In part. `ObjectPhase` (`objects.rs:243`) at 5 positions; `Information::CurrentOrLastKnown` (`objects.rs:31`) at 3; `ObjectRef::AttachedToCurrentOrLastKnown` (`objects.rs:223`); `CostObjectView` (`costs.rs:435`) and `cost_history::zone` (`cost_history.rs:176`) for payments; `EffectEvaluation` (`changes.rs:213`) for snapshot or live. The rule itself is prose on `CreateDelayedTrigger` (`program.rs:127`-`129`) | Unit: two-step programs. Schema: every `Operation` variant (162) has a table row. Release-wide: at the 8 positions where the tree already states a time, the derived value equals it | High: a rules table over 162 operations and a scope analysis through branches, loops and closures. Highest risk of a wrong hint |
| 2 | Result links (and one `Ref` node) | Link list: (a), over a (c) table of parts. `Ref` node: (d), not advised | `fn result_links(ability: &Ability) -> Result<Vec<ResultLink>, HintError>` with `ResultLink { reader: String, definition: String, result: ResultId, part: ResultPart, phase: Option<ObjectPhase> }`, `ResultPart::{Objects, Count, Amount, Chosen, Paid, Done}`; table `fn result_part(owner: &str, field: &str) -> Option<ResultPart>` | Mostly. `ResultId` (`selection.rs:187`) at 78 positions in 20 types: 1 definition (`Instruction::Effect`) and 77 reads. `binding_map::sites` (`binding_map.rs:58`) already lists every one with its path and kind. `ResultReads` (`result_reads.rs:8`) answers four views of one result. Canonical numbering counts read results up from zero and unread ones down (`canonical.rs:155`) | Unit. Schema: each of the 77 read positions has a part, as `binding_roles.rs:47` tests loop bindings. Release-wide: every read resolves to one definition in its ability or an enclosing closure; every result in the read range has a reader | Low to medium: 77 table rows and one scope rule. A restatement, so low risk |
| 3 | Field role and default | (c), exported with the schema descriptor as (b) | `fn field_role(owner: &str, field: &str) -> FieldRole` with `FieldRole::{Meaning, Presentation, Provenance}`; `fn field_default(owner: &str, field: &str) -> Option<Value>` | In part. Presentation is already confined to two wrappers, `Ability::WithPresentation` (`abilities.rs:260`) and `Keyword::WithReminder` (`keywords.rs:59`), and `presentation::erase_abilities` (`presentation.rs:193`) removes them. `declarations::Role` (`declarations.rs:6`) is a role per source file. Defaults exist as code: `MovementTerms::is_default` (`movement.rs:38`), `ActivationLimits::unrestricted` (`abilities.rs:539`), `ChoiceCount::default` (`selection.rs:232`). The schema table (`ir_schema.rs:185`) holds types only | Schema: each of the 2,554 fields has a role; a non-meaning row names a field that exists. Release-wide: erasing every presentation field leaves `canonical::semantic_card` unchanged; reading a tree with a defaulted field absent gives the default | Low: nearly every field is meaning, so the table is the short list of exceptions |
| 4a | Class id per ability | (a); (b) for consumers without Rust | `fn ability_class(ability: &Ability) -> Result<AbilityClass, HintError>`; `fn face_classes(card: &Card) -> Result<Vec<AbilityClass>, HintError>`; `AbilityClass::{skeleton() -> &str, id() -> ClassId}` | No. **Prototyped** | Unit (9 tests). Schema (1 test): every kept type, wrapper and field is declared as the class reads it. Release-wide: derives for every face; unchanged by the contract's presentation eraser | Done: 200 lines over a shared 200-line walk |
| 4b | Idiom tags | (a) | `fn idioms(ability: &Ability) -> Result<Vec<Idiom>, HintError>`, every tag that applies | No | Unit per idiom. Release-wide: counts per tag are reported; a tag never depends on the order of the table | Low per idiom; the list is open-ended |
| 5 | Size extents | (a) for one face; (b) for the pool | `fn face_extents(card: &Card) -> Result<Extents, HintError>`; `Extents::cover(&mut self, other: &Extents)`; `Bound::{AtMost(u64), Varies { on_x }, Unbounded}` | No. **Prototyped** | Unit (6 tests). Release-wide: derives for every face; the pool fold is the release's stated limit | Done: 310 lines. "Objects at once" is not covered |
| 6a | Who orders | (a) | `fn orders_by<'a>(destination: &'a MovementDestination, terms: &'a MovementTerms) -> Orderer<'a>` with `Orderer::{Owner, Players(&PlayerSet), Random, Unordered}` | The default is marked, not resolved: `MovementOrder::DestinationDefault` (`movement.rs:46`), `MovementPlacement::By` (`movement.rs:53`), `CardOrder` (`movement.rs:14`), `LibraryChooser` (`movement.rs:136`) | Unit per destination. Release-wide: every `Move` and `ReorderLibrary` gets exactly one orderer | Low: a table of about five rows |
| 6b | Mana ability | (a) | `fn is_mana_ability(ability: &Ability) -> bool` | In part: `intrinsic::printed_basic_land_mana` (`intrinsic.rs:48`) recognises the plain land line only | Unit. Release-wide: true for every ability that projection recognises; false for every ability with a target or a loyalty cost | Low to medium: "could add mana" has to look through options and branches |
| 6c | Looks back | (a), or beside `event_bindings` in the contract | `fn looks_back(event: &EventSpec) -> bool` | As prose and as bindings: the note on `EventSpec::ZoneChange` (`events.rs:342`) and `EventBindings::{departure_group, departure_subject}` (`semantics.rs:20`) | Schema: every `EventSpec` variant (47) is classified. Release-wide: agrees with `departure_subject` | Low |
| 6d | Layer | (c) | `fn layer(owner: &str) -> Option<Layer>` over `Change` variants, with the characteristic-defining case from `StaticKind` | Only for one case: `StaticKind::CharacteristicDefining` (`abilities.rs:335`) and `SPEC.md:459` | Schema: every `Change` variant (44) has a row or is marked as not a layered effect | Medium: a rules table; some changes span layers by operand |
| 6e | Linked pairs | (a) | `fn linked(card: &Card) -> Result<Vec<Link>, HintError>` with `Link { from: usize, to: usize, kind: LinkKind }` | The reading end exists as reference variants: `ObjectRef::Chosen` (`objects.rs:126`), `MadeHere` (`objects.rs:145`), `LastLinkedExile` (`objects.rs:236`), `ObjectFilter::ExiledWith` (`objects.rs:486`). The pairing is not stated | Unit. Release-wide: every linked reference on a face resolves to at least one producing ability on that face | Medium: which producers pair with which references is a rules table |
| 7 | Parse confidence and `changed_since` | (b), from the release tool | rows `{provider_id, face_index, reading_sha256, changed_since, print}`; support `fn reading_digest(card: &Card) -> Result<[u8; 32], String>` over `canonical::semantic_card` | In part. Each record has `status`, `semantic_readings` and `work`. `print-quality.jsonl.gz` and `print-changes.json` (`tools/releases.py:424`, `docs/releases.md:250`) already compare a release with an earlier one by face identity | Tool tests beside `tools/test_face_releases.py`. Release-wide: a face listed as unchanged has an equal digest in both bundles | Low to medium: the comparison exists for wording; meaning needs a digest that survives a schema migration |
| 8 | Mechanic expansions | (a) | `fn expansion(mechanic: Mechanic, cost: Option<&Cost>, amount: Option<&Expr>, filter: Option<&ObjectFilter>) -> Option<Vec<Ability>>` | Several are already native: `Keyword::Ward`, `ActivationOrigin::{Equip, Cycling, Crew}` (`abilities.rs:355`), `Ability::{CostBranch, Saga, Backup, Gift}` (`abilities.rs:69`). The rest are `Ability::Mechanic` (`abilities.rs:120`) with the name from one table (`keywords.rs:90`) | Unit per mechanic: the expansion passes `validate::abilities`. In the frontend's tests, not this crate: where a face prints the mechanic's reminder, the reminder's own reading equals the expansion | High: 160 names, each a rules definition; the largest rules content of any hint |

### The pre-passes of the guide's sections 3 and 4

| Pre-pass | Covered by | Exists today? |
|---|---|---|
| Result links | hint 2 | positions and paths, yes; parts and the link list, no |
| As of when | hint 1 | at 8 positions and a few dedicated variants |
| Who orders, mana ability, looks back, layer, linked pairs | hints 6a to 6e | see above |
| Implied content: a land type's mana ability | nothing to add | Yes: `intrinsic::basic_land_mana` (`intrinsic.rs:10`), `nonintrinsic_printed_abilities` (`intrinsic.rs:118`), and the frontend's `CardNote::LandTypes` (`src/engine/card.rs:38`) |
| Implied content: tokens the rules define | a table in (a), small | In part: a token the text describes is a full `TokenRecipe::Defined` with its abilities; one named only is `TokenRecipe::Named` (`tokens.rs:33`) |
| Implied content: the role of a trigger's subject | nothing to add | Yes: `semantics::event_bindings` returns `EventBindings` (`semantics.rs:20`) |
| Size extents | hint 5 | prototyped |

## Prototype notes

`crates/oracle-ir-hints` depends on `oracle-ir` and `oracle-ir-contract` and
on nothing else. It is a workspace member but not a default member, is not in
`pins/model.json`, and is marked `publish = false`.

**One walk, read from the schema table.** `walk.rs` walks a semantic value by
`Schema::of_ir`, the table the contract's id-site and presentation passes
read. A type or field added to the IR is visited without a change, and a
field name is never taken for a variant. The walk is bounded at 256 levels
and one million nodes and returns an error past either.

**Class.** The skeleton is the text of the kept variants in declaration
order, for example
`Ability::Activated(CostPart::TapSymbol Instruction::Effect(Operation::AddMana(ManaProduction::Amount)))`.
Eighteen types are kept (ability, instruction, operation, event, cost part,
change and their kin). Everything else is a parameter: walked, since it can
hold kept types, but adding no word. Three things are added on purpose:

- the mechanic's name. `Mechanic` is declared by a macro, so the schema table
  does not hold it; the walk meets it as a word and keeps it;
- the keyword of `Ability::CostBranch` and `Ability::CostOptions`;
- the `from` and `to` zones of a zone-change event. Without them an
  enters-the-battlefield trigger and a dies trigger share a class.

`Ability::WithPresentation` and `Keyword::WithReminder` add nothing, matching
the contract's rule that presentation is erased for meaning checks. The id is
FNV-1a 64 of the skeleton, written `c1-<16 hex digits>`; the `1` is the class
definition's version.

**Extents.** Counts use the typed visitor. A target or mode count is a
`Bound`: a stated number, `Varies` when it is computed (with `on_x` when the
computation reads an announced or recorded X), or `Unbounded` for "any
number" and per-player counts. Targets are summed over one announcement and
the modes it lets its chooser pick: the largest modes when each may be chosen
once, the largest mode repeated when modes may repeat. A mode budget is
ignored, which can only make a bound larger. No bound is rounded down.

**Release-wide check.** `examples/face_hints.rs` reads a face export on
standard input, derives both hints for every face, and fails if a face does
not read as the compiled schema, if a hint is not derived, or if any class
differs after `presentation::erase_abilities`. Results for this release:

| | |
|---|---|
| Records read | 34,896 (34,848 faces, 48 sticker sheets skipped) |
| Failures | 0 |
| Time | 15 s, one core, debug build |
| Abilities | 61,778 |
| Classes | 17,110, of which 13,162 hold one ability |
| Covered by the largest 10 / 100 / 1,000 / 5,000 classes | 10,819 / 24,375 / 40,044 / 49,668 abilities |
| Classes that hold a mechanic name | 461, over 3,639 abilities and 160 names |
| Most printed abilities, and ability nodes, on one face | 10, 21 |
| Most instructions, and steps with a result, in one printed ability | 26, 23 |
| Most target slots; most mode options; deepest tree | 5; 6; 32 |
| Faces whose number of targets is open | 386: unbounded 195, on X 119, computed otherwise 72 |
| Largest stated number of targets | 100 |

**What the prototype does not do.** It emits no sidecar, has no idiom tags,
and does not count "objects at once". It reads the first reading of a record;
26 faces list two or three readings with one meaning. The release tool is not
wired to it.

**Adding the crate touched two shared files.** `Cargo.toml` gains a workspace
member and `Cargo.lock` one package entry. `tools/releases.py` packages the
workspace (`tools/releases.py:236`) against a fixed list of three packages
(`tools/releases.py:22`); a fourth member needs either an entry there or to
stay out of packaging. That is not resolved on this branch.

## Open questions for the grammar's maintainers

1. **Is a fourth package welcome, or should the hints be a module of the
   contract crate?** A separate crate keeps rules tables out of the pinned
   model and lets them move faster than the schema. A module would share the
   contract's tests and release path.
2. **Should a class be taken over the canonical form?** The prototype reads
   the tree as exported. On this release that makes no difference: taking
   every class after `canonical::card` changes none of the 61,778 (measured
   once, outside the committed check). `canonical::semantic_card` changes 21
   faces, because it drops a printed intrinsic mana line. Should the helper
   canonicalize first, so that equal meanings sharing a class is a guarantee
   and not an observation, at the price of tying class ids to
   canonicalization changes?
3. **What makes a class id stable?** Today an id is stable within one class
   version and one schema epoch: a renamed kept variant renames its classes.
   A stable id across epochs needs either frozen spellings for kept variants
   or a published map from old ids to new, as the schema history already does
   for types.
4. **Which parameters define a class?** The prototype keeps a zone change's
   zones and drops a move's destination, a damage recipient's kind and every
   duration. Each choice changes the class count. Is there a principled line,
   or should the kept positions be a reviewed table like `binding_roles`?
5. **Should `Mechanic` appear in the schema table?** A macro declares it, so
   the table does not hold it, although it is part of the semantic model and
   not source vocabulary like `CardType`. A consumer walking by schema meets
   an unknown type name at `Ability::Mechanic` and cannot check its values.
6. **Where do rules tables get reviewed?** As-of, layer, mana ability, linked
   pairs and mechanic expansions are statements of the rules. The grammar's
   scope excludes rules execution. A hint crate would hold exactly that
   knowledge: is a clearly separate crate enough of a boundary?
7. **Would a hints sidecar be an accepted release asset?** If so, should it
   be written by the release tool next to the print-quality sidecar, and
   versioned on its own like the display format?
8. **Is a meaning digest per face useful to the grammar itself?** The release
   notes already count wording changes between bundles. A digest over
   `canonical::semantic_card` would let them count meaning changes too, and
   would give consumers `changed_since` for free.
9. **Should defaults be stated or derived?** Several types implement
   `Default` or an `is_default` test. A table of defaults in the contract
   would duplicate them unless it is generated from the same declarations.
