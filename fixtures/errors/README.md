# Error fixtures

Each `<name>.s` must fail to assemble. Its `<name>.expected` lists one diagnostic per line, in source order:

```
LINE:COL error KIND
```

`LINE` and `COL` are 1-based. `COL` counts characters from the start of the line. `KIND` is one of the stable identifiers below. Messages are free to change; the kind, line and column are the contract. Each `.s` file records LLVM's own message in a trailing `# llvm:` comment for reference.

The `golden` binary checks that LLVM (`llvm-mc`, then `ld.lld`) rejects every file. When `llvm-mc` reports the errors, the set of lines must equal the lines in `.expected`. Columns are not compared, because LLVM points some errors at the mnemonic and we point them at the operand.

## Kinds

| Kind | Meaning | Column points at |
| --- | --- | --- |
| `unknown-mnemonic` | No instruction, pseudo-instruction or alias has this name | the mnemonic |
| `unknown-register` | An operand in a register position is not a register name for that register file | the operand |
| `invalid-operand` | The operand is a valid token of the wrong kind or class (immediate for a register, `t0` where `c.lw` needs x8-x15) | the operand |
| `wrong-operand-count` | Too few or too many operands | the mnemonic when too few, the first surplus operand when too many |
| `immediate-out-of-range` | A constant does not fit the field | the operand |
| `misaligned-offset` | A constant is in range but not a multiple of the required alignment | the operand |
| `branch-out-of-range` | A branch or jump target cannot be reached even after relaxation | the target operand |
| `undefined-symbol` | A referenced symbol is never defined | the operand naming it |
| `duplicate-symbol` | A label is defined twice | the second definition |
| `extension-not-enabled` | The instruction needs an extension missing from the target | the mnemonic |
| `xlen-mismatch` | The instruction exists only for the other XLEN | the mnemonic |
| `unknown-csr` | Not a CSR name and not an integer in `[0, 4095]` | the operand |
| `non-constant-expression` | The value must be known at layout time (`li` of a label) | the operand |
| `invalid-relocation` | A relocation operator is misused (`%pcrel_lo` of a label without a `%pcrel_hi`) | the operand |
| `unterminated-string` | A string literal has no closing quote | the opening quote |
| `invalid-number` | A numeric literal has a digit outside its base | the literal |
| `unknown-directive` | A `.name` directive is not supported | the directive |
| `syntax-error` | An unexpected token (a missing comma, stray text) | the unexpected token |
