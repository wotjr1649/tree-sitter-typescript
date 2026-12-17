# Moving from 3.5.0 to 4.0.0

The scanner now follows `tsc` at five line breaks where 3.5.0 read one construct and `tsc` reads two, or the
reverse. This is a MAJOR change because some valid inputs that parsed without error in 3.5.0 have different trees.
Queries and tree walkers that match those shapes need updating. Node kinds, field names and supertype subtypes are
unchanged, and `node-types.json` is identical. [CHANGELOG](../CHANGELOG.md#unreleased)

## Full CST comparison against 3.5.0

The comparison covered the test corpus, the `tsc` 7.0.2 oracle cases, `examples/` and the pinned example
repositories: 17,821 TypeScript and 1,526 TSX inputs, compared by node kinds, fields, child order and source ranges,
including `ERROR` and `MISSING` nodes. No input that existed in 3.5.0 changes; the 63 changed inputs per grammar are
the new oracle cases and corpus tests of this release. The shapes below are therefore rare in practice, but a parser
that meets them gives a different tree.

## Trees that change for previously error-free input

The excerpts omit unchanged parts of each tree. Byte ranges use `[start, end)`; `⏎` is a line feed.

### A type member name before a line-broken parameter list

`interface I { a⏎(): void }`

- 3.5.0 gives `(property_signature name: (property_identifier))` in `[14, 15)` followed by
  `(call_signature parameters: (formal_parameters) return_type: (type_annotation …))` in `[16, 24)`.
- 4.0.0 gives one `(method_signature name: (property_identifier) parameters: (formal_parameters) return_type: …)`
  in `[14, 24)`.

The same holds in object types and for string, number and computed names, with `readonly`, and for the names
`get` and `set`. `new⏎()` becomes a `construct_signature`. A member that ends with `;`, `,` or a type annotation
(`a: T⏎(): void`) still gives a `property_signature` and a `call_signature`.

### A block-bodied arrow before a line-broken `(`, `+`, `-` or `<`

`x = () => {}⏎(a);`

- 3.5.0 gives one `expression_statement` `[0, 17)` whose `assignment_expression` has
  `right: (call_expression function: (arrow_function) arguments: (arguments))`.
- 4.0.0 gives `(expression_statement (assignment_expression right: (arrow_function)))` in `[0, 12)` and
  `(expression_statement (parenthesized_expression))` in `[13, 17)`.

`x = () => {}⏎+ 1;` changes from `(binary_expression left: (arrow_function) right: (number))` to the arrow followed
by `(expression_statement (unary_expression))`; `-` is the same. A `<` on the next line starts a `type_assertion`,
a generic arrow function or, in TSX, a JSX element. The arrow can be the value of an assignment, a variable
declarator, `return`, `export default`, a conditional branch or another arrow's body. Arrows with an expression body
and function or class expressions still take the call or operator.

### `async` and a line break before `in` or `instanceof` in a class body

`class C { async⏎in() {} }`

- 3.5.0 gives one `(method_definition name: (property_identifier))` in `[10, 23)`, an async method named `in`.
- 4.0.0 gives `(public_field_definition name: (property_identifier))` for `async` in `[10, 15)` and
  `(method_definition name: (property_identifier))` for `in() {}` in `[16, 23)`.

The same holds for `instanceof`, after `static`, and for a `method_signature` in a declare class.

### A line-broken `[`, `(` or template after the type of `as` or `satisfies`

`v as Y⏎[a];`

- 3.5.0 gives one `expression_statement` `[0, 11)` with `(as_expression (identifier) (lookup_type (type_identifier)
  (type_identifier)))`.
- 4.0.0 gives `(expression_statement (as_expression (identifier) (type_identifier)))` in `[0, 6)` and
  `(expression_statement (array (identifier)))` in `[7, 11)`.

`v as Y[]⏎[a];` keeps its `array_type` and ends there. `v as Y⏎(a);` changes from
`(call_expression function: (as_expression) arguments: (arguments))` to the `as_expression` followed by
`(expression_statement (parenthesized_expression))`, and `v as const⏎[a];` from
`(subscript_expression object: (as_expression) index: (identifier))` to the `as_expression` followed by an `array`
statement. `satisfies` behaves like `as`. A same-line `v as Y[a]` is still a `lookup_type`.

## Other differences

These are error-to-ok fixes and invalid inputs that now give an error; they need no migration: a generator method
after a line-broken method signature (`class C { m(): T⏎*g() {} }`), `async⏎in = 1` as two fields,
`v as Y⏎[a + b];` and a template after an `as` type, and `<`, `.`, `?.` or `?` on the line after a block-bodied
arrow, which `tsc` rejects.
