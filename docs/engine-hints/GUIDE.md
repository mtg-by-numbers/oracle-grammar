# Building an engine on the card grammar: guidance for the engine agent

The card grammar gives every card face one typed tree of what its text says.
Your job is to turn that into what the rules make of it. This page covers how
to do that in an order that lands smoothly.

Figures are from release `faces-oracle-20261219100206-s241-g0.25.0-r4`
(grammar 0.25.0, schema 241): 34,896 records, of which 34,848 are ordinary
faces and 48 are sticker sheets, with 61,778 printed abilities. Cards are
named by oracle id, the release's `identity.provider_id`. Every count on this
page can be re-run with the example program of the prototype crate:

```sh
gzip -dc faces.jsonl.gz | cargo run -p oracle-ir-hints --example face_hints -- classes
```

Where each hint in section 6 would live in the grammar's code, and which two
are prototyped on this branch, is in [STRUCTURE.md](STRUCTURE.md).

## 1. Take as given

- Every face parses to exactly one semantic reading, and the tree validates
  against the schema. Walk it with the schema; never re-parse text.
- **Already explicit:** numbered step results; who chooses; who pays; optional
  steps; per-turn limits; durations; zones; ordering; and whether a value is
  snapshot or live. Read them; do not infer them.
- The tree is a statement of the text, not of the rules. Anything the rules
  add (timing, look-back, layers, default orderings) is yours to derive, once,
  in a pre-pass (section 4).

## 2. Work in classes, not cards

Strip from each ability who it affects (filters), its numbers and its
durations. What is left is its **class**: the kind of ability, its trigger and
costs, and the order of its steps. Lower a class once and you have every card
in it. Write one scenario template per class.

The class ids below are those of `oracle_ir_hints::ability_class`; the program
above prints the full list with each class's skeleton.

**Big single-step classes**

| Abilities | Class | Class id | Example oracle ids |
|---|---|---|---|
| 3,285 | Keyword: flying | `c1-658c4ec40214f8f3` | `000d5588-5a4c-434e-988d-396632ade42c`<br>`00187de2-bc48-4137-97d8-a9a0fafc76c1` |
| 1,010 | Static: pump | `c1-c08564e056792e66` | `0006faf6-7a61-426c-9034-579f2cfcfa83`<br>`004584f8-fd89-4a3e-9782-c117dbe1532b` |
| 924 | Activated: tap → add mana | `c1-2479a14163911c12` | `008f2698-1721-45a3-8353-10f2f400dc8f`<br>`00e35322-1a9a-41e3-9ce1-359c8eaa3bc7` |
| 605 | Replacement: enters tapped | `c1-3544cb3efa40a1d2` | `00625242-9348-4ef4-b975-f2ac82fee21d`<br>`00b34fab-5a80-4a4d-b6cf-72479197677a` |
| 453 | Static: prohibit | `c1-52d7d41ed6e8ce2e` | `018327d1-a3ba-4912-9c88-f0f0c54a1750`<br>`01990628-12b4-49c9-af3d-03120891efc4` |

**Multi-step classes (where a template pays most)**

| Abilities | Class | Class id | Example oracle ids |
|---|---|---|---|
| 136 | Enters → if (condition) → tapped | `c1-6ee8b33eedddafda` | `0070db93-142b-4d04-afd3-836792dc134b`<br>`00ad5200-5179-4d1b-8bb3-a09e1b31be58` |
| 106 | Activated from another zone: mana + discard → search → reveal → move → shuffle | `c1-ccccf09ca3e76354` | `04d8615c-3883-4251-9790-1d8a4a40e142`<br>`04ea7e88-7ea5-4b4c-9a7c-2a6ac0bc0682` |
| 72 | Enters trigger, target → move → return later | `c1-ecc8f9898554ece0` | `0068f8c1-d1a2-4f7b-b39f-963acb2c023b`<br>`0e4150db-ac43-48b4-9791-0d874906acf5` |
| 65 | Enters trigger → may search → reveal → move → shuffle | `c1-dfa9e7873fd1cd0f` | `00ab9841-934f-4a66-a98d-68d01661b1c9`<br>`02b5ea0b-c0a3-4213-9064-e688190fca5e` |
| 65 | Spell: search → move → shuffle | `c1-c6a0c96c068b7d3f` | `006bbd8b-2007-419d-8b84-9ff73f2f95b7`<br>`0259f063-3e3f-4e07-9066-f748d4819829` |
| 54 | Enters trigger → choose → move | `c1-a65ed238d5508977` | `00ef1c55-dea1-4564-bd57-66de86cba4df`<br>`046f5783-cc7b-416a-8cf6-2bcef9c2cc1a` |
| 45 | Turn trigger → pay mana → if unpaid, sacrifice | `c1-6f169e241a32da5b` | `0586fdc7-3025-4040-8eaf-f8a57a21aff0`<br>`06a158c6-7e36-49f8-a8e0-a7b7df5fd7ed` |
| 41 | Enters trigger → look → choose → reveal → move → reorder | `c1-e110366e6015b7c1` | `0089b07c-7f47-4a9a-9fb7-cc38ec9d7bcd`<br>`00915480-ffa8-4930-a158-b1c1f75b7876` |
| 38 | Spell: target → destroy → gain life | `c1-bf506f8ff5bf9419` | `01b3af6d-ab7d-4137-a94a-1cf2cbfd9d44`<br>`01b778d7-0965-48ab-a81f-e29f8a233d07` |
| 34 | Enters trigger → make a token with "tap, sacrifice: add mana" | `c1-9f9971e76156f3ad` | `0944ec2e-1dd9-459f-8f1d-667242cf52fe`<br>`13e8d063-eece-4f38-83f6-02403130defa` |

**Rules of thumb**

- **Order the work by cards unlocked per class**, not by card. The 61,778
  abilities fall into 17,110 classes. The top 100 classes cover 24,375
  abilities (39%), the top 1,000 cover 40,044 (65%) and the top 5,000 cover
  49,668 (80%). 13,162 classes are used by exactly one ability: leave those
  for last.
- **Keep the mechanic name in the class id.** The release has 160 named
  mechanics on 3,639 abilities. 1,760 of those abilities carry a name and
  nothing else: without the name they are one meaningless class, with it they
  are 91.
- **Keep the zones of a zone-change trigger in the class id.** Entering the
  battlefield (5,387 uses) and going from the battlefield to a graveyard
  (1,731) are the same tree variant with different zones, and they need
  different templates.
- **Fold idioms.** One meaning often comes in many arrangements. "Search, then
  shuffle" alone spans 466 classes over 1,156 abilities: with or without a
  reveal, optional or not, different triggers and costs. Lower the idiom once
  (for example `SearchToZone`) and map each arrangement onto it.
- **Expand named mechanics into the plain abilities the rules define them to
  be** before lowering. Then they reuse the ordinary classes.

## 3. Get the joins right first

Single steps are easy. Most of the difficulty is in how one step refers to
another. Build these two passes before any lowering, each with its own tests:

1. **Result links.** For each ability, list every read of an earlier step's
   result: the objects, a count, an amount, what was chosen, what was paid, or
   whether it happened. Lower from that list, not from the tree: schema 241
   has one position that numbers a result and 77 positions, in 19 types, that
   read one.
2. **As of when.** For every object or player reference, decide whether it
   means now, before a step, after a step, the last known state, or the state
   when announced. A step that moves an object or changes its controller makes
   it a new object. Later references usually mean the old one's last known
   state. The tree marks this where the text does: before or after a result
   in five positions, current or last known in three, and a few dedicated
   reference variants. Everywhere else it is yours to decide.

## 4. Derive rule defaults once, in a pre-pass

Compute each of these per ability and store it. Never re-derive per shape:

- **Who orders** cards put into a library together (the owner, unless the text
  says otherwise).
- **Is it a mana ability?** No target, no loyalty cost, adds mana.
- **Does a trigger look back in time?** Leaves-the-battlefield triggers do.
- **Which layer** each continuous effect applies in.
- **Linked pairs**: abilities that refer to each other.
- **Implied content**: a land type's mana ability, tokens the rules define,
  the role of a trigger's subject ("that player").
- **Size extents**: the most targets, modes, steps and objects at once in the
  whole pool, flagged when they depend on X. Size every buffer from these,
  never by guess. In this release one face has at most 10 printed abilities
  and 21 abilities counting nested ones; one printed ability has at most 26
  instructions, 23 of them steps with a result; one announcement has at most 5 target
  slots and one mode choice at most 6 options; the tree is at most 32 declared
  nodes deep. The number of targets is open on 386 faces: unbounded on 195,
  dependent on X on 119 and computed otherwise on 72. The largest stated
  number of targets is 100.

## 5. Build the harness before the cards

1. **Field-read check.** Every field that carries meaning must be read by
   lowering. Generate the list from the schema (315 types, 3,958 variants,
   2,554 fields in schema 241) and fail any change that leaves one unread.
2. **Census by class.** Count supported and refused abilities per class, with
   the refusal reason. Rank the backlog by cards unlocked.
3. **Template runner.** One template per class or idiom, real cards by id,
   with deterministic results. Add a deliberately wrong engine for each
   template to catch.
4. **Pool-wide checks.** Check compiled facts against the card data, buffer
   limits against the extents, and copies against what they copy.
5. **Release diff watcher.** On each new grammar release, list the faces whose
   reading changed. Re-run their templates and flag any hand workaround on
   them.
6. **Misreading reports.** Report each misread face upstream by id, and tie
   any workaround to its report so it is removed when the fix ships.

## 6. Hints worth asking the grammar for

Each hint can sit beside the tree, so the round trip to text is unchanged.
Until a hint exists, derive it yourself in the pre-passes above.

| Hint | Replaces your… | On this branch |
|---|---|---|
| `as_of` on every reference (Now, Before, After, LastKnown, Announcement) | as-of pass | design only |
| One `Ref` node for a read of a result, plus a per-ability link list | result-link pass | design only; the contract already lists every result position |
| Per schema field: `role` (meaning, presentation, provenance) and `default` | hand-kept field-read list | design only |
| A stable class id per ability (mechanic name kept), plus idiom tags | class and idiom tables | class id prototyped; idiom tags design only |
| Per-face size extents | pool scan for buffer limits | prototyped |
| Flags for who orders, mana ability, looks back, layer, linked | rule-default pre-pass | design only |
| Per-face parse confidence and `changed_since` | release diff watcher | design only; a print-wording sidecar already exists |
| Mechanic expansions into plain abilities | mechanic table | design only |
