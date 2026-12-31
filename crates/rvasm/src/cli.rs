use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use riscv_isa::IsaConfig;

#[derive(Debug, Parser)]
#[command(
    name = "rvasm",
    version,
    about = "RISC-V assembler and 5-stage pipeline simulator",
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
    #[command(flatten)]
    pub open: OpenArgs,
}

#[derive(Debug, Args)]
pub struct OpenArgs {
    /// Assembly file to open in the terminal UI.
    pub file: Option<PathBuf>,
    /// Target ISA, for example rv32imc or rv64gc. Defaults to the file's `# target:` header, else rv32imc.
    #[arg(long)]
    pub target: Option<IsaConfig>,
    /// Reassemble whenever the file changes on disk.
    #[arg(short, long)]
    pub watch: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Assemble without the UI. Diagnostics go to stderr and errors exit with code 1.
    Build(BuildArgs),
}

#[derive(Debug, Args)]
pub struct BuildArgs {
    pub file: PathBuf,
    #[arg(long)]
    pub target: Option<IsaConfig>,
    #[arg(long, value_enum, default_value_t = Format::Hex)]
    pub format: Format,
    /// Write the output to this file instead of stdout.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    /// Text words as `ADDR: WORD` lines, then one block per data section.
    Hex,
    /// Every loaded section in one flat binary image.
    Bin,
    /// Address, encoding, disassembly and source for each instruction.
    Listing,
    /// Symbol table.
    Symbols,
    /// The legacy `.mc` format.
    Mc,
    /// A static Linux executable linked at `.text` 0x10000.
    Elf,
}
