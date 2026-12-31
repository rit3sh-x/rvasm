# Fixture Corpus

Test assembly files and their expected outputs (goldens). Goldens are generated using LLVM, not this project's assembler.

| Directory | Files | Expected output |
|---|---|---|
| `asm/` | `<name>.s` | `<name>.expected` (LLVM output) |
| `programs/` | `<name>.s` | `<name>.golden` (LLVM) and `<name>.expected` (QEMU-verified) |
| `errors/` | `<name>.s` | `<name>.expected` (manually written and checked with LLVM) |

Each assembly file must specify its target in a comment within the first five lines, for example `# target: rv32imc`. Each file should test one topic.

## Regenerating and checking

```sh
# Regenerate goldens and verify programs and errors.
cargo run -q -p riscv-testkit --bin golden

# Check for differences without changing files.
cargo run -q -p riscv-testkit --bin golden -- --check
```

`just golden` and `just golden-check` run the same commands.

Both modes produce deterministic results. Write mode also removes goldens whose source files no longer exist.

Programs are run using QEMU (`qemu-riscv32` or `qemu-riscv64`). If QEMU is unavailable, these tests are skipped with a notice.

The `golden` binary is a small wrapper around `riscv-testkit`. All crates use this crate to access fixtures and run oracle checks.

## Oracle pipeline

LLVM assembles each source file, then `ld.lld` links it using `crates/riscv-testkit/link.ld`.

The linker script defines a fixed memory layout:

- `.text` starts at `0x00000000`.
- `.data` starts at `0x10000000`.
- `.rodata`, `.sdata`, and `.bss` follow in that order, with their required alignment.

The section order is fixed, regardless of the order in the source file. Other sections are not supported by the linker script.

## Target and extensions

The target is parsed into a `riscv_isa::IsaConfig`. This determines the LLVM triple and `-mattr` flags.

For example:

- `rv64gc` becomes `riscv64` with `+m,+a,+f,+d,+c,+zicsr,+zifencei,-relax`.
- `rv32imc` becomes `riscv32` with `+m,+c,-relax`.

Implied extensions are added automatically (`d` implies `f`, and `f` implies `zicsr`). Invalid targets are rejected.

`riscv_testkit::llvm::mattr` is the single implementation of this mapping.

## Golden file format

Files in `asm/` and `programs/` use this format:

```text
# target: rv32imc
# oracle: llvm
00000000: 0529
00000002: 10000597
[.data]
10000000: 01 00 00 00
```

- The first two lines specify the target and oracle.
- `# oracle: manual` is reserved for manually verified goldens.
- Instructions appear as addresses followed by their encoded bytes in hexadecimal.
- 16-bit instructions have 4 hex digits; 32-bit instructions have 8.
- Data sections appear after `.text`, in address order.
- Each data line contains up to 16 bytes.
- `.bss` stores only its size, not its contents.

The `.text` section must contain instructions only. Data directives inside `.text` are rejected because this format cannot represent them.

## Program output

Each `programs/<name>.expected` file contains the exact stdout output, followed by:

```text
exit: N
```

`N` is the program's exit code.

Programs use Linux-compatible write and exit syscalls (`a7=64` and `a7=93`). They do not read `gp` or depend on a specific initial stack pointer.

QEMU runs use `.text` at `0x10000` because QEMU-user cannot map page zero. Programs use PC-relative code, so this does not change their behaviour.

## Error fixtures

Each `errors/<name>.expected` file contains one diagnostic per line:

```text
LINE:COL error KIND
```

See [`errors/README.md`](errors/README.md) for the supported error kinds and column rules.
