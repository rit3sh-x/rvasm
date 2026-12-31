web := "web"

default:
    @just --list

# Install the wasm target, wasm-pack and the web dependencies
setup:
    rustup target add wasm32-unknown-unknown
    cd {{web}} && bun install

# Rust
check:
    cargo check --workspace --all-targets

fmt:
    cargo fmt --all
    cd {{web}} && bun run fmt

fmt-check:
    cargo fmt --all -- --check
    cd {{web}} && bun run fmt:check

lint:
    cargo clippy --workspace --all-targets -- -D warnings
    cargo clippy -p riscv-wasm --target wasm32-unknown-unknown -- -D warnings

# Unit, fixture and oracle tests
test:
    cargo test --workspace

# Fixture goldens from the LLVM and qemu oracles
golden:
    cargo run -q -p riscv-testkit --bin golden

golden-check:
    cargo run -q -p riscv-testkit --bin golden -- --check

# Terminal UI on a source file: `just tui fixtures/programs/fibonacci.s`
tui file *args:
    cargo run -q --release -p rvasm -- {{file}} {{args}}

# Assemble without the UI: `just build-asm prog.s --format elf -o prog`
build-asm file *args:
    cargo run -q --release -p rvasm -- build {{file}} {{args}}

# Web
wasm:
    cd {{web}} && bun run wasm

dev:
    cd {{web}} && bun run dev

web-check:
    cd {{web}} && bun run check
    cd {{web}} && bun run lint

build:
    cd {{web}} && bun run build

# Everything CI should run
ci: fmt-check lint golden-check web-check build

clean:
    cargo clean
    rm -rf {{web}}/dist {{web}}/src/lib/wasm
