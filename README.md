# RISC-V Assembler and Simulator

A RISC-V assembler, disassembler and 5-stage pipeline simulator written in Rust. It runs in the browser through WebAssembly, in the terminal as a ratatui app, and as a command-line tool that can emit Linux executables.

The assembler matches LLVM (`llvm-mc` with `ld.lld`) byte for byte on every fixture, including auto-compression, branch relaxation and the `li` materialization sequences.

## What it supports

**Targets.** RV32 and RV64, selected by an ISA string such as `rv32i`, `rv32im`, `rv32imc`, `rv64i`, `rv64im` or `rv64gc`. Extensions can be added individually, as in `rv32imc_zbb`.

**Extensions.** I, M, A, F, D, C, Zicsr, Zifencei, Zba, Zbb and Zbs. The assembler rejects an instruction that the selected target does not include.

**Formats.** R, I, S, B, U and J, plus the compressed formats CR, CI, CSS, CIW, CL, CS, CA, CB and CJ.

**Language.**
- Labels with forward references, and numeric local labels (`1:`, `1b`, `1f`).
- Integer literals in decimal, hex, binary and octal, plus character, float and string literals with escape sequences.
- Expressions with LLVM semantics, `%hi`/`%lo`/`%pcrel_hi`/`%pcrel_lo`, and register ABI aliases.
- Pseudo-instructions such as `li`, `la`, `call`, `tail`, `mv`, `nop`, `ret` and `j`.
- Macros and `.rept`.

**Directives.**
- Sections and symbols: `.text`, `.data`, `.rodata`, `.bss`, `.section`, `.globl`/`.global`, `.local`, `.weak` and `.hidden`.
- Data and strings: `.byte` through `.dword`, `.ascii`, `.asciz` and `.string`.
- Alignment and allocation: `.align`, `.balign`, `.p2align`, `.space`, `.zero` and `.fill`.
- Symbol definitions: `.equ` and `.set`.
- Options, attributes and raw instructions: `.option`, `.attribute` and `.insn`.
- TLS: `.tdata` and `.tbss`.
- Debug directives (`.cfi_*`, `.file` and `.loc`) are accepted and ignored.

**Diagnostics.** Every error carries a source span and a stable kind, such as `unknown-mnemonic` or `immediate-out-of-range`. The CLI renders them rustc-style, and the web editor underlines them.

**Outputs.** Hex, flat binary, listing with disassembly, symbol table, section map, the legacy `.mc` format, and a static ELF executable.

**Simulator.** A functional hart plus a separate 5-stage timing model (IF, ID, EX, MEM, WB). The timing model has toggleable forwarding (EX to EX, MEM to EX, MEM to MEM), load-use stalls, and four branch predictors: none, static not-taken, 1-bit and 2-bit (with a BHT and BTB). It supports syscalls 93/10 (exit), 64 (write), 1 (print int), 4 (print string) and 11 (print char).

## Quick start

You need Rust 1.101.0, [Bun](https://bun.sh) & [just](https://github.com/casey/just).

```sh
just setup
just dev
just tui fixtures/programs/fibonacci.s
```

With [Nix](https://nixos.org) on Linux, `nix develop` opens a shell with LLVM 18 and qemu versions the tests compare against. Without LLVM and qemu those tests skip.

### Command line

```sh
rvasm prog.s                              # TUI: assemble and simulate
rvasm prog.s --watch                      # reassemble on every save
rvasm build prog.s --format listing       # hex | bin | listing | symbols | mc | elf
rvasm build prog.s --target rv64gc --format hex -o prog.hex
```

The target comes from `--target`, then from a `# target: rv32imc` header line in the file, then defaults to `rv32imc`.

### Running on Linux

`--format elf` writes a static executable with `.text` at `0x10000`. Linux cannot map address 0, so addresses in the ELF differ from the listing by `0x10000`.

```sh
rvasm build prog.s --format elf -o prog
qemu-riscv32 ./prog     # on x86 or Arm hosts; use qemu-riscv64 for RV64 targets
./prog                  # on a RISC-V Linux machine
```

Only the Linux syscalls work in an executable, which are `write` (64) and `exit` (93). The print syscalls (1, 4 and 11) exist only in the simulator.

## Testing

```sh
just test          # every Rust suite
just lint          # clippy with warnings denied, native and wasm32
just golden-check  # regenerate goldens from LLVM and qemu and diff them
just web-check     # svelte-check plus Vitest against the real wasm engine
just ci            # all of the above
```

The fixture corpus has three parts:
- **`fixtures/asm`.** Sources with LLVM-generated encodings.
- **`fixtures/errors`.** Sources with the expected `line:col kind` of each diagnostic.
- **`fixtures/programs`.** Complete programs with the stdout and exit code qemu produced.

The same corpus drives the assembler, the simulator, the CLI, the WASM engine and the browser tests. Tests that need LLVM 18 or qemu-user print a notice and skip when the tools are absent. See [`fixtures/README.md`](fixtures/README.md) for the format.

## License

MIT
