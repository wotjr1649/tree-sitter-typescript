# tree-sitter-typescript

[![CI][ci]](https://github.com/tree-sitter/tree-sitter-typescript/actions/workflows/ci.yml)
[![discord][discord]](https://discord.gg/w7nTvsVJhm)
[![matrix][matrix]](https://matrix.to/#/#tree-sitter-chat:matrix.org)
[![crates][crates]](https://crates.io/crates/tree-sitter-typescript)
[![npm][npm]](https://www.npmjs.com/package/tree-sitter-typescript)
[![pypi][pypi]](https://pypi.org/project/tree-sitter-typescript)

TypeScript and TSX grammars for [tree-sitter][].

Because TSX and TypeScript are actually two different dialects, this module defines two grammars. Require them as follows:

```js
require("tree-sitter-typescript").typescript; // TypeScript grammar
require("tree-sitter-typescript").tsx; // TSX grammar
```

For Javascript files with [flow] type annotations you can use the `tsx` parser.

The Go, Node, Python and Swift binding files stay as generated templates; CI tests only the Rust binding
([ADR-0002](docs/decisions/ADR-0002-rust-consumers-and-lean-ci.md)).

[tree-sitter]: https://github.com/tree-sitter/tree-sitter
[flow]: https://flow.org/en/

References

- [TypeScript Language Spec](https://github.com/microsoft/TypeScript/blob/main/doc/spec-ARCHIVED.md)

## Using from Rust

Depend on a release tag:

```toml
[dependencies]
tree-sitter = "0.27"
tree-sitter-typescript = { git = "https://github.com/wotjr1649/tree-sitter-typescript", tag = "vX.Y.Z" }
```

```rust
let mut parser = tree_sitter::Parser::new();
parser.set_language(&tree_sitter_typescript::LANGUAGE_TSX.into()).unwrap(); // or LANGUAGE_TYPESCRIPT
```

Replace `vX.Y.Z` with the latest tag from the [releases](https://github.com/wotjr1649/tree-sitter-typescript/releases).

Cargo fetches the full repository history for a git dependency, not only the tag. In CI, cache `~/.cargo/git`.

**Warning: one crate per binary.** This crate exports the same C symbols (`tree_sitter_typescript` and
`tree_sitter_tsx`) as the original upstream crate `tree-sitter-typescript`. Verified on 2026-12-02: linking both into
one binary gives no link error, and both `LANGUAGE` constants resolve to the same parser, so one grammar is silently
replaced. Keep exactly one of them in the dependency graph. In CI, `cargo tree -i tree-sitter-typescript` fails with
"specification ... is ambiguous" when two are present, and `cargo tree --duplicates` lists both:

```sh
cargo tree -i tree-sitter-typescript
```

If you are upgrading from v2, see the [v3 migration guide](docs/migrating-from-2.0.md).

## Known limitations

After widening an included range or adding one, reparse from scratch with the updated ranges. In the C API,
set the ranges with `ts_parser_set_included_ranges` and pass `NULL` as `old_tree`. Reusing the previous tree can
retain tokens that ended at an earlier range boundary. This behavior also occurs in v2.0.0.

## Incremental parsing performance

Grammar PR authors can compare committed parsers against `origin/main`
with the [incremental parsing benchmark](test/perf/README.md).

[ci]: https://img.shields.io/github/actions/workflow/status/tree-sitter/tree-sitter-typescript/ci.yml?logo=github&label=CI
[discord]: https://img.shields.io/discord/1063097320771698699?logo=discord&label=discord
[matrix]: https://img.shields.io/matrix/tree-sitter-chat%3Amatrix.org?logo=matrix&label=matrix
[npm]: https://img.shields.io/npm/v/tree-sitter-typescript?logo=npm
[crates]: https://img.shields.io/crates/v/tree-sitter-typescript?logo=rust
[pypi]: https://img.shields.io/pypi/v/tree-sitter-typescript?logo=pypi&logoColor=ffd242
