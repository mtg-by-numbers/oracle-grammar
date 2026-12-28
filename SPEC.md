# Oracle Grammar specification

## Purpose and ownership

Oracle Grammar maps Oracle text to structured rules IR and maps that IR back
to Oracle text. The repository owns the grammar and the IR
contract, and is not based on MTGish. Reference corrections belong in the
MTGish fork. Rules execution and game-state simulation are outside this
repository's scope.

`crates/oracle-ir` owns the typed model, closed vocabulary, traversal and wire
schema. `crates/oracle-ir-contract` owns validation, canonicalization, binding
contracts and the compact authoring codec. `src/model.rs` is the frontend's
single import boundary. MTGish Source lowering and execution backends are not
compiled model dependencies. Ownership changes preserve semantic, ambiguity,
refusal and printing checks.

The intended dependency direction is:

```text
Oracle text -> grammar -> context binding -> local IR -> printer -> Oracle text
```

Grammar productions read the original Oracle words and apply no source text
rewrites. Disagreement with an external reference alone is not evidence that
either side is correct.

## Priorities

1. Correct rules-relevant IR.
2. Valid text that reparses to the same IR, including synthesized or edited IR.
3. The card's actual Oracle wording.
4. Labels, reminder text and other presentation details.

Presentation work must not conceal a rules-meaning mismatch. Rules-meaningful
headings remain semantic input; decorative labels belong to presentation.

## Grammar and semantic declarations

- `grammar/*.ebnf` and its subdirectories own Oracle terminals and composition.
  New rules use W3C notation: `::=`, juxtaposition and `/* ... */` comments.
- `tabnas-ebnf` reads EBNF into the grammar library IR at load time. The export
  command emits the modules as one standard EBNF document.
- Each production declares its meaning once in an `@sem` comment. Recognition
  and printing read that declaration, with one implementation per direction.
  Repeated typed patterns can be declared in `grammar/syntax/templates.ebnf`
  using `@sem-template name($parameter) = Type::…`. A production invokes one
  with `@sem %name($capture)`. Arguments are distinct capture names. The
  loader elaborates the body once, substitutes all holes simultaneously
  and checks each alternative's captures as usual. Templates cannot call
  other templates, introduce syntax or change choice order. Compiled tables
  store the expanded patterns.
- `@also name: "word"="other", child=other` declares a sibling of the production
  that follows, with those words and children replaced in its body and captures.
  The loader adds it after its base as an ordinary production. A change that the
  body does not contain, or that would repeat a child, refuses the grammar.
  `@third=@they` replaces that part in the name of every child, so a category's
  form offers the matching form of each member. A member without the part must be
  changed by name, and one without the form refuses the grammar. See
  [keeping the grammar general](docs/factoring.md).
- `grammar/lexicon/*.txt` are tables of names, one spelling a line. The loader
  derives each rule's name, terminals and meaning from the table's header, and
  adds it to the list the header names. Subtype and counter tables hold only
  the spellings the model's enums do not give. The export command writes the
  tables out as rules. See [adding a set](docs/adding-a-set.md).
- Syntax modules load at runtime. Lexical and print-model inputs are compiled
  inputs and require a rebuild. A lexical fast path must validate its EBNF
  declaration before use.
- The full table compiler uses the validated source loader. It carries rule
  IDs, alternatives, preferences, presentation labels, and lexical, schema
  and built-in print style fingerprints. The runtime checks those fingerprints
  and the table limits before constructing its indexes. Tables are a bounded
  binary format that also holds the start tables, inverses and list shapes
  built from the rules. Loading checks every reference they make and refuses
  left recursion again. Indexes that are faster to build than to decode, such
  as the print index, are rebuilt.
- The grammar reads Oracle's words. An upstream rewrite cannot make a different
  input count as recognized.
- Compositional checks disable seeded `m_` and `t_` rules. Seeded recognition and
  reusable phrase coverage must be reported separately.

## Recognition and ambiguity

Success consumes the whole input and constructs schema-valid meaning. Opaque,
recovered or ignored effects cannot claim success.

Every distinct supported semantic reading is returned. Distinct readings never
resolve by first match, iteration order, candidate score or thread completion.
A key may select a named derivation explicitly. A limit must produce an explicit
refusal or truncation status, never a claim of exhaustive success.

Bytes, recursion depth, parser work, rendering work and candidates are bounded.
Invalid inputs and exhausted budgets return errors with useful context. They do
not panic, wrap arithmetic or silently drop required semantic content.

The loader compiles a bounded read plan for terminal-only productions with
constant semantics. The parser uses the original terminal matcher, evaluates
alternatives in grammar order and charges each attempted terminal against the
usual work limit. The plan caches values derived from the elaborated `@sem`
pattern. Contextual symbols, captures and rule calls use ordinary evaluation.
Audit and diagnostic requests use ordinary evaluation to retain provenance and
failure expectations.

An index of shared terminal prefixes also covers mixed productions. It
matches only deterministic, binding-free terminals from the validated lexical
rules. It charges the original attempts in each alternative's grammar order,
tracks the furthest token, and leaves child calls and reading limits in place.
The compiler caps trie construction work and prefix length. Audit and
diagnostics use ordinary prefix matching. A prefix never crosses a rule
reference, so parses with disabled productions keep the index. Entries in the
within-face parse memo record the disabled-production set they were read
under and serve only parses with the same set.

Ordinary reads and print verification can reject an alternative whose
required terminal cannot occur in the remaining input. These requirements
are derived conservatively from the loaded productions. The normal Station
wrapper exclusion cannot add an alternative. Explicit ablations, source
tracing, diagnostics and audits retain ordinary matching. Before reporting
a syntax refusal, public reads recover the unpruned failure position with
the remaining work budget. Print verification needs only the verdict.
Proofs that depend on a missing token also depend on the end of the input
when reused.

The normal recognizer consumes the whole text and binds all distinct
readings. Print verification may stop after binding a matching reading when
the total number of syntax candidates fits the bound-reading limit. For
card verification this also requires every candidate to be a plain surface
with at most one binding and no note work. Otherwise the verifier finishes
binding and enforces the usual note and reading limits.

Before binding, `src/engine/candidates.rs` drops a candidate that cannot add a
reading: one that refers to a created object or a chosen counter kind nothing in
it supplies, or one equal to an earlier candidate except for the numbers of its
source positions, in the same order. If that would leave none, all are bound so
that the refusal says why.

## IR, context and identity

The semantic contract is a typed, versioned model. Closed vocabularies use enums
or validated semantic IDs. Numeric operands retain their domain and structure.
Serialized inputs must pass schema and semantic validation before acceptance.

`AttackDefenders::PlayersAttackedAlone` counts all attackers declared against
each attacked player before applying the attacker filter. Attacks on a different
player, a planeswalker or a battle do not affect that count. Each matching
attack supplies its own attacker and attacked player.

A targeted trigger can explicitly `ResolveWithIllegalTargets`. If all its
chosen targets are illegal it still resolves, but those targets remain illegal.
This exception belongs to the trigger and survives independently of its body.
Earlier schemas carry no exception. A trigger without targets cannot claim it.

In “you may return … at the beginning of the next end step”, creating the
delayed trigger is unconditional. Its controller chooses whether to return
the captured card when that trigger resolves.

When an exiled target returns conditionally and the next sentence exiles
it at a later step, the return branch creates the delayed trigger. That
trigger names the battlefield arrival of the return. The initial exile
result still identifies the cards eligible to return.

`BlocksDespite` reads the attackers as lacking the named evasion ability.
`BlocksAsThoughHas` reads the blocker as having it. The two differ for a
blocker that has the ability itself.

`GraveyardDirectlyAbove` tests the single card immediately above the referenced
card in the specified graveyard. A missing neighbor fails the test.
`GraveyardPosition` counts matching cards anywhere above the referenced card.

The `Regenerates` callback of `WithReflexive` belongs to the shield its action
creates. The callback applies only when that shield replaces destruction.
Creating the shield or letting it expire leaves the callback unperformed.

In activation events and activation-cost rules, an ability source is checked
before costs are paid. A bare permanent type supplies a battlefield check. An
ability can qualify even if paying its cost moves its source.

An ownership clause for cards outside the battlefield includes card-backed
spells owned by that player unless the wording excludes the stack. It uses
`IsCard` and the written zone exclusions. A separate clause for spells the
player controls includes qualifying spell copies.

A retarget operation can suppress matching trigger abilities for the target
changes it produces. The suppression travels with those changes and uses the
would-be trigger's source. It is independent of both the retargeted stack
object and the retargeting ability's source.

The parser constructs intermediate values in a bounded arena. Rule results share
child handles and reuse interned text and field names. Literal-only rules share
precompiled values across parses. Contextual operators, binding, canonicalization
and inverse rendering operate on in-memory semantic values with shared records.
The same values convert directly to typed IR for validation. JSON is used at
the serialization boundaries, including compiled grammar tables, catalog input
and diagnostic output.

The Rust parser returns semantic values. They implement Serde for direct
serialization, and `Value::to_json()` adapts them for a caller that needs an
owned `serde_json::Value`. The main print and canonicalization entry points
also accept JSON values and lower them once at the input boundary.

Typed IR converts to and from semantic values through `oracle_ir::tree`.
`oracle-ir`'s build script generates the conversions from the same
declarations as the Serde derives, and refuses any Serde attribute whose
representation it does not reproduce. They read and write the derives'
canonical forms: records with fields in declaration order, `kind`/`args`
tagged enums, and absent optional fields as `None`. They refuse positional
records and numeric variant tags, which Serde also accepts. `tree_codec!`
declares the same conversions for a record outside the declarations that
holds IR, such as a compatibility arrival or a card surface. `value::to_value`
and `value::from_value` take these types; `to_value_serde` and
`from_value_serde` convert other records through Serde. The Serde derives stay
for consumers that serialize typed IR directly.

`Engine::load()` uses the standard vocabulary. Custom catalogs can declare
subtypes and named counters in `CustomVocabulary` and pass it to
`Engine::load_custom()` and `export::scryfall_with_vocabulary`. A custom subtype
carries its domain and spelling in the AST. Declare a plural when the rules text
uses one. `CustomVocabulary::infer_type_line` can learn a single unfamiliar
subtype when its domain and segmentation are unambiguous. Named counters are
declared explicitly. A syntax refusal can carry a `VocabularyHint` with a likely
missing spelling near the parse frontier. Printed type-line errors report the
unfamiliar portion of the type line. The native source export also accepts a
declaration file with `--custom-vocabulary PATH`.

```json
{"subtypes":[{"domain":"Creature","name":"Aetherwright","plural":"Aetherwrights"}],"counters":["lumen"]}
```

Context binding and spelling metadata remain separate. Retained text, labels,
JSON key order and debug names cannot act as hidden semantic operands.

A resolving attachment reference first identifies the host in the attachment's
current applicable view. If the attachment has left its expected public zone,
read its last-known view. A departed attachment can have no host. Any host
identified this way retains its own incarnation, and a second attachment hop
can read a live relation. This resolution reference leaves static selectors
and trigger matching in their own views. Separately printed damage triggers
for the source and recipient remain distinct when one event can satisfy both.

For combat damage grouped by recipient, `EventAmount` is the total damage
dealt by the qualifying sources to that recipient in the event. A count of
those sources instead uses `Damage(Source)`. A subsequent test of cards
milled this way uses the mill result independently of either quantity.

Movement continuations inspect the stated arrival and the original object
independently. Choosing a payment, reaching an instruction, and actually
moving an object have separate receipts. A reference to the last card exiled
by a linked ability is fixed by the latest successful exile occurrence.
If that incarnation leaves exile, the reference stays empty even if older
cards are still exiled. A last-matching linked exile reference filters the
incarnations still in exile before applying the exile order. It can therefore
read an earlier matching card after a newer exile.

For a choice of one from a pair of targets with a common controller,
`ChooseObjects` offers the legal targets. A single selection gives the
sacrifice its `Selected` objects and the follow-up its `Unselected` objects.
If nothing was chosen, “the other” has no referent. Preventing the sacrifice
does not change the choice.

When a mandatory look precedes a once-per-turn offer to cast the card,
`LookAt` supplies the observation to `PlayCards`. Only the cast belongs
inside the optional `PlayersDo`. Looking and declining to cast leave the
offer available for a later trigger that turn.

A mana replacement selects all units, colored units, or one concrete type in
one pending production event. An output production is evaluated per selected
unit. A color substitution retains the selected units' quantities and
applicable spending restrictions. Both forms retain the other units.

`PlayCards` uses the same terms for ordinary and qualified instructions to
play during resolution. A continuing `PlayPermission` keeps its origin zones,
optional terms, cast effects and counter payment on one permission instance.
Its cast effects apply only to casts through that instance. A trigger on use
of the permission pairs an `Event` and a `Program` in `terms.effects`. The
event supplies the program's subjects. `Spell(Cast)` checks the announced
spell, including any written filter. `Player(PlaysLand)` covers land plays,
and `Player(PlaysCard)` covers either action. The permission's own action
and limit apply independently. When two exile moves feed one permission,
their arrivals share that limit.

“You may cast that card this turn” grants a permission through end of turn
with ordinary timing. A free cost and a replacement for the spell going to
a graveyard belong to that permission. The same replacement can also apply
to an immediate cast during resolution.

The card query selects the original cards. A restriction on the spell's
mana value belongs in `terms.cast_filter`, which checks each proposed spell
with its chosen face. A later move of the uncast card uses the original
result and checks that the card remains in exile.

A `Caused` event makes the causing spell or ability available as
`EventStackObject` inside its nested event. This lets a shuffle require the
cause's controller as the shuffling player. When a spell gains control of an
opponent's targeted permanent, a later “that opponent” in the same sequence
reads the target's controller as of `ThisSpellCast`.

A per-player target count applies separately to each eligible controller.
`Exactly(1)` requires a target from every controller with a legal choice.
`UpTo(1)` permits skipping one. An explicit “up to” in a search or a
selection also permits choosing zero, even when enough cards are available.

A control condition counts matching permanents in a battlefield query scoped
to the named controller, then compares that count to its threshold. The
controller is resolved before the query binds its candidate. Plain keyword
grants use `GrantKeyword`. Conditional, decorated and other granted abilities
retain their own ability nodes.

Literal subtype additions and removals operate on subtype identities, and
replacement records the affected domain, including creature types. Clearing a
subtype domain is an explicit edit. A chosen land type is resolved from its own
operand. The all-creature-types change uses the rules' creature-type universe.
Copy exceptions share the literal subtype edit and apply it to copiable values.

An explicit doubling uses `Change::DoubleStats`. The change names power,
toughness or both and carries a nonnegative repetition count. For each
affected creature, the signed adjustment to each selected stat is its
value at resolution times `(2^times - 1)`. Doubling −1 gives −2. A calculated
+X/+0 with X equal to that power stays a `Pump` and grants zero in that case.
Schema 247 and earlier used the same bonus for both wordings. Migration
preserves that bonus. Reparse the original text to recover explicit doubling.

One base characteristic change can set power, toughness, or both. Omitted
operands leave that characteristic alone. One damage operation from a source
has a required first recipient group and amount, and may have additional
groups in the same simultaneous event. Each group keeps its own amount,
recipients and optional damage rider. A pending damage change can prevent
all damage, up to an amount, or all but an amount. Canceling an event does
not count as prevention. A replacement may change its event only in a way
that every event it applies to can change: a coin flip has no destination. A
redirect changes the recipients of all or up to a stated amount of pending
damage. That cap applies per event, independently of the replacement
effect’s total budget.

Bargain specializes the spell into a `CostBranch` when paying the cost changes
the targets announced as the spell is cast. Both programs keep the unconditional
instructions. Each announcement retains the targets its program needs, including
the dependencies of other targets. Shared targets and separately triggered
abilities keep their ordinary bargain tests.

Gift spell text specializes one bound spell into promised and unpromised
resolution branches, each with its own target announcement. The gift recipient
remains GiftedPlayer, independently of the caster and other targets. Only pure
promise predicates are projected; remaining conditions and descendant ability
frames keep their identities. Permanent gift headers retain their separate
entry/trigger abilities. A bare gift header beside an independent root spell
cannot represent the spell's promise alternatives. See [Gift branches](docs/gift-branches.md).

Own-spell Source.SpellX queries with current-or-last-known information lower
to AnnouncedX, consistently with that spell's other casting amounts. This
typed frontend normalization excludes costs, independent abilities, deferred
programs, other objects and captured or historical values. Numeric conditional
operands retain their actual words and complete where-definition. See
[numeric thresholds](docs/spell-x-thresholds.md) for the scope contract.

Abilities added by a copy exception belong to the copied holder. Token copies
introduce a holder even during the creator's entry; an own-source entry copy
retains its existing source. Literal exiled-card references in an activation
body name its one proved singular exile-payment receipt, with its actual cost
address. They do not select an arbitrary persistently linked card. A proved one-object
activation exile receipt also measures its properties as that card, consistently
with ordinary singleton movement receipts. See
[copiable abilities and actions](docs/copiable-abilities-and-actions.md).

An optional-cost unpaid event occurs only when a presented opportunity to pay
the matching cost closes unpaid, including a declined, impossible, or unsuccessful
payment. The event binds the offered player and excludes compulsory costs and
hypothetical offers. Triggered abilities wait for the usual opportunity to
be put onto the stack, even if the decision occurs during another action.

Optional payment batches gather every stated choice in APNAP order before
applying the payments and decline actions together. Repeated offers reserve
already selected cards and permanents. A follow-up checks acceptance even if
the chosen damage is prevented. An explicit repeat process still resolves one
round before asking for the next. Object payment allocation can restrict each
offer to the controller in a retained object view, so Stench of Evil can
count unpaid lands by their former controllers in one damage phase.

Channel grants a repeatable special action at mana-ability times. Its
life payment is outside spell and ability activation costs. The mana
retains the source of the granting effect.

Counter placements offered as resolution payments use the native counter cost
and the actual payment receipt. Payer and counter recipient remain independent;
ordinary optional placements retain their separate program form. The shared
cost composes with retained animations and prints their current operands. See
[counter payments](docs/counter-payments.md).

Bagel Valley applies its subtype effect to the permanent that actually receives
its everything counter, while that permanent retains an everything counter.
When the recipient is both a creature and a land, this grammar models the land
branch only, following the distinction on Omo, Queen of Vesuva. This is an
implementation choice for the event card's parenthetical. Printing preserves
its original wording.

Shared-subject static clauses have two to five arms. A scalar self or
attached subject fills only each arm's immediate affected-object slot. Each
arm retains its own controller test, changes, and any granted ability's
holder. For keyword grants to a shared population, each arm conjoins one
local quality with that population. Printing proves that every arm can use
the same scalar subject or ordered conjunction of filter terms. The filter
inverse tries every such split within the ten-conjunct bound, and verified
printing still reparses the finished clause.

Preserve distinctions among:

- source, granting object and ability holder;
- actor, controller, owner and chosen player;
- target identity, event subject, result receipt and current zone incarnation;
- payment choice, successful payment and its before/after object reference;
- live quantities, captured quantities and per-object or per-player scope.

A target slot's chooser selects its targets and announces any distribution
declared on that slot. The target filter independently determines eligibility.
Grand Ossuary binds both to the controller of the dying event subject.

An exact total and a `DistributionUpTo` limit both bound the number of
targets, with at least one unit per chosen target. Only the latter lets the
chooser announce a smaller total. In player target restrictions,
`AtAnnouncement` tests its inner set only at announcement. The other
members of an intersection still apply at resolution.

In spell history, `SameCard` follows a physical card across zone changes.
The spell predicate resolves its reference in the enclosing scope. A
`Filtered` event's condition reads the historical event subject. This
distinguishes casts of one commander by anyone from casts of all commanders
by one player.

A shuffled library move with `ShuffleExcluding` moves and shuffles in one
action. Its exclusion holds the unselected cards out of the shuffle for
their own destination, including when the search also covered a graveyard.

`MoveArrivalFrom` matches a grouped movement receipt by the departing object's
identity and projects its first arrival in the requested zone. Delayed returns
require that arrival to still be in exile. The other cards are live exile
arrivals from the same receipt, excluding the primary arrival. An attachment
return uses the primary card's actual battlefield arrival as its host.

`ChoiceCount::AtLeast` supplies the minimum for a value choice. The available
values supply the upper bound. A choice of a color or colors requires at least
one of the five colors, including when the surrounding action is optional.

Physical card actions declare the acting player, the card or fragments being
handled, and any measured constraints. Resolution can read full turnovers,
landing orientation, and which permanents an action touched or landed on from
its scoped receipt. The grammar validates these actions and receipt references.
An execution backend decides whether and how to supply the physical outcomes.
A full turnover is a 360° rotation that turns the card over. Throwing torn
pieces means one toss from the specified horizontal distance.
[Unhinged FAQ](https://magic.wizards.com/en/news/feature/unhinged-faqtiwdawcc)
[Unglued FAQ](https://magic.wizards.com/en/news/feature/unglued-qas-questions-asked-sometimes)

A physical entry modifier applies the flip or throw to the pending entrant.
An immediate post-entry continuation uses the flip receipt and the new
battlefield incarnation for any return to hand. A triggered ability can read
the contact snapshot of its matched entry, including contacts in flight.
The contact set is empty when the entry had no physical action.
[Unfinity release notes](https://magic.wizards.com/en/news/feature/unfinity-release-notes-2022-10-07)
[Unstable FAQ](https://magic.wizards.com/en/news/announcements/unstable-faqawaslfaqpaftidawabiajtbt-2017-12-06)

Becoming an Aura enchantment uses `SetCardTypes([Enchantment])` and
`SetEnchantmentTypes([Aura])` in the same continuous effect. Each subtype
replacement applies within its type family. The ability lost, enchant
restriction, and duration remain explicit parts of the effect.
[Comprehensive Rules 205.1a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)

Canonicalization may remove irrelevant ordering and identifier spelling only
where the schema defines equivalence. It may not replace identity, change scope,
weaken predicates or turn an unsupported structure into agreement.

A negated object-bound condition compares in one form: `ObjectFilter::Not(Condition(c))`
is `Condition(Not(c))`, since both evaluate `c` once for the same candidate. Only
comparison merges them; each prints from its own form. Selection encodings and
arbitrary live versus observed card references remain distinct. An adjacent
one-card library Reveal and If can use the observation in the first Move of a
pure branch only when the condition already consumes that same observation and
the moved query is exactly the producer's query. Intervening effects and independent
ability frames invalidate the proof; it never escapes the branch join. The print
inverse reconstructs its query from the current producer operands and verifies
the reparse. See [the bounded producer proof](docs/reported-issues-20261116.md#producer-consistency-with-scope-proofs-33)
and [the earlier producer forms](docs/reported-issues-20261115.md#producer-normal-forms-29).

A sole-use scalar capture immediately before a pure Snapshot pump may be inlined:
that effect evaluates both stat operands when it resolves, with no intervening
state change. Count every typed result use, including delayed program captures.
Keep captures used later, nonlocal or choice-dependent expressions, live effects,
and enclosing abilities with descendant Ability scopes. Invalid operands must
remain invalid, and cloned identifier leaves retain their source provenance.

The same pure-read proof applies to a sole-use capture immediately before an
audited atomic parameter read, including a single token's creation stats. A
direct maximum-one choice also equates its first After result reference with
the recorded selected set. Scope, count, timing and printing restrictions are
specified in [the immediate scalar and singleton contracts](docs/scalar-and-singleton-normal-forms.md).

An exact, unrestricted activation cost input naming only its Source can compare
as Source when its directly addressed sacrifice or exile component proves that
original identity. Performed/After histories, choices, nested payments and other
ability frames stay distinct. See [the bounded source input proof](docs/source-input-normal-form.md).

An event's distinguished object also compares as Source when its matching filter
proves that identity and its grouping supplies the singular role. This bounded
proof preserves event headers, ability scopes and identifier origins; see
[source event subjects](docs/event-source-normal-form.md).

A universal player loop containing only one unrestricted fixed mana action can
use AddMana(All) when its result is unobserved. The actions are simultaneous in
both forms. Keep loops with choices, dynamic amounts, restrictions, ordering or
observed results; preserve invalid duplicate bindings and undeclared operands.
The moved effect retains its result identity and source provenance.

Positive fixed literal mana in one production uses totals by color. Repeated
units and nested literal bundles have the same meaning as one amount per color;
choices, dynamic values, chosen colors, zero amounts and overflow are excluded.
Printing can remove one unit at a time in every available color order, so keys
retain exact symbol order while edited counts print from their current values.

A trailing mana spending sentence qualifies one explicit mana clause, including
its optional choice or both arms of a conditional replacement. The structural
lens accepts only single-instruction Programs of AddMana, Optional and If;
it preserves deciders, recipients, conditions, mana operands and result IDs.
It refuses other actions, scopes, sequential programs and prequalified leaves.
The inverse requires the same nonnull restriction on every alternative before
removing it for the shared sentence. Both directions bound bytes, nodes, depth
and producer count.

Alternative CastSpell payment predicates normalize to one CastSpell with
alternative ObjectFilters. Only nonempty Either lists containing exclusively
CastSpell arms qualify. Mixed payment actions and ability source domains remain
distinct. Whole filters and their typed ID origins move intact after their
single canonical visit. Singular spell phrases can share one cast verb; their
filter union inverse enumerates every nonempty partition, bounded to ten filters,
so exact wording and edited operands do not depend on the original grouping.

A named player's next untap step fixes both the permanent rule's step-player
predicate and its expiration window. Controller-following wording keeps its
separate controller-based rule and duration. A narrow canonical proof can replace
ControllerOf(Affected) with AbilityController only for one Skip rule over a live
current battlefield population explicitly controlled by AbilityController,
with DuringNextUntapStep(AbilityController). Snapshot/fixed or unfiltered pools,
other players/windows and more than 64 conjuncts do not prove that implication.
The replaced roles contain no typed IDs; all other operands and origins remain.

Post-destroy characteristic tests retain the original target, including its
last-known characteristics when appropriate. A performed-action Before receipt
can be empty when destruction fails; it cannot substitute for attempted input.
Direct least-power destruction computes the minimum over the complete printed
population before excluding indestructible choices. An independently instructed
choice keeps its own printed eligibility.

An entering exile instruction is an effect that does as much as possible, with
an explicit completion test; it is not an indivisible payment. Completion and
"exiled this way" quantities use recorded After arrivals filtered by Exile.
Matching a transition's recorded arrival incarnation differs from querying
current zone membership: a replacement redirect does not count, and later
movement cannot erase a recorded exile arrival. Real costs retain their payment
contracts.

A continuous effect on one card target outside the battlefield affects that card
only while it stays in the zone it was targeted in: `@zone_card_members` keeps
that zone on the affected set, whichever production created the effect. Moves
keep the bare target, so "in" and "from" spell the same graveyard target.

All-player shuffle-then-draw wording retains two phases: finish every shuffle,
then bind each drawing player and count that player's Before movement receipt.
Do not use the aggregate total for every player or interleave shuffle and draw.
A separate recipient, such as a mill target, does not redefine the performer of
an ordinary single-player receipt.

When a player puts one revealed card into hand and the other into the
graveyard, the choice ranges over the observation. The second move takes
the remaining observed cards still in the library. A subsequent condition
can inspect the hand move without changing either move.

Positive reveal conditions count matching observed cards. A nonland branch
negates the type filter inside the observed population; negating the existence
condition would incorrectly enter that branch when nothing was revealed.

An unqualified nonattacker test within an attack trigger uses the current
combat; explicit "this turn" history keeps its full-turn window. A distinct
continuous-control-since-turn-began exemption keeps its own timing contract.

An intrinsic, unconditional chosen-number power/toughness definition uses the
existing characteristic-defining classification and retains its symbolic
formula. It functions in all zones and applies in layer 7a. An undetermined
number uses zero without replacing the formula by a current value. The defining
grammar's context contract keeps ordinary setters, granted abilities and
conditional effects distinct.


A named player's most recent completed turn is HistoryWindow::LastTurnOf(player),
including multiplayer and extra-turn distinctions. It is empty before that
player's first turn, and differs from LastTurn and SinceLastTurnOf. A put-action
history event records the actor; entering under a player's control records the
controller. Reference preparation migrates an older export with the owned
frozen schemas, upgrading both parent and face headers explicitly. Epoch 190 is
the oldest saved AST schema accepted by the versioned reader. The owned model
and native outputs use the schema in the model pin.

`MovementOrder::By(PlayerRef)` names the player who orders cards at a library
position. The owner of the library and the player who chooses top or bottom
remain independent. `DestinationDefault` leaves ordering to the destination's
rules. A shuffled or randomly ordered destination cannot name an ordering player.

`SetShuffledLibraryDestination` names the player whose library the replacement
explicitly shuffles. The private-zone ownership rule independently routes the
moving object. The owner-directed destination keeps its existing wire shape.

Mana replacement choices retain their complete production, eligible concrete
mana types, full quantity and choosing player in `ReplaceManaChoices`. Plain
printed basic-land mana manifestations coalesce with the authoritative intrinsic
derivation; independently granted ability acquisitions retain their identities.

`CreatedWith` identifies the exact creating source incarnation, linked text and
ability acquisition; deferred programs capture that link when created.
`FromHistoryDestinations` applies its historical predicate at departure and
records the first public arrival. An object contributes only while it remains
in that destination; a later move cannot revive the link. `SacrificedAsEntered`
names the sacrifice associated with the exact entry and acquisition. See
[the schema-192 issue contracts](docs/reported-issues-20261116.md).

Recorded zone-constrained transitions, cumulative instantiated-shield receipts and
finite mana-cost spending permissions retain separate typed contracts. See
[the schema-193 receipt follow-ups](docs/receipt-followups.md).

An immediate choice from a completely revealed hand uses the observation
receipt, guarded by Hand and that same owner. The owned proof requires adjacent
Reveal/ChooseObjects instructions over the identical one-player whole hand;
partial observations, different hands and intervening actions remain distinct.
A copy action's lexical
other-population excludes the actual copied object, preserving explicit foreign
references. See [nonlegendary predicates and observed hands](docs/nonlegendary-and-observed-hands.md).

A plain exchange Spell may represent its distinct pair as one two-object target
group. The owned proof accepts only two required singleton slots with matching
target-free eligibility, an explicit second-object distinctness test and one
exchange action. Other target uses, metadata and program shapes remain distinct.
Continuous copy actions
also share native keyword/mechanic copy exceptions and preserve each addition's
ability scope. See [copy exceptions and exchange pairs](docs/copy-exceptions-and-exchange-pairs.md).

Literal copied names use SetName of their current string operand, separately
from retaining a runtime name. Current-ability copy additions keep their native
identity and compose with scoped keyword/mechanic additions, including indefinite
copies. Graveyard target qualifiers share one meaning across their supported
word orders. See [copy details and graveyard qualifiers](docs/copy-details-and-graveyard-qualifiers.md).

## Printing

Printing uses the current operands of an edited or synthesized IR. A saved
Oracle string cannot override a changed operand. Derivation and spelling keys
may preserve surface choices only when they still describe the current meaning.

Printed candidates pass semantic reparse before being accepted as verified
prints. Exact preservation of the original text is a separate gate. A
meaning-preserving canonical spelling need not be byte-identical to Oracle.

Guided inverse lookup checks list length and element tags before walking
pass-through parents. A pattern that starts with a function is indexed by
the root shapes its inverse can accept: a tag, a set of fields, a list or a
scalar. A value is offered only the ones its root could fit, and a value
carrying `$sym` is offered all of them. Unrestricted inverses with a root
hole can share their precomputed parent paths across values. Reuse records
include both those dependencies and the dependencies of excluded candidates.
Frontier diagnostics use the unfiltered index. A single print
request may remember failed spellings within explicit byte and count limits.
A new target or context gets a fresh verifier.

The default printer can compose two to eight simple conditional sentences
of a spell, trigger or activated ability. For triggers the first condition
follows its effect so it applies at resolution. A self-entry trigger
prefers that order throughout. Source-aware composition requires an empty
key and no card notes. After a failed narrow search it may also try
separate instructions or stretches of like abilities before widening the
search. Each assembled text must reparse in full against the supplied
source. Failure leaves the ordinary search available.

Independent spelling choices for abilities, nested scopes and modes retain
their original product order and candidate bounds. Inverse list matching
can borrow a range until its operand is needed. A conjunction split is
skipped when its first part cannot take the shape the split would have.

A beam cut reads the words of a derivation only while it could still be kept
or come before one that is. Each derivation is bounded by the likelihood of
its words, joined from shared parts, plus the worth of its choices; a broken
style rule only lowers a score. The cut keeps exactly what reading every
derivation would. Beam selection may also reuse complete summaries of
immutable derivation subtrees, preserving condition and ability identities
and the original overflow behavior. Traced and work-limited searches still
read every derivation and visit each node. Verification retries may share
parser and binding results within one fixed print request.

Closed literal ability declarations also expose a checked canonical inverse
view, derived from their sole `@sem` meaning. It preserves access to literal
wording after group flattening and result-ID normalization. Holes, symbolic
functions and dynamic token classes are excluded; matching still uses current
operands and verified printing still reparses the complete output. This is an
inverse view, not an AST or reference normalization. See
[closed literal printing](docs/literal-inverse-printing.md).

A declared `AllOf` list of two to four members also prints its canonical
conjunction when the declared pattern does not unify: the folded conjuncts,
`Any` and nested lists included, are dealt back out among the members in any
order, as `@and` does. It is a print-only inverse view; forward meaning is
unchanged and every text still reparses.

When the exact text is unreachable, the print frontier reports the furthest
target token any partial inverse derivation reached and the rules that failed
there, the counterpart of the parse frontier. `score --render` records it on
non-exact rows and `corpus.py print-gaps` clusters them.

## Display templates

Display attribution is opt-in. It uses the ordinary AST and a traced parse.
A source template belongs to one selected reading and retains the original
UTF-8 bytes. It identifies operands by guarded typed field and list paths,
using the source derivation as evidence. Equal readings may supply
additional provenance. Contradictory attribution produces an error.
Context binding can move a written operand into its owning announcement.
The output keeps that address and distinguishes a holder's own name from the
granting object's name or a protected proper name. Exact print quality is a
separate export measurement.

A source-less display template uses a bounded inverse and verifies from the
current operands. Contextual nodes print and verify in their owner. The
display format has its own version and the public AST enums stay exhaustive.
See [display templates](docs/display-templates.md).

## Validation inputs

`Cargo.lock` owns
the resolved dependency graph; `pins/model.json` records owned package names,
versions, paths, schema version and the immutable extraction origin. Model
crates are workspace members, without dependency patches or replacement
providers. Model changes are ordinary reviewed repository changes; downstream
consumers pin an immutable repository revision.

This repository keeps no reference lock and makes no local changes to reference
records. A comparison export comes from the MTGish fork, which owns reference
corrections. `tools/corpus.py` takes it only through the ignored local input
manifest, with its checksum, and migrates an older schema explicitly; no
implicit coercion is allowed. Keep downloaded corpora, reference exports and
build products out of Git.

The standard face export includes the four rules-defined Dungeon faces. Their
ordered rooms preserve the printed paths and use the same phrase grammar for
the room programs. `DungeonRoom` supplies the implicit room-entry trigger. The
Undercity record exports its Dungeon face at its original index and omits its
Initiative reminder reverse. The original source asset retains both faces.
Baldur's Gate Wilderness stays out of the standard population because it was
created for a special draft event and its Oracle record lacks room paths.

Vengeance is a spell subtype. Its reminder explains the alternate spell face's
graveyard-only casting and subsequent exile. The frontend checks that reminder
against the face's type line and preserves it alongside the spell's program.

An object payment allocation gathers disjoint commitments in APNAP order before
performing the payments. Its unpaid set retains original object identities.
A discard receipt retains each player's share and whether the discarded card's
characteristics were defined under CR 701.9c.

Corpus audits use an explicit allowed population and immutable input hashes.
Failures in that population may inform rule authoring and per-card diagnostics.
Reuse the smallest semantically complete phrase that covers the written form.
Normal builds and local regression tests need no corpus.

Report each gate separately:

- complete-input recognition;
- number of distinct readings and ambiguity/refusal behavior;
- structural IR agreement against an independently reviewed reference;
- valid printing and canonical semantic reparse;
- exact keyed preservation and exact default printing;
- independent grammar conformance and compositional coverage.

A complete grammar export is not recognition coverage. Both sides refusing or
being unsupported is not semantic agreement. Metrics must identify their input
population, preprocessing and denominator; prepared-text and raw-Oracle results
are different measurements.

## Rust and repository hygiene

Use safe Rust; `unsafe` is forbidden. Checked arithmetic and explicit numeric
domains preserve behavior across build profiles. Untrusted input must not reach
an unchecked indexing or panic path. Persisted formats use stable schema tags
and versions, not Rust layout, debug output or type-name conventions.

Keep one owner for each responsibility and one production model for fixtures,
custom inputs and ordinary parsing. Avoid duplicate implementations, dead
uncompiled modules, speculative abstraction and alternate success paths.

Rust files target at most 800 physical lines and have a hard limit of 1,500.
Functions target 80 lines and must stay within 200 lines and seven parameters.
Split files along responsibilities. Clippy enforces function limits, and the
repository structure check enforces the file limit.

Commit coherent changes. Keep source and reproducible fixtures in Git; keep
build caches, generated diagnostic output and full corpora outside it. Optional
upstream experiments use isolated checkouts, never another worker's active tree.

## Cycle time and checks

Group related grammar fixes before validating the affected phrase families.
Build diagnostic helpers once per Rust, lexical, model or toolchain change.
Reuse them for runtime syntax edits. `python3 tools/dev.py test` uses the same release
profile and CLI feature set, with no binary links. Keep one routine profile and
feature configuration instead of rebuilding a matrix at each checkpoint. Batch parse-only triage; print and reparse
the relevant changed cohort. Reserve full corpus audits for explicit checkpoints.

Required repository checks are formatting, tests, Clippy over all targets and
features, Python tool tests, model-pin verification and structure hygiene.
Changes to rules also run the affected family gates, including refusal and
edited-operand checks where applicable. Do not repeat broad checks after they
pass unless new changes or unresolved evidence justify the work.

## Performance evidence

Use immutable release binaries and inputs. Repeat and interleave comparable
runs and report medians, build profile, population and input hashes. Separate
grammar load, parse, print, reparse and corpus I/O. Report structural work
counters alongside elapsed time; retain CPU, allocation and memory evidence
when investigating a bottleneck.

Allocation instrumentation uses a separate build. Its timings are not comparable
to uninstrumented timings. Quick opt-level-1 diagnostic builds are for iteration;
performance comparisons explicitly optimize the frontend. Optimizations must
preserve meanings, refusal and ambiguity behavior, context binding and spelling.
