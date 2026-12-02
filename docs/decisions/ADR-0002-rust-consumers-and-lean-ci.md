# ADR-0002: Rust consumers on git tags; lean CI and oracle

- Status: accepted (owner decision, 2026-12-02)
- Date: 2026-12-02

## Context

ADR-0001 continued these grammars for go-treesitter, which regenerated `src/parser.c` from a pinned commit of this
repository. go-treesitter is frozen at v1.0.0 on its old pins. It will not take later releases from this repository,
so nothing here needs to serve it any more.

The consumers are now the owner's Rust programs. They use the tree-sitter crate 0.27 and depend on this repository by
git tag. Cargo fetches the full history of a git dependency, so removing files does not make that download smaller.

CI and the oracle had grown around the previous consumer: binding test steps for Node, Python, Go and Swift, and an
oracle replay written in Go that needed Go with cgo next to the Rust and Node tools. The owner finds the repository
too heavy to maintain.

## Decision

1. The consumers are Rust programs that depend on this repository by git tag `vMAJOR.MINOR.PATCH`
   (`tree-sitter-typescript = { git = ..., tag = ... }`). Tags replace "consumers pin commits" of ADR-0001
   (Decision 4 and amendment Decision 5). Registry publishing stays out, as before. The README section "Using from
   Rust" documents the dependency.
2. go-treesitter is frozen at v1.0.0 on its old pins. No release of this repository is proposed to it, and no rule
   here cites its ADRs or patch records. The binding template files (Node, Python, Go, Swift, C) stay in the
   repository but are no longer tested in CI.
3. CI keeps what protects grammar quality for a Rust consumer: the generated-file check (committed `src/` equals the
   pinned CLI output, no optimize-off pragmas), `tree-sitter test`, `cargo test` on Linux, Windows and macOS, lint,
   fuzz, the parse of the pinned example repositories with `known-failures.txt` and its shrink check, the node types
   contract (`test/node-kinds`), and the vendored JavaScript grammar hashes. CI drops the Node, Python, Go and Swift
   binding tests, and adds no benchmark, instruction-count, cross-platform tree comparison or cache housekeeping jobs.
   `test/perf` and `test/cst-compare` stay as manual tools.
4. The oracle keeps its case data, verdict files and the `tsc` 7.0.2 verdict generator (`oracle/run.mjs`). The replay
   is a Rust integration test (`tests/oracle.rs`) run by `cargo test`; it enforces the same input checks as the Go
   replay (hashes of cases, runner and lockfile, tool and integrity pins) and ports its self-tests. On the committed
   data the old and the new replay printed byte-identical results for all 1,265 cases. The generator is not part of
   pull request CI: its job runs only by `workflow_dispatch`. Verdicts made from other cases fail the replay.
5. The ABI pin and the manifest version agreement are checked by `tests/manifests.rs` (`cargo test`) in place of the
   `abi` and `versions` jobs.
6. This crate exports the same C symbols as the upstream crate `tree-sitter-typescript`. They are kept
   (ADR-0001 Decision 5) and the clash is documented, not renamed. Verified on 2026-12-02: linking both crates into one
   binary gives no link error, and both `LANGUAGE` constants resolve to the same parser, so one grammar is silently
   replaced. A consumer keeps exactly one of them in its dependency graph; `cargo tree -i tree-sitter-typescript`
   fails with "specification ... is ambiguous" when two are present.

## Consequences

- Tooling, test, CI and documentation change only. Trees stay identical, so this is PATCH-class work. ADR-0001 stays as
  written; this record supersedes it only where it names go-treesitter as the consumer, says consumers pin commits, or
  describes the Go replay and the `abi` and `versions` jobs.
- The Go bindings and the other binding templates may drift because nothing tests them. A change that makes one of them
  a supported consumer again needs its own decision record.
- `tests/oracle.rs` adds the dev-dependencies `serde_json` and `sha2`.
- `test/cst-compare` keeps its C runtime pin in `test/cst-compare/runtime` instead of `oracle/replay`.
