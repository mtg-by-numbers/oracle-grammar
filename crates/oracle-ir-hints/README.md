# oracle-ir-hints (prototype)

Derived, read-only hints over Oracle IR for a backend that executes the rules.
The typed tree states what a face's text says; a hint restates something the
tree already determines in the form an execution backend asks for it.

Every function is pure: it reads a validated tree and returns a value. None
edits the tree, reads card text, calls the grammar or chooses between
readings. A hint that cannot be derived is an error.

| Function | Gives |
| --- | --- |
| `ability_class(&Ability)` | The ability's class: its kind, trigger, costs and ordered steps, with whom, how many and how long removed. The mechanic's name and a zone change's zones are kept. |
| `face_classes(&Card)` | The class of each printed ability, in order. |
| `face_extents(&Card)` | Upper bounds for one face: abilities, instructions, receipts, target slots, targets, mode options, modes chosen and tree depth, with open bounds reported as open. |

`AbilityClass::skeleton()` is the definition of a class and `id()` a 64-bit
name for it, written `c1-<16 hex digits>`. The leading number is
`CLASS_VERSION`. Ids compare only within one class version and one schema
version: renaming a kept variant renames the classes that hold it.

`examples/face_hints.rs` derives both hints for every face of a native face
export read from standard input, prints one row per face or per class, and
fails if any face cannot be read or if a class changes when the contract
erases presentation. It needs no grammar and parses no text.

```sh
gzip -dc faces.jsonl.gz | cargo run -p oracle-ir-hints --example face_hints -- classes
```

The crate depends on `oracle-ir` and `oracle-ir-contract` only. It is not part
of the owned model pin and is not published. The design, the placement of the
other proposed hints and the open questions are in
[docs/engine-hints/STRUCTURE.md](../../docs/engine-hints/STRUCTURE.md).

Licensed under the [Apache License, Version 2.0](../../LICENSE).
