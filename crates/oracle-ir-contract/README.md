# oracle-ir-contract

Validation, canonicalization, binding and migration contracts for `oracle-ir`.

Owned by [Oracle Grammar](https://github.com/vishvananda/oracle-grammar).
The AST schema version is independent of this crate's SemVer version.

`value::to_value` and `value::from_value` convert IR types through the
conversions `oracle-ir` generates (`oracle_ir::tree`). Other Serde types use
`value::to_value_serde` and `value::from_value_serde`.

Licensed under the [Apache License, Version 2.0](LICENSE).
See [NOTICE](NOTICE) for third-party attributions and license terms.
