# Adding a set

Most of what a set adds is names. Each kind has one plain file in `grammar/lexicon/`, and a
new name is one line, spelled as it is printed, in any order. There is no rule to write.

| File | What goes in it | Example |
| --- | --- | --- |
| `flavor-words.txt` | Headings before a dash that have no rules meaning | `Acid Breath` |
| `ability-words.txt` | Ability words, also before a dash | `Landfall` |
| `card-names.txt` | Other cards that rules text names | `Mind Stone` |
| `token-names.txt` | Names given to created tokens | `Koma's Coil` |
| `vote-words.txt` | Choices players vote for | `carnage` |
| `subtypes.txt` | Subtypes with an irregular plural or spelling | `Elf -> Elves` |
| `counters.txt` | Counters not spelled as the model names them | `DontCounter = don't` |

A name that belongs to both a card and a token goes in both files.

## Find what is missing

Save the set's cards from Scryfall as JSON, either a bulk file or a search result, then:

```sh
python3 tools/lexicon.py missing set.json          # list the missing names by file
python3 tools/lexicon.py missing set.json --write  # add them to the files
```

Read the list before you keep it. The tool cannot tell a new ability word from a flavor word
unless Scryfall lists it among the card's keywords, and it does not look for vote choices.

## Types and counters

The model lists every subtype and counter, so a new one starts there. The grammar then
spells its singular, plural and negated forms by itself.

- **Creature type.** Add the name at the end of `SubType` and `CreatureType` in
  `crates/oracle-ir/src/vocabulary/`. Other types have their own file beside them. The
  compiler points to the matches in `crates/oracle-ir-contract/src/subtype.rs` that need it.
- **Counter.** Add `NameCounter` at the end of `CounterName` in `crates/oracle-ir/src/counter.rs`.

Both change the wire schema, so they need a new schema version. To read a set before then,
declare its types and counters in a [custom vocabulary](../SPEC.md).

Only an irregular name also needs a line in `subtypes.txt` or `counters.txt`:

```text
Elf -> Elves                         the plural is irregular
Merfolk -> Merfolk                   the plural is the same word
Djinn -> Djinn | Djinns              both plurals are printed
City in a Bottle                     the model's name does not give this spelling
DontCounter = don't                  the member, then its spelling
```

## Check it

```sh
python3 tools/dev.py build    # only after a model change
python3 tools/dev.py probe 'Card Name' 'Acid Breath — Draw a card.'
python3 tools/dev.py check    # before a commit
```

A mistake in a table stops the load and names its line, for example
`lexicon/flavor-words line 12: "Acid Breath" is already on line 9`.

## What the loader works out

You never need these to add a name, but they explain what a line becomes.

- The rule's name is the file's `@prefix` and the spelling, so `Urza's Mine` in
  `card-names.txt` is `card_name_urzas_mine`. Syntax modules can refer to it.
- `@list` names the production that offers the entries, and `@sem` gives their meaning.
- The tokenizer folds a capital that opens a sentence, or follows a comma, when the grammar
  knows the lowercase word. `@initial` says how a table's first letter is read, and the loader
  folds words after a comma the same way.
- Lines are sorted before they become rules, so their order never changes a print.

A name that needs its own meaning or is only part of a phrase is a rule like any other and
stays in `grammar/syntax/`.
