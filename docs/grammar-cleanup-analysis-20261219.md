# Finding rules to remove or merge, 2026-12-19

The grammar source declares 33,971 rules. Two thirds are used by at most one
face, and the median single-face rule spells six literal words with its own
`@sem`. This note measures four ways to find rules that can go or be merged,
from the most semantic to the most mechanical. It also lists what looks like
duplication but is required by design.

> **Correction and result.** The knockout counts in section 1 are too high. That scratch
> check compared readings of text without its reminders, so rules that only read reminder
> text looked redundant. Removing its list refused 2,936 cards. The supported check is
> `native-export rule-knockout`, which compares whole cards. [What was done](#what-was-done)
> records the rules that went.

All counts use the source modules at `grammar-v0.23.0` and the per-face rule
usage of the 34,896-face population.

## 1. Knockout: rules other rules already cover

A rule is redundant when every face that uses it reads the same without it.
For each face, a knockout parse switches the rule's declaration off, groups
included, and compares the whole reading set with the normal parse. Readings
must be identical, with none lost, changed or added. The check is cheap
because it parses only the faces that use the rule. All 66,281 face checks
for the 27,930 rules used by 1–19 faces took 32 s on 24 threads.

| Rules used by | Rules | Redundant alone | Needed | Not testable |
| --- | ---: | ---: | ---: | ---: |
| 1 face | 19,127 | 3,058 | 15,819 | 250 |
| 2–4 faces | 5,327 | 842 | 4,412 | 73 |
| 5–19 faces | 3,476 | 731 | 2,608 | 137 |
| All | 27,930 | 4,631 | 22,839 | 460 |

"Not testable" means the plain parse already refuses the face, as with
multi-face and Station layouts. Those need the card-level parse that
`rule-audit` uses.

Redundancy alone is not additive, because two rules can cover each other.
With all 4,631 off at once, 576 of the 7,242 affected faces lose a reading.
Putting back every switched-off rule those faces use, and testing again,
converges in one round. **3,442 rules can go together** while all 6,141
affected faces keep identical readings. 3,020 of them are named source
declarations; the rest are anonymous groups.

| Kind | Rules |
| --- | ---: |
| With operands | 2,140 |
| Pure literal | 617 |
| Pass-through | 132 |
| Unit meaning (`()`) | 131 |

The largest families are line-level reminder text (`line_*`, 216;
`action_reminders.ebnf` holds 882 of the 3,020) and card-specific
instructions, triggers, clauses and events. The generic constructions now
read these phrasings. For example, `line_contextual_group` with an
`ability_explanation` reads reminders that once had a rule per card.

2,979 of the 3,020 appear only as bare alternatives, or nowhere, so deleting
them breaks no other declaration. 41 sit inside the sequence of a rule that
stays, and need that parent reviewed. Together the 3,020 spell 26,447
literal tokens.

Removal still needs the print side checked. A redundant rule can be the
template behind a face's default print or exact wording, or behind a print
of edited IR. Fixtures and families may name it, and the print-shape and
crowded-beam lessons in the retirement notes still apply.

## 2. Exact structural duplicates

These merges change no language.

- **Pass-through rules with the same alternatives**: 85 groups, 177 rules;
  92 could go. Example: `caster_origin_zone`, `exchange_private_second`,
  `fraction_count_zone` and `personal_mill_zone` each list the same three
  zones in different orders. Order can decide print ties, so pick one order
  and check prints.
- **Identical syntax and meaning**: 76 groups, 187 rules. 37 are the
  `never_*` hook fallbacks (`"never"`, `@sem ()`, one per hook type), which
  `tools/mined.py` relies on. The rest are pairs such as
  `sacrifice_choice_filter` and `villainous_sacrifice_filter`.
- **Single-reference aliases** (`a ::= b`, no `@sem`): 62. Inline them unless
  code, a key or `@prefer` names them.
- **Unreferenced roots**: 29 rules nothing refers to. Some are entry points
  named from Rust, such as `card_text`; the others are dead.

## 3. Factoring one-literal variants

1,096 groups (2,405 rules) share meaning and structure and differ in one
literal.

| Differing word | Groups | Rules |
| --- | ---: | ---: |
| Inflection (`gain`/`gains`, `creature`/`creatures`) | 660 | 1,333 |
| Other nouns or phrases (`creature`/`permanent`) | 298 | 728 |
| Reference word (`it`/`this creature`) | 71 | 209 |
| Article (`a`/`an`) | 66 | 133 |

The print-shape rules forbid merging these into one production with two
inflections or pronouns (`docs/print-shapes.md`). They can still share
structure. Move the varying word into the shared rule that already decides
it, such as the clause-number pairs, the article agreement step, or the
card's reference words. One rule then replaces the group, and each choice
stays its own production.

## 4. Shapes that want a table

1,135 shapes cover 6,694 rules once literal words and `@sem` constants are
abstracted. Table-driven rules could remove 5,559 declarations. The largest
are lexicon entries:

- subtypes: 1,840 rules, 1,285 of them unused but generated from the
  `SubType` enum for completeness;
- counter names (`cn_*`);
- card names;
- constant reminder phrases.

This is the lexicon-table work deferred after 0.23.0.

## What is not duplication

- **Same words, different meaning**: 917 groups, 2,306 rules. `"it"` builds
  a different reference after a cast, a look, a creation or a counter. These
  are typed leaves of different constructions.
- **Same meaning, different words**: 2,046 groups. They are mostly
  context-restricted phrasings of a constant such as `Expr::Constant(1)` or
  `ObjectFilter::Any`. Only 236 groups (493 rules) share exactly the same
  parents, so only those could become alternatives of one rule without
  widening where a phrase is accepted.
- **Unit-meaning phrases**: 519 reminder and header phrases carry `@sem ()`,
  466 of them in the same-meaning groups. Equal meaning there says nothing
  about the words.

## Unused rules

3,486 rules matched no face, 1,285 of them generated subtypes. Zero use is
not enough to remove a rule. Supported language, fixtures and prints of
edited IR need either a replacement path or a reason. Knockout cannot test
them, because no face uses them.

## Recommended order

1. **Make the knockout a supported tool.** Generalize `rule-audit`, whose
   seeded `m_`/`t_` rules are all gone, to knock out hand-written
   declarations with its card-level `Case::reads`. That covers the 460
   untestable rules. Emit the jointly removable set with the faces each rule
   touches.
2. **Retire the 2,979 bare redundant rules in family batches**, starting
   with `action_reminders.ebnf`. Verify each batch with full-corpus readings,
   `print-quality` on the touched faces, tests and families. Keep any rule
   whose removal changes a default or exact print, or that a test names. If
   print keys are stored outside the repository, record renamed and removed
   rules for their migration.
3. **Merge exact structural duplicates**: duplicate pass-through rules,
   identical pairs and aliases (about 230 rules).
4. **Factor one-literal families** into shared choice rules, starting with
   reference words and articles, where shared rules already exist.
5. **Lexicon tables** for subtypes, counters, card names and constant
   reminders.

Each step can repeat. After a batch is removed, the generic rules carry more
faces, and the next knockout finds the rules they now cover.

## What was done

The first cleanup removed 4,245 declarations, from 34,420 to 30,175, with every reading of
the 34,896 faces unchanged.

| Step | Declarations left |
| --- | ---: |
| Before | 34,420 |
| Remove rules other rules cover, and rules nothing reaches | 33,398 |
| Inline aliases and merge exact duplicates | 33,196 |
| Move names into `grammar/lexicon/` | 30,175 |

**Removal.** The card-level knockout found 2,684 candidates, of which 2,232 can go together
without changing a reading. Printing needs more of them: 1,006 served a changed print or
display, and bisecting the remaining failures brought back the rest. 1,022 went.
The work repeats with two commands.

```sh
native-export rule-knockout outcomes.jsonl candidates.json report.json
python3 tools/mined.py remove --any --list removable.json
```

Readings alone are not enough. Compare `print-quality`, `display-templates`, the families and
the library tests as well, and bisect what fails. A rule can be the only one that prints
edited IR, although others read its words.

**Merging.** 97 aliases and 105 duplicates went. Four aliases stay because they decide
between equally good prints: `relative_cast_clause`, `opponents_stack_spell_target`,
`enchanted_land_host_ref` and `enchanted_land_controller_ref`. Merged rules took a name that
fits all their uses, such as `library_or_graveyard`.

**Tables.** Subtypes, counters, card names, token names, flavor words, ability words and vote
choices are one spelling a line. [Adding a set](adding-a-set.md) explains the files.
Entries that are not a plain name, such as `SELF_NAME "," "planeswalker"`, stay in the syntax.

**Templates.** The 47 most repeated meanings, used 634 times, now share a `@sem-template`. The
loader expands them, so the compiled table is the same apart from its source hash.

**Cost.** Against 0.23.2, in user instructions on the usual samples (five interleaved runs):

| | 0.23.2 | 0.24.0 | Change |
| --- | ---: | ---: | ---: |
| Load the compiled table | 3.52 G | 3.39 G | -3.7% |
| Load and compile the source | 8.48 G | 8.21 G | -3.1% |
| Parse sample | 43.00 G | 41.72 G | -3.0% |
| Print sample | 131.53 G | 127.30 G | -3.2% |
| Compiled table size | 6.59 MB | 6.37 MB | -3.4% |

**Left for later.** One-literal families (section 3) need the print-shape review, and each
round of removal lets the next knockout find more.
