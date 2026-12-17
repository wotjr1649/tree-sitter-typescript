# Moving from 4.0.0 to 5.0.0

5.0.0 vendors the JavaScript grammar from wotjr1649/tree-sitter-javascript v6.0.0, which ends a block-bodied arrow
function before an operator on its line. This is a MAJOR change because the vendored grammar adds external tokens
and because one valid input shape gets a different tree. Node kinds, field names and supertype subtypes are
unchanged. [CHANGELOG](../CHANGELOG.md#unreleased)

## External tokens

Four external tokens follow `_context_await`, before the TypeScript tokens: `_leave_arrow_body`,
`_enter_arrow_block`, `_enter_async_arrow_block` and `_arrow_body_operand`. Every TypeScript external token after
them moves four places (48 external tokens; 4.0.0 has 43 and the same-line type arguments fix adds
`_type_arguments_start`). Code that only uses the generated parser is not affected; a fork of `common/scanner.h`
must insert the same entries in its token enum.

## Full CST comparison against the previous branch state

The comparison covered `examples/`, the pinned example repositories and the `tsc` 7.0.2 oracle cases of 4.0.0:
17,625 TypeScript and 1,459 TSX inputs, compared by node kinds, fields, child order and source ranges, including
`ERROR` and `MISSING` nodes. Two inputs change: the oracle case below (in both grammars) and one vscode fixture that
is an error before and after
(`extensions/copilot/src/extension/prompts/node/test/fixtures/strings.test-example.3.summarized.ts`, a recovery
tree). The same-line type arguments fix changes none of them.

## Trees that change for previously error-free input

Byte ranges use `[start, end)`; `⏎` is a line feed.

### A comment after `async` in an arrow body

`const f = () => { async/* a */⏎/* b */instanceof\u{61}; next(); };`

- 4.0.0 gives `(statement_block (expression_statement (identifier)) (comment) (comment) (expression_statement
  (identifier)) …)`: the statement `async` is `[18, 23)` and `/* a */` (`[23, 30)`) is its sibling.
- 5.0.0 gives `(statement_block (expression_statement (identifier) (comment)) (comment) (expression_statement
  (identifier)) …)`: the statement is `[18, 30)` and holds `/* a */`.

This is how a function body already read the same text. In 4.0.0 the scanner state after `async` in an arrow body
also allowed class-member markers, which a function body does not; arrow bodies now use the function-body state. The
same holds for async arrows and in TSX. A query or walker that expected such a comment as a sibling of the statement
finds it as the statement's last child.

## Input that is now an error

A block-bodied arrow is no operand of a binary, call, member, optional-chain or conditional expression on its line
or inside brackets: `f(() => {} in x);`, `x = () => {}();`, `x = () => {}.a;`, `x = () => {} + 1;`,
`x = (a: T): void => {}();` and the async forms were accepted, and `tsc` rejects them (TS1005). They now have an
`ERROR` node that holds the arrow and the operator. `(() => {})();`, `x = () => {}, y;`, `f(() => {}, 1);`,
`x = a ? () => {} : b;` and `x = () => ({}) + 1;` are unchanged.
