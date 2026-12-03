# ADR-0003: Keep only the Rust binding

- Status: accepted (owner decision, 2026-12-03)
- Date: 2026-12-03

## Context

ADR-0002 decided that the consumers are Rust programs that depend on a git tag, and that the binding template files for
Node, Python, Go, Swift and C stay in the repository but are no longer tested in CI. Nothing tests them, so they drift,
and they still have to be kept in step with every version bump. No Go, Node, Python, Swift or C consumer exists.

## Decision

1. This supersedes the part of ADR-0002 Decision 2 that keeps the binding templates ("stay in the repository but are no
   longer tested"). Removed: `bindings/go`, `bindings/c`, `bindings/node`, `bindings/python`, `bindings/swift`, `go.mod`,
   `go.sum`, `CMakeLists.txt`, `Makefile`, `Package.swift`, `Package.resolved`, `binding.gyp`, `setup.py`, `pyproject.toml`,
   `MANIFEST.in`, `common/common.mak` and the per-grammar `Makefile`s (they built the C library from `bindings/c`).
2. `bindings/rust` stays. `package.json` stays only to pin `tree-sitter-cli` and run lint; its binding fields,
   install script and runtime dependencies are dropped. `tree-sitter.json` sets `bindings` to Rust only.
3. `test/cst-compare` is removed (it pinned its runtime through a Go module); this supersedes the part of ADR-0002
   Decision 3 and Consequences that keep it as a manual tool. `test/perf` stays.
4. `tests/manifests.rs` no longer reads the removed manifests; the version agreement covers `package.json`,
   `package-lock.json`, `tree-sitter.json`, `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md`.

## Consequences

- Trees and the Rust API are identical: PATCH-class tooling work.
- Past releases keep their binding files at their tags; `docs/migrating-from-*.md` stay as historical guides.
- A change that makes another language a supported consumer needs its own decision record and restores that binding.
