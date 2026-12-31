//! Terminal UI and CLI for the RISC-V assembler and pipeline simulator.

pub mod action;
pub mod app;
pub mod cli;
pub mod headless;
pub mod hexdump;
pub mod input;
pub mod runtime;
pub mod session;
pub mod syntax;
pub mod theme;
pub mod timeline;
pub mod ui;
pub mod update;

use std::process::ExitCode;

use clap::{CommandFactory, Parser};

use crate::cli::{Cli, Command};

pub fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Some(Command::Build(args)) => headless::run(&args),
        None => match cli.open.file {
            Some(file) => runtime::run(&file, cli.open.target, cli.open.watch),
            None => {
                let _ = Cli::command().print_help();
                ExitCode::from(2)
            }
        },
    }
}
