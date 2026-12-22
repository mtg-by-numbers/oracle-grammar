# Releasing Oracle Grammar

The grammar uses Cargo SemVer. Its output schema and the Oracle source snapshot
are independent identities. Code tags are `grammar-v<VERSION>`; data tags are
`faces-oracle-<SNAPSHOT>-s<SCHEMA>-g<VERSION>-r<REVISION>`. The tag, producer commit,
grammar-input hashes, package versions and asset hashes are recorded in each
manifest. Published assets are never overwritten. See
[the versioning design](grammar-release-plan.md) for the reasoning.

## Code and crates.io

Work from a clean, reviewed commit. Update the package versions and matching local
dependency versions when their contents change; update `pins/model.json` and
`Cargo.lock` together. Run the repository's normal CI checks before publication.

```sh
python3 tools/releases.py code --tag grammar-v0.1.0 --out .cache/release-code
python3 tools/releases.py verify .cache/release-code
```

Use `python3 tools/releases.py prepare --tag grammar-v0.1.0 --out .cache/release-code
--faces-out .cache/release-faces` to prepare both bundles from one build. It
exports the default pinned Oracle snapshot while Cargo verifies crate archives.
The release workflow runs workspace checks in parallel and requires both jobs
to pass before publication.

This verifies all three actual Cargo packages, builds the portable export tools,
runs compositional family gates and a synthetic native-CLI smoke test,
and creates the `.crate` files, `grammar-sources.tar.xz`, `grammar.table.xz`,
`manifest.json` and `SHA256SUMS`. The source archive contains the complete modular grammar and the
flattened syntax-only `grammar.ebnf`. Extract just the flat grammar with
`tar -xOf grammar-sources.tar.xz grammar.ebnf > grammar.ebnf`. The model
dependencies are packaged with the grammar release so their precise bytes are
independently inspectable. Full corpora and reference data are excluded.
The complete set of phrase families stays in the repository and its family
gate. The published crate includes the named families embedded by its library
tests. Every prepared
crate is checked against the default 10 MiB compressed upload limit. `embedded-grammar` embeds syntax for
portable binaries. Without that feature development retains hot-loading;
`ORACLE_GRAMMAR_DIR` still overrides either mode explicitly. Release tooling
rejects external grammar and compiler-flag overrides.

### Measuring family-result reuse

The family checker can record individual successful cases to a local receipt.
Pass the same fixture arguments and compositional options as the corresponding
family gate.

```sh
family-check families/shared-clauses.json --compositional \
  --record-results=.cache/family-passes.jsonl --record-traces
family-check families/shared-clauses.json --compositional \
  --reuse-results=.cache/family-passes.jsonl
```

Use receipts from a trusted run. Each pass binds the complete fixture case and
its effective compositional mode to the checker executable, loaded grammar and
schema. The receipt is usable after the final success record is written. An
edited case or changed evaluator triggers fresh checks. Omit `--record-traces`
for compact receipts when comparing identical checkers and grammars.

For a syntax change, add `--reuse-grammar=OLD_CHECKOUT/grammar` to the second
invocation and supply the old run's traced receipt. `family-check` compares the
two grammars via `Changes::between`, reuses every case the diff cannot reach
(carrying its renumbered trace into `--record-results`), and runs every affected
or edited case fresh. Add `--shadow-reuse` to audit the screen by running every
case again and reporting any disagreements on stderr; shadow mode can also
measure the grammar screen across a schema or evaluator change because all cases
still run.

Both preparation commands accept `--record-family-results PATH`,
`--record-family-traces`, `--reuse-family-results PATH`,
`--reuse-family-grammar DIR`, and `--verified-same-evaluator`. CI release
workflows continue to run a full family gate with no reuse flags.

### Fast local releases for small syntax changes

For local patch releases that change only syntax rules and family fixtures
(leaving Rust code, model crates, lexical tables, schema and toolchain
unchanged), use `tools/releases.py fast`:

```sh
python3 tools/releases.py fast --tag grammar-v0.25.3
python3 tools/releases.py fast --tag grammar-v0.25.3 --repo OWNER/REPO --publish
```

`fast` reuses four verified local caches under `.cache/`:

1. A persistent clean producer clone (`.cache/release-producer`) synced to the
   exact release commit while sharing `CARGO_TARGET_DIR` (avoiding cold model
   rebuilds) and using parallel Cargo jobs (`--jobs`, default up to 8).
2. A SHA-256-verified Oracle source cache (`.cache/oracle-source/<sha256>`) so
   the pinned Scryfall snapshot is downloaded once.
3. Verified per-release family evidence (`.cache/release-evidence/<tag>/`),
   recording the traced family receipt, grammar snapshot, and an evaluator
   digest covering every Rust source, model crate, `Cargo.lock` dependency,
   lexical/print table, schema version, and toolchain version (ignoring only
   syntax files and `oracle-ir-grammar`'s package version). When the current
   release matches a prior evidence directory's evaluator digest, `prepare`
   passes `--reuse-family-results`, `--reuse-family-grammar`, and
   `--verified-same-evaluator` to skip provably unaffected family cases and
   records updated carried+fresh traces for the next release. Any Rust, model,
   lexical, dependency, schema, or toolchain change automatically falls back to
   a full family gate.
4. `tools/dev.py check` likewise caches `clippy` and `tools` receipts across
   syntax-only and family-only edits and reuses traced family passes across
   syntax changes via `.cache/dev/family-passes.jsonl`.

For the first registry publication, authenticate with `cargo login` locally:

```sh
python3 tools/releases.py publish-crates .cache/release-code
python3 tools/releases.py github .cache/release-code --repo OWNER/REPO --publish
```

Publication proceeds `oracle-ir`, `oracle-ir-contract`, then `oracle-ir-grammar`.
A dry run must reproduce the reviewed `.crate` checksum before each upload.
Cargo 1.98 stages `publish --dry-run` candidates under
`target/package/tmp-crate/`; the checksum check reads that fresh candidate, not
a previous `cargo package` archive. If the publisher needs repair after a code
tag is prepared, `publish-crates --root /path/to/clean/tag-checkout DIRECTORY`
can use that exact immutable producer with the repaired tool. Its commit and
grammar-input identity must match the reviewed manifest. The tag and prepared
assets are not moved or replaced.

Unchanged published model versions are reused as their exact registry archives.
Their source and dependency declarations must match the current checkout;
regenerated Cargo provenance, manifest formatting and library lockfiles do not force a
model version bump. A changed model source requires a new model version. Only
new prerequisite versions enter Cargo's temporary registry, so dependent package
locks retain the real checksums of reused dependencies. Already published grammar
versions must match their exact release checksum.
GitHub uploads go to a draft, are downloaded and verified, then published.
An interrupted existing GitHub draft requires inspection rather than replacement.
When the code and companion faces are already published, the release workflow
verifies both tags, bundle checksums, and registry archives before skipping the
build. A retry can reuse an existing final release whose bundle matches the
prepared assets.

After initial local registration, CI uses the scoped, update-only repository
secret `CRATES_IO_PUBLISH_TOKEN`. If that secret is absent, configure each crate's
Trusted Publisher for this repository, `release-grammar.yml`, and environment
`crates-io`; CI then obtains a short-lived OIDC token. The broad bootstrap token
is not used or required by CI. Pushing a `grammar-v*` tag publishes after all
checks and matching native face preparation pass. Manual dispatch defaults to
preparation only. The code release is followed by its face tag/release in the
same workflow, avoiding GitHub's suppression of token-generated push events.
Enable GitHub release immutability in repository settings for immutable tags and
assets. Cargo registry publication is permanent.

## Portable runtime table

The release's `grammar.table.xz` contains the complete compiled grammar.
After verifying its checksum, use `xz -dc grammar.table.xz > grammar.table`
to decode it. The release checks that the decoded asset reproduces the
native CLI smoke outcomes.

To generate a table from a checkout:

```sh
mkdir -p .cache
cargo run --locked --release --features cli,compiled-grammar --bin compile-grammar \
  -- .cache/grammar.table
xz --keep --lzma2=preset=9e,dict=32MiB,lc=4,pb=0 .cache/grammar.table
```

With the `compiled-grammar` feature, pass the decoded bytes to
`Engine::from_compiled`, or pass a bounded decoded stream through
`Engine::from_compiled_reader`. The compiler loads the production grammar through
the ordinary source loader. The table preserves rule IDs, alternative order,
presentation labels and declared print preferences, in a bounded binary
format with the start tables, inverses and list shapes already built. The
runtime checks the table format, lexical and schema fingerprints, bundled
print style, size limits and every reference the indexes make. Callers can
set their usual runtime limits and style on the loaded engine. Existing
grammar slices use the same loader.

## Native face exports

The provider adapter reads **original Scryfall Oracle bulk JSON**, either an
array or gzip-compressed JSON Lines (`encoding: "jsonl-gzip"`). It
converts source characteristics separately from rules and never reads MTGish
reference IR. Unrepresentable source metadata (for example symbolic printed P/T)
is an explicit per-face `unsupported_source` outcome. This first adapter does
not promise full source-characteristic coverage; the reports retain that gap.
Layouts and provider/face identity are preserved around the individual typed
faces. These are face exports, not complete executable multi-face card records.

Create a source manifest from the actual immutable input, with a genuine provider
snapshot ID or content-hash ID. Do not label the local export time as the Oracle
source version. For example, substitute real identity and checksum values into:

```json
{
  "format_version": 1,
  "provider": "scryfall",
  "snapshot_id": "sha256-REPLACE_WITH_ACTUAL_INPUT_HASH",
  "sha256": "REPLACE_WITH_ACTUAL_64_HEX_SHA256",
  "population": {
    "kind": "all",
    "policy": "Explicitly authorized complete Oracle bulk population"
  }
}
```

An allowed subset uses `"kind":"oracle_ids"` and an `"oracle_ids":[...]` list
instead of `all`. Missing and duplicate requested IDs fail the export. Use an
explicit population and a checksum-pinned source for every release export.

For a local export, check out the immutable code-release tag, then run:

```sh
python3 tools/releases.py faces --source oracle.json --source-manifest source.json --out .cache/release-faces
python3 tools/releases.py verify .cache/release-faces
python3 tools/releases.py github .cache/release-faces --repo OWNER/REPO --publish
```

Every source occurrence gets one outcome, identified by provider ID, record
position within the selected input, layout and face position. Distinct meanings
are never chosen by first match. `outcomes.jsonl.gz` preserves all readings for
ambiguous inputs and explicit refusals/limits. `faces.jsonl.gz` contains only
unique, fully parsed, typed-validated native records. Ordinary faces use outcome
format 1 with a face AST, presentation notes and source context. Sticker sheets
use outcome format 2 with `record_kind: "sticker_sheet"` and a `StickerSheet`
layout AST in `readings[].card`. Sticker sheets have no ordinary faces.
The wrapper verifies coverage counts and distinct reading
counts; deterministic ordering, JSON and gzip headers give reproducible assets.
Printing, semantic reparse, exact wording and reference agreement are labeled
`not_run`; parsing success does not imply those additional gates.

Code releases automatically use the SHA-pinned `releases/oracle-source.json`.
The source snapshot is fixed until that file is deliberately updated. Each
bundle retains the original source asset with its original checksum.

For an independent data release, commit a source/population specification under
`releases/faces/<TAG>.json`, then push the corresponding `faces-*` tag. The
**Release native faces** workflow downloads and verifies that source, requires
the exporter to build the exact existing grammar tag in an isolated worktree, and publishes the
verified GitHub bundle. See [the tag specification](../releases/README.md).
Manual dispatch defaults to artifact preparation only. Data releases do not
require a crates.io release or token. Export revision increments are for
packaging changes, never hidden grammar changes.

For an existing code release whose original workflow had no automatic face job,
dispatch **Release native faces** on main with `grammar_tag=grammar-v0.1.0`
and no face `tag`. This uses the default source pin with that exact old grammar;
it does not republish crates. Use `publish=false` to inspect CI artifacts first.

### Oracle scope derived from MTGish

`tools/oracle_scope.py` generates a snapshot-specific ignore list and an
`oracle_ids` population for coverage audits. It follows MTGish's Scryfall
input stage and its exact record-name ignore list. MTGish sources raw tokens,
dungeons and other supplemental objects separately. Named exclusions include
playtest, acorn, and promotional cards. The release includes Chaos Orb and
Falling Star because their sole upstream exclusion is their physical action.
It also includes the four standard Dungeon faces. The population sets
`omit_initiative_reminder` to export Undercity at its original face index
without its reminder reverse. Baldur's Gate Wilderness remains excluded as a
special draft event dungeon whose Oracle record omits room paths.
Set type and parser success do not decide membership. The emitted list records
the reason and original Oracle ID for each exclusion. [Upstream input stage](https://github.com/vishvananda/mtgish/blob/e8faef56112ef0c979f6174acadcfe3e21505dd6/preprocess_scryfall) · [Upstream named exclusions](https://github.com/vishvananda/mtgish/blob/e8faef56112ef0c979f6174acadcfe3e21505dd6/grammars/ignore.json5)

```sh
mkdir -p .cache/oracle-scope
curl --fail --silent --show-error --location \
  https://raw.githubusercontent.com/vishvananda/mtgish/e8faef56112ef0c979f6174acadcfe3e21505dd6/grammars/ignore.json5 \
  --output .cache/oracle-scope/upstream-ignore.json5
python3 tools/oracle_scope.py oracle.jsonl.gz .cache/oracle-scope/upstream-ignore.json5 \
  --snapshot SNAPSHOT_ID --sha256 SOURCE_SHA256 --out .cache/oracle-scope/scope.json
```

Both hashes are verified before selection. Use the output's `population`
object for an explicitly scoped export or to filter coverage counts. The
default release pins the same reviewed scope by listing the excluded
`oracle_id` values from `ignored` in `excluded_oracle_ids`, with two reviewed
differences: both Hela, Mistress of Darkness // Dark Tutor faces stay in, and
holiday (`hho`) and Heroes of the Realm (`ph23`) cards newer than the pinned
MTGish list are left out like the others in their sets. When adopting a new
snapshot, compare the tool's output with the current pin and review every
added or removed ID. The source
checksum still covers the full original snapshot. A release with
`require_unique` enabled fails if any included face lacks a unique parse.

### Optional display print quality

Pass `--print-quality` to a faces preparation command to include
`print-quality.jsonl.gz`. It measures the current default verified card print
once per exported reading and compares its UTF-8 bytes to the original Oracle
text. It is separate from parse coverage, which is already available in
`semantic_readings`. A reading can have exact wording, different wording, no
verified spelling, or an error. The sidecar counts unmeasured faces separately.
Print measurements are opt-in to preserve the fast faces build.

Pass `--prior-print-bundle DIRECTORY` to compare with a checksum-verified
earlier faces bundle that also has print measurements. The comparison uses
provider face identity and unchanged Oracle text, independent of the current
schema version and source record order. `print-changes.json` lists wording
changes and faces that gained or lost a verified print. GitHub release notes
include those counts.
Measurements are reused only when the producer and the exact face printing
inputs match. A new producer prints again. Comparisons also check spelling for
the same reading identity, even if two readings happen to exchange spellings.
