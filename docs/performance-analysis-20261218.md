# Rules, Wasm size and speed, 2026-12-18

Review of 0.22.4 (`85302670`). The three goals are less coupled than they
look. Wasm size is mostly serde code, not grammar. Run time is mostly
printing, not parsing. Rule count mainly affects load time, memory and
maintenance. A trie-based parser would speed up the part that is already
cheap. The compilation work that pays off is a precompiled index table and a
lexicon trie for the literal vocabulary.

## Measurements

### Grammar shape

The compiled table holds 34,413 named rules and about 61,000 alternatives.
Rule usage over the 34,896 released faces:

| Faces using the rule | Rules |
| --- | ---: |
| None | 3,487 (1,288 of them subtype vocabulary) |
| Exactly one | 19,137 (56%) |
| 2–19 | 8,806 |
| 20 or more | 2,983 |

Literal words make up 74% of the symbols on the right-hand sides
(202,861 literals against 72,000 rule references). 8,101 rules are pure
literal sequences. A single-face rule has a median of five literals, and
17,409 of the 18,703 single-face definitions carry their own `@sem`. The
grammar is largely a phrasebook of card-specific templates.

Grouping rules whose structure is identical after abstracting literal words
and `@sem` constants puts 8,528 rules into 1,370 shared shapes. Turning each
shape into one table-driven rule would remove 7,158 declarations. The largest
groups are lexicon entries: subtypes (1,280 and 605), counter names (245),
card names (191) and constant reminder phrases (533 and 304).

### Native time and memory

These timings come from the immutable 0.22.4 release binaries running on one
thread over every tenth source record (3,477 faces). They are medians of
three interleaved runs. The machine had other load, so read them as
approximate.

| Phase | Median | Peak RSS |
| --- | ---: | ---: |
| Load from compiled table | 2.17 s | 354 MiB |
| Load from EBNF source | 2.61 s | 438 MiB |
| Parse | 2.9 ms per face | 488 MiB |
| Print and verify | 43.5 ms per face | 510 MiB |

Printing costs 15× parsing. Parse work is flat:
- The median face takes 561 steps, the 99th percentile 1,988 and the worst 6,159.
- The heaviest 1% of faces account for only 3.6% of all parse steps.

Earlier profiles attribute 55% of print time to the renderer and 28% to
reparse and binding. Value cloning and allocation account for about 30% of
self time. One reparse is about 6% of a typical face's print time.

### Wasm module

I built the 127-rule guarded prototype (`examples/guarded-wasm`) with its
release profile (`opt-level = "z"`, fat LTO, one codegen unit) and symbol
names kept, then attributed code bytes by function name.

| Code | Bytes | Share |
| --- | ---: | ---: |
| serde instantiations for the custom `Value` codec | 4,305,809 | 40.5% |
| serde buffered `Content` for internally tagged enums | 2,794,361 | 26.3% |
| `oracle_ir_grammar` logic | 1,387,451 | 13.0% |
| `oracle_ir_contract` logic | 619,898 | 5.8% |
| `core` and `alloc` | 630,839 | 5.9% |
| `oracle_ir` logic | 390,399 | 3.7% |
| `syn` and `proc_macro2` | 230,389 | 2.2% |
| Other | 284,598 | 2.7% |
| **Total code** | **10,643,704** | |

The data section is a further 2.98 MB. It includes:
- the print model and weights (790 KB of text);
- the IR source text that `Schema::of_ir()` parses with `syn` at runtime;
- the frozen schema descriptors.

The largest single functions are `Deserialize` impls for `Operation`,
`KeywordAction`, `EventSpec`, `Ability`, `Condition` and `Expr`. Each is
compiled two or three times: once through serde's `ContentDeserializer`
(the cost of `#[serde(tag = "kind", content = "args")]`), once through the
custom `Value` decoder, and once for encoding.

Earlier measurements (`.cache/size-goal`, `.cache/handoff-wasm`):

| Module | Raw | Brotli |
| --- | ---: | ---: |
| Full grammar, xz table | about 12 MB | 3.5 MB |
| 127-rule slice | 11.7 MB | 2.1 MB |

The full table itself is about 1.1 MB compressed in every format tried. The
full table takes 4.8–7.7 s and about 270 MiB to initialize in Wasm, against
70 ms for the slice.

## Would a trie or automaton parser help?

### What already exists

The parser is a memoized generalized packrat parser. It already has:
- start tables with one token of lookahead;
- a shared terminal-prefix trie;
- precomputed constant literal reads;
- 128-bit required-token masks, which cut parse steps from 259M to 23M.

The syntactic search is already a small part of the cost.

### Why a full automaton doesn't fit

Several things block replacing the search with a single DFA or LR automaton:
- **Every reading:** the parser must return every distinct reading, so values are built during the parse.
- **Refusals:** semantic refusals in `@sem` prune derivations. A syntax-only automaton would over-generate.
- **Positions:** values record token positions, so memoized results are specific to a position.
- **Table size:** with 34,000 rules, LR or Earley tables would be very large.
- **Generated code:** one Rust function per rule would make the Wasm code larger, the opposite of the size goal.

### Where compilation does pay off

1. **Precompiled index table.** The compiled table is JSON of rules. Loading
   it reruns `grammar::initialize`, which rebuilds nullable sets, start
   tables, the prefix trie, token requirements, inverses, the print index and
   word tables. Serializing those indexes in a binary layout with interned
   word ids would make load mostly a copy. This attacks the 2.2 s native
   load, the 5–8 s Wasm initialization and the 354 MiB resident set.
2. **Lexicon trie.** The pure-literal rules and the literal-to-constant shape
   groups can become typed lexicon tables: phrase → constant, per category.
   One trie per category would replace thousands of rules. This serves rule
   count and load time directly. Start tables already index these
   alternatives, so the parse speedup would be modest.
3. **Interned terminals.** Terminals still compare strings (`parse.rs` and
   `literals.rs`). Interning words to `u32` once, at compile time, is cheap
   and helps every parse step.

## Levers by goal

### Wasm size

1. **Replace the derived serde conversion between typed IR and `Value`.**
   Typed IR is mostly used to validate and canonicalize. A schema-driven
   converter that walks the frozen schema descriptors would be one
   non-generic interpreter instead of thousands of instantiations. A compact
   custom derive that writes against `Value` directly would also work.
   Either removes the `ContentDeserializer` buffering. This is the single
   largest lever: up to 7.1 MB of the 10.6 MB of code. It should also help
   parse speed, because every candidate is serialized to typed IR,
   re-serialized and compared.
2. **Build the schema at build time.** `Schema::of_ir()` parses the IR's own
   Rust source with `syn` at runtime. `oracle-ir` already has `syn` as a
   build dependency, so generating the schema there would drop `syn` and the
   embedded source text from runtime builds.
3. **Feature-gate EBNF source loading out of compiled-only builds.** That
   removes `tabnas`, `regex` and `aho-corasick`.
4. **Store the print model in binary form inside the table.**
5. **Add `wasm-opt -Oz` to the build.** Earlier trials cut raw size by about
   30% but Brotli size by only about 1%.

Removing rules can save at most about 1.1 MB compressed, the size of the
whole table.

### Speed

Print is 15× parse, so most runtime gains are on the print side:

1. **Score incrementally.** `scored` rescans each derivation's token rope at
   every cut: 45.9M tokens read for 1,536 faces. Trigram scores are local,
   so a derivation can carry its boundary tokens and partial score, and joins
   can combine them in constant time.
2. **Lazy k-best search** (cube pruning) instead of building cap×4 candidates
   and sorting them.
3. **Cut allocation.** Intern or arena-allocate printer values and share
   subtrees by id. Value clones account for about 30% of self time.
4. **Let keyed prints reuse unkeyed subtrees** by applying the key as a score
   instead of a hard filter. Today any subtree that consults a keyed rule is
   excluded from the face memo. This changes scorer behavior, so it needs
   its own validation.
5. **Prune earlier on agreement and antecedents.** 117 rules still carry
   agreement alternations that double a card's candidates.

On the parse side:

1. **Turn the prefix trie and shared memo on for whole-card parses.**
   `parse_card_surface` always excludes `line_station_explicit` with a
   disabled-rule set (`src/engine/card.rs`). Any disabled-rule set turns off
   the prefix trie (`src/parse/prefix.rs`) and the cross-candidate memo
   (`src/parse.rs`). So every card parse and verification reparse runs
   without them. The prefix trie alone cut parse time by about 17% on the
   fixed 26-face sample. Precomputing which spans touch the excluded rule
   would restore it.
2. **Intern terminals** (see above).
3. **Fuse binder passes.** About 60 passes run over owned `Value`s per
   ability. Pronoun candidates still multiply as 3^n.
4. **Hash-cons the value arena** and stop re-importing constant patterns on
   every fill.

### Rule count

1. **Lexicon tables** for subtypes, counter names, card names, keyword and
   reminder constants: about 7,000 declarations.
2. **Review the 2,199 unused non-vocabulary rules by family.** Zero corpus
   use is not enough to remove one: fixtures and supported language still
   need a replacement path or a reason.
3. **Shared typed templates** for families with one changing operand. The
   2026-12-12 analysis identifies the first 93 spell constructions.
4. **Retire single-face rules** into compositional constructions over time.
   This is most of the grammar, but it is limited by semantic review. It
   improves maintenance and load time more than speed or Wasm size.

## Recommended order

| Order | Change | Goal it serves | Effort |
| --- | --- | --- | --- |
| 1 | Prefix trie and memo for card parses; interned terminals | Parse and reparse speed | Small |
| 2 | Build-time schema; gate out `syn`, `tabnas` and `regex`; `wasm-opt` in the build | Wasm size | Small to medium |
| 3 | Schema-driven `Value` conversion in place of derived serde | Wasm size, parse speed | Medium to large |
| 4 | Binary precompiled index table | Load time, Wasm init, memory | Medium |
| 5 | Incremental scoring, lazy k-best, printer allocation | Print speed | Medium to large |
| 6 | Lexicon tables, then template sharing and retirement | Rule count, load time | Ongoing |

The first round of step 6 is recorded in the
[cleanup analysis](grammar-cleanup-analysis-20261219.md#what-was-done).

Measure each step with immutable release binaries, interleaved runs and
medians, keeping load, parse, print and reparse separate. Use the same
per-crate attribution for Wasm code size. Steps 3 and 4 change wire and
table formats, so verify byte-identical readings and prints across the full
population.

## Progress

Each step below was verified over the full population of 34,896 faces with
the reviewed 0.22.4 table: every outcome row and every print reading is
identical. Where a step changes no candidate list, the parse work counters
are identical too.

1. **Prefix trie and memo for card parses.** A prefix never crosses a rule
   reference, so a disabled-rule set cannot occur inside one. Shared memo
   entries record the disabled set they were read under. Parse got 8%
   faster and print 4% faster (opt-level 1, three interleaved runs). Parse
   profiles do not show `terminal()` as hot, so interning terminals is
   deferred.
2. **Faster index builds at load.** Single-alternative rules (29,943 of
   34,413) answer start lookups from their rule's FIRST set, as a bitset when
   large, and wrappers share their child's set. This replaces 2,339 dense
   arrays (9.8M entries). List-bound sweeps skip rules whose inputs have not
   changed since they were last evaluated; a digest of every rule's bounds
   is unchanged. Read masks hash terminals once. Load fell from 2.54 to
   1.54 s and peak RSS from 355 to 333 MiB (nine interleaved runs at
   opt-level 3). Start tables went from 542 to about 280 ms and list bounds
   from 449 to about 270 ms.
3. **One cached schema.** Binders, display paths and migration had four
   separate caches, each parsing the IR source at run time. They now share
   the contract's canonical schema.
4. **Schemas read at build time.** `oracle-ir`'s build script reads its own
   declarations into the current, authoring and source-vocabulary tables.
   At run time they are decoded, and no build parses Rust. `syn` and
   `proc-macro2` leave the Wasm module: code fell from 10.64 to 10.37 MB.
   The contract no longer depends on `syn`, `quote` or `proc-macro2`, and
   `ron` and `bincode` became test-only dependencies.
5. **Binary table with prepared indexes.** Compiled tables are a bounded
   binary format with one string table, in place of JSON. They also carry
   the inverses and list shapes, which decode in a tenth of the time they
   take to build. Every reference a decoded index makes is checked, and a
   corruption test loads 800 damaged slices without a panic. Start tables
   and the print index are rebuilt: storing them made the Wasm module
   456 KB larger (Brotli). The print index saved only 40 ms of Wasm
   initialization for 292 KB. Start tables now build in 120 ms instead of
   280 ms: alternatives that start with the same rule share one expansion of
   its FIRST set, and large sets are ordered through their bitsets. The
   print index reads inverses from both maps instead of a merged copy.

   | Measure | JSON table | Binary table |
   | --- | ---: | ---: |
   | Table, raw | 27.9 MB | 6.6 MB |
   | Table, xz | 1.13 MB | 1.11 MB |
   | Native load, decode | 371 ms | 226 ms |
   | Native load, index build | 923 ms | 424 ms |
   | Wasm module, Brotli | 3.44 MB | 3.42 MB |
   | Wasm initialization | 2,668 ms | 1,480 ms |
   | Wasm linear memory | 234.6 MB | 158.9 MB |

   Native phases are medians of five runs at opt-level 3; Wasm rows are
   medians of five interleaved runs. Warm parse and print are unchanged.
   Decoding rules is now the largest load phase, about 150–190 ms, mostly
   allocating strings and values.

6. **Generated `Value` conversions.** `oracle-ir`'s build script generates
   tree conversions for every declared type from the declarations the serde
   derives read, and refuses serde attributes it does not reproduce. Typed
   conversion in the contract and the frontend goes through them; serde
   remains only for records without IR, such as reports and schema
   descriptors. Card surfaces hold typed abilities, so they declare the same
   conversions with `tree_codec!`: one serde decode of a surface had kept
   6.4 MB of serde code in the module. A test compares both codecs on every
   fixture record and more than 20,000 mutations, and all 34,885 corpus cards
   that both accept read alike and write byte-identical JSON. The full
   corpus is identical, work counters included.

   | Measure | Derived serde | Generated |
   | --- | ---: | ---: |
   | Wasm code section | 10.41 MB | 4.43 MB |
   | Wasm module, raw | 14.28 MB | 8.18 MB |
   | Wasm module, Brotli | 3.42 MB | 2.53 MB |
   | Wasm compile | 60 ms | 30 ms |
   | Wasm warm parse / print | 9.5 / 14.2 ms | 9.1 / 13.8 ms |
   | Native `native-export` binary | 117.5 MB | 84.5 MB |
   | Native parse / print instructions | 39.37 / 161.67 G | 39.54 / 161.62 G |

   Wasm rows are medians of five interleaved runs; Wasm initialization is
   unchanged at about 1.48 s. Native work is unchanged: the conversions are
   not where native time goes.

7. **Printer caches for large faces.** Print time per reading is skewed: in
   1,158 readings the median is 22 ms, the slowest 58 take 35% of the time,
   and Triumph of Gerrard alone took 2.5 s. All but 10 of 1,170 card
   enumerations succeed at the first beam width, 8, so a wider beam is not the
   cost. Slow faces are slow for one of two reasons.

   - *Search.* A slow face visits 40,000–72,000 rule and value pairs (median
     3,900), and about 60% of them fail to unify. The 853 rules whose `@sem`
     starts with a function, such as `@entering_controller(...)`, index as a
     root hole, so the discrimination net offers them for every value. A few
     constructions multiply: Gerrard's saga reminder line takes keyword
     explanations from chapter III. `line_two_contextual_claims` finds 1,824
     ordered claim pairs over 65 nodes, and their 56,064 full-line derivations
     are two-thirds of everything the face ranks.
   - *Verification.* Rare: 1,060 of 1,170 enumerations read their first text
     back. Magus of the Unseen reads its 120th. The printer does not track
     antecedents, so higher-scored texts say `it` before anything is
     introduced, `that creature` for an artifact, or introduce the target
     twice. Binding the readings of the 119 rejected texts takes half its time.

   Four exact caches cut the search's constant factors.

   - Value digests are built from field digests and kept per shared record.
   - Style scores are kept per text and context within a render.
   - Reminder claims are walked once per ability.
   - Holes that keep their value's context no longer copy it.

   The full corpus is identical.

   | Measure, 1,158 readings, one thread | Before | After |
   | --- | ---: | ---: |
   | Print time, total | 46.8 s | 32.1 s |
   | Median / 90th percentile reading | 22.5 / 81 ms | 15.9 / 53 ms |
   | Slowest reading | 2,451 ms | 1,246 ms |
   | Instructions / cycles | 161.7 / 129.2 G | 125.1 / 99.3 G |
   | Wasm print verified (Beza) | 13.84 (18.09) ms | 13.25 (17.38) ms |

   The Wasm sample faces are small, so they gain less. Next steps for slow
   faces:

   - Give root functions an index path where the function keeps its
     argument's shape.
   - Limit paired reminder claims to distinct claims in mention order.
   - Let the printer track antecedents, so that unreadable references are
     never generated.
8. **Root shapes for function patterns.** This is the first next step above.
   A pattern that starts with a function now says which root shapes its
   inverse can accept, derived from its arguments: a tag, a set of fields, a
   list or a scalar. Some examples:

   - `@entering_controller` takes only a `Replacement`.
   - A label or reminder wrapper takes a `WithPresentation`, or whatever its
     ability takes.
   - `@where` takes what its body takes, since only inner operands are
     abstracted.
   - `@and` takes a conjunction, `Any`, a scalar, or whatever one of its
     arguments takes.
   - A transparent scope takes what its argument takes.

   517 rules now carry shapes, and a value meets only those its root could
   fit. A value carrying `$sym` still meets all of them. The walk from a
   value's candidates up to their pass-through parents is cached by candidate
   set: one thread looked up about 7,000 distinct values but only 1,300
   distinct candidate sets. `@entering_controller` also matches its argument
   before it runs the native bind.

   To check soundness, a scratch build unified every skipped rule with every
   value looked up while printing the sample: 1.65 billion pairs over 3.54
   million lookups, and none fit. The full corpus is identical.

   | Measure, 1,157 readings, one thread, opt-level 3 | Before | After |
   | --- | ---: | ---: |
   | Print time (median of 3, busy machine) | 36.8 s | 33.0 s |
   | Instructions | 128.0 G | 117.5 G |
   | Cycles | 102.8 G | 93.8 G |

   This item first said that lazy k-best and incremental scoring cannot keep
   prints exact. That holds for forms that add in another order or trust the
   score to fall over joins. Item 9 has the exact forms.
9. **Exact lazy beam cuts and fewer allocations.** A beam cut needs only the
   derivations it keeps, in order, but it used to read the words of every one.

   - *Incremental scoring, as a bound.* A join changes only the likelihood of
     the two words after it, so a text's likelihood joins in constant time
     from parts that many derivations share. That sum, plus the worth of the
     derivation's choices and an allowance for rounding, is the most it can
     score: a broken rule only takes away. Keeping exact scores up to date
     at every join would cost more. It would read 60 million tokens on the
     sample, against 32 million read for texts not scored before.
   - *Lazy k-best.* Derivations are read best bound first. One is settled
     once no unread bound reaches its score, and settled ones are chosen by
     the unchanged rule. Reading stops when the beam is full and no unread
     derivation could bring a new production, or the first text that passes
     over a better word for the card. A simulation on the sample showed that
     stopping on the bound alone saves 7% of reads, since 89% of cuts never
     fill the half of the beam kept for distinct productions. Also checking
     which productions are left saves 47%.
   - Bounded and traced searches still read every derivation in the original
     order, so work limits and print dependencies do not change.
   - *Allocation.* A record pattern carries its one solution without a list.
     Ropes append a word or a literal run in one allocation instead of two.
     An `@and` split is ruled out by the shape its first part would have
     before that part is built, and the other parts are copied only after a
     match. Structural replacement copies only the records it changes.
     Printing makes 26% fewer allocations.

   A randomized test compares each cut with reading everything. A build with
   debug assertions also printed the full corpus: no score passed its bound,
   and no ruled-out split matched. The full corpus is identical.

   | Measure, 1,157 readings, one thread, opt-level 3 | 0.23.1 | After |
   | --- | ---: | ---: |
   | Print time (median of 3, busy machine) | 34.1 s | 32.1 s |
   | Instructions | 117.4 G | 106.1 G |
   | Cycles | 95.5 G | 89.4 G |
   | Allocations, 150 readings, without loading | 16.4 M | 12.1 M |

   Unification and verification are now the largest parts. Allocating and
   freeing are still close to a fifth of print time. Much of what is left
   belongs to canonicalization in the contract crate, which copies shared
   records as it walks them, and to dropping a renderer's memo. Faster
   canonicalization or an arena for derivations are the next steps.

Optimization level matters as much as most code changes. The repository's
release profile builds the frontend and model crates at opt-level 1 for
cycle time. At opt-level 3, parse is 10% faster and print 14% faster. This
affects only this repository's own binaries, such as the release face
export. Crate consumers and the Wasm build choose their own profiles.
