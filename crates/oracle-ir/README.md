# oracle-ir

Typed card semantics, closed vocabulary and versioned wire schemas.

Owned by [Oracle Grammar](https://github.com/vishvananda/oracle-grammar).
The AST schema version is independent of this crate's SemVer version.

Licensed under the [Apache License, Version 2.0](LICENSE).
See [NOTICE](NOTICE) for third-party attributions and license terms.

### Schema tables

The build script reads the crate's own declarations into the current,
authoring and source-vocabulary tables (`Schema::of_ir`, `Schema::authoring`,
`Schema::source_vocabulary`). Run time only decodes them. `Schema::from_sources`
still reads other Rust declarations for tools.

### Tree conversions

`tree::ToTree` and `tree::FromTree` convert every declared type to and from any
`tree::Tree`, such as the contract's semantic value. The build script generates
them from the declarations, in the representation the Serde derives use, and
rejects Serde attributes it does not reproduce. `tree_codec!` declares the same
conversions for another crate's record that holds IR.

### Freezing a new schema

The type changes for each epoch are stored in `schema/history/`. The build
reconstructs the published descriptor and signature bytes and checks both
SHA-256 digests before embedding them. Historical migration keeps using
`ir_schema::frozen_json` and `ir_schema::frozen_signature`.

Generate the new descriptor and signature with the ignored
`dump_schema_descriptors` and `dump_schema_contract` tests. Save the text
between their markers, including the final newline. From the repository root,
run `python3 tools/freeze_schema.py DESCRIPTOR.json SIGNATURE.txt` to add the
new epoch. Update the descriptor and signature lookups in `src/ir_schema.rs`
and point `frozen_current_json` at the new descriptor.
