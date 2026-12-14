# Upstream pull requests

Open pull requests of [tree-sitter/tree-sitter-typescript](https://github.com/tree-sitter/tree-sitter-typescript/pulls) as
of 2026-12-14, with the decision taken here (ADR-0001: upstream changes are adopted deliberately). Syntax is judged
against `tsc` 7.0.2 as pinned in [`oracle/package.json`](../oracle/package.json). **Handled** means: `tsc` accepts the
inputs listed in the "Reason / checked with" column and the `typescript` grammar at `main` parses them without an error
(the `tsx` grammar was checked only for #371), so nothing needs to be adopted. Adopted pull requests keep their authors' commits; an adaptation is a separate commit of the same pull
request here. Never open pull requests, issues or comments upstream from this work.

| Upstream | Title | Decision | Reason / checked with |
| --- | --- | --- | --- |
| [#374](https://github.com/tree-sitter/tree-sitter-typescript/pull/374) | fix: allow a predefined type name as a tuple element label | Adopted, adapted in [#47](https://github.com/wotjr1649/tree-sitter-typescript/pull/47) | Real defect: `[string: number]` is valid. Adapted so that `unique symbol` stays no label (tsc rejects `[unique symbol: string]`) and a label stays a leaf `identifier`. |
| [#302](https://github.com/tree-sitter/tree-sitter-typescript/pull/302) | feat: allow global declarations in modules | Adopted, adapted in [#48](https://github.com/wotjr1649/tree-sitter-typescript/pull/48) | Real defect (`@types/node` uses `global { }` in `declare module`). As written it breaks `global` as an identifier (`global.foo`, `f(global)`) and accepts `x = global { }`; adapted to a statement plus a reserved identifier. |
| [#385](https://github.com/tree-sitter/tree-sitter-typescript/pull/385) | fix: parse an import type as the type argument of a call | Handled | `f<import("m").T>(x)`, `g<typeof import("m")>()` |
| [#384](https://github.com/tree-sitter/tree-sitter-typescript/pull/384) | fix: parse `import('m').T` wherever a primary type can appear | Handled | `type Z = import("m").A.B`, `import("m").A[]`, `import("m").A \| import("m").B`, `let x: import("m").T<U>`, `typeof import("m").x` |
| [#383](https://github.com/tree-sitter/tree-sitter-typescript/pull/383) | fix: parse `import(...)` and `typeof import(...)` as the first type argument | Handled | as #385 |
| [#382](https://github.com/tree-sitter/tree-sitter-typescript/pull/382) | fix: parse object/array/function type arguments on a tagged template call | Handled | `tag<{a: number}>\`x\``, `tag<string[]>\`y\``, `tag<() => void>\`z\`` |
| [#381](https://github.com/tree-sitter/tree-sitter-typescript/pull/381) | fix: let accessor compose with other modifiers and be a member name | Handled | `static accessor`, `accessor accessor = 1`, `private/override/readonly/declare accessor`, `accessor()`, `accessor;` |
| [#376](https://github.com/tree-sitter/tree-sitter-typescript/pull/376) | Explicitly inherit highlights from JavaScript | Not reviewed | Query change; not checked in this review. |
| [#375](https://github.com/tree-sitter/tree-sitter-typescript/pull/375) | fixes #367 | Handled | `g<typeof import("m")>()` (upstream issue #367) |
| [#371](https://github.com/tree-sitter/tree-sitter-typescript/pull/371) | fix: accept bare ampersands in JSX text | Handled | `<div>a & b</div>` in TSX |
| [#365](https://github.com/tree-sitter/tree-sitter-typescript/pull/365) | fix: parse import() type members with type arguments | Handled | `let x: import("m").T<U>` |
| [#363](https://github.com/tree-sitter/tree-sitter-typescript/pull/363) | add zig bindings and build | Not adopted | Another ecosystem; only the Rust binding is kept (ADR-0003). |
| [#361](https://github.com/tree-sitter/tree-sitter-typescript/pull/361) | feat: support variance annotations on type parameters (TypeScript 4.7) | Handled | `type A<in out T> = T`, `interface I<in T> {}`, `class C<out T> {}` |
| [#360](https://github.com/tree-sitter/tree-sitter-typescript/pull/360) | feat: support `export type *` and `export type * as Ns` re-exports | Handled | `export type * from "m"`, `export type * as ns from "m"` |
| [#359](https://github.com/tree-sitter/tree-sitter-typescript/pull/359) | dev: base `make` on sources, use project-local TS | Not adopted | The Makefiles were removed with the non-Rust bindings (ADR-0003). |
| [#358](https://github.com/tree-sitter/tree-sitter-typescript/pull/358) | fix: parse `export type *` | Handled | as #360 |
| [#357](https://github.com/tree-sitter/tree-sitter-typescript/pull/357) | feat: bump tree-sitter-javascript to 0.25, update CI and regenerate parsers | Not adopted | This repository vendors its own JavaScript grammar (see NOTICE). |
| [#356](https://github.com/tree-sitter/tree-sitter-typescript/pull/356) | Fix JSDoc lint errors in define-grammar.js | Not reviewed | Lint-only; not checked in this review. |
| [#355](https://github.com/tree-sitter/tree-sitter-typescript/pull/355), [#354](https://github.com/tree-sitter/tree-sitter-typescript/pull/354) | Dependabot / CI upgrade of GitHub Actions | Not adopted | This repository's workflows are its own (ADR-0002). |
| [#350](https://github.com/tree-sitter/tree-sitter-typescript/pull/350) | fix: parse type arguments on tagged template call | Handled | as #382 |
| [#349](https://github.com/tree-sitter/tree-sitter-typescript/pull/349) | Add getting started docs | Not adopted | Documentation of the upstream layout. |
| [#347](https://github.com/tree-sitter/tree-sitter-typescript/pull/347) | Add `import_clause` field to `import_statement` | Not adopted | Adds a field to a node of valid input; needs an owner decision (MINOR addition, no check of consumers). |
| [#342](https://github.com/tree-sitter/tree-sitter-typescript/pull/342), [#332](https://github.com/tree-sitter/tree-sitter-typescript/pull/332) | optional type arguments in a template call, instantiation expressions with template literals | Handled | `a<T>\`t\``, `f<T>\`${x}\`` |
| [#338](https://github.com/tree-sitter/tree-sitter-typescript/pull/338), [#315](https://github.com/tree-sitter/tree-sitter-typescript/pull/315) | CMake fix, Python usage docs | Not adopted | Other bindings were removed (ADR-0003). |
| [#310](https://github.com/tree-sitter/tree-sitter-typescript/pull/310) | fix: move method decorators into method_decorator field | Not adopted | Changes the tree of valid input (a MAJOR change under AGENTS.md); needs an owner decision. |

## Known gaps from upstream issues

Inputs that `tsc` 7.0.2 accepts and the grammars at `main` reject (checked on 2026-12-14); none has a fix here yet:

- A tuple label named like a keyword other than the predefined types: `undefined`, `null`, `this`, `typeof`, `keyof`,
  `readonly`, `infer`, `new`, `function` (`type T = [undefined: 1]`). Upstream issue
  [#378](https://github.com/tree-sitter/tree-sitter-typescript/issues/378).
- `abstract` as a class field or method name: `class A { abstract = 1; }`, `class A { abstract() {} }` (the interface,
  type literal and object literal forms parse). Upstream issue
  [#377](https://github.com/tree-sitter/tree-sitter-typescript/issues/377).
- `typeof super.x` in a type position inside a class member. Upstream issue
  [#388](https://github.com/tree-sitter/tree-sitter-typescript/issues/388).
