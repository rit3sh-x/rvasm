//! The JavaScript-facing seam over `riscv-asm` and `riscv-sim`, built with `wasm-bindgen`.

pub mod dto;

use riscv_asm::{ElfError, IsaConfig, Layout};
use tsify::{Ts, Tsify};
use wasm_bindgen::prelude::*;

use crate::dto::{
    AssembleResult, BuildError, CreateError, SimConfig, SimSnapshot, TargetInfo, Vocabulary,
};

fn parse_target(target: &str) -> Result<(String, IsaConfig), JsError> {
    let id = target.trim().to_ascii_lowercase();
    let isa = id
        .parse::<IsaConfig>()
        .map_err(|e| JsError::new(&format!("unknown target `{target}`: {e}")))?;
    Ok((id, isa))
}

/// The preset targets, in display order.
#[wasm_bindgen(js_name = listTargets)]
pub fn list_targets() -> Result<Vec<Ts<TargetInfo>>, JsError> {
    IsaConfig::PRESETS
        .iter()
        .map(|(id, isa)| Ok(dto::target_info(id, isa).into_ts()?))
        .collect()
}

/// Describes any ISA string the assembler accepts, such as `rv32imc_zbb`. Throws for an
/// unknown target.
#[wasm_bindgen(js_name = describeTarget)]
pub fn describe_target(target: &str) -> Result<Ts<TargetInfo>, JsError> {
    let (id, isa) = parse_target(target)?;
    Ok(dto::target_info(&id, &isa).into_ts()?)
}

/// Assembles `source`. Never throws for bad source; throws only for an unknown target.
#[wasm_bindgen]
pub fn assemble(source: &str, target: &str) -> Result<Ts<AssembleResult>, JsError> {
    let (id, isa) = parse_target(target)?;
    let program = riscv_asm::assemble(source, &isa);
    Ok(dto::assemble_result(&id, source, &program).into_ts()?)
}

/// Mnemonics, registers and CSRs for highlighting and completion on `target`.
#[wasm_bindgen]
pub fn vocabulary(target: &str) -> Result<Ts<Vocabulary>, JsError> {
    let (_, isa) = parse_target(target)?;
    Ok(dto::vocabulary(&isa).into_ts()?)
}

/// A static Linux executable of `source`, linked with `.text` at `0x1_0000`.
#[wasm_bindgen(js_name = buildElf)]
pub fn build_elf(source: &str, target: &str) -> Result<Vec<u8>, JsValue> {
    let (_, isa) = parse_target(target)?;
    let program = riscv_asm::assemble_with(source, &isa, Layout::LINUX);
    program.to_elf().map_err(|error| {
        let diagnostics = match error {
            ElfError::HasErrors => dto::diagnostics(source, &program),
            ElfError::AddressSpace(_) => Vec::new(),
        };
        let error = BuildError {
            message: error.to_string(),
            diagnostics,
        };
        error
            .into_ts()
            .map_or_else(|e| JsError::from(e).into(), JsValue::from)
    })
}

/// A program loaded into the simulator. Call `free()` when done with it.
#[wasm_bindgen]
#[derive(Debug)]
pub struct Simulator {
    inner: riscv_sim::Simulator,
}

#[wasm_bindgen]
impl Simulator {
    /// Throws a `CreateError` (`{ diagnostics }`) when the source does not assemble, and an
    /// `Error` for an unknown target.
    pub fn create(source: &str, target: &str, config: Ts<SimConfig>) -> Result<Simulator, JsValue> {
        let config: SimConfig = config.to_rust().map_err(JsError::from)?;
        let (_, isa) = parse_target(target)?;
        let program = riscv_asm::assemble(source, &isa);
        let Ok(image) = riscv_sim::LoadImage::from_program(&program) else {
            let error = CreateError {
                diagnostics: dto::diagnostics(source, &program),
            };
            return Err(error.into_ts().map_err(JsError::from)?.into());
        };
        Ok(Simulator {
            inner: riscv_sim::Simulator::new(image, config.into()),
        })
    }

    /// One cycle when pipelined, one instruction otherwise.
    pub fn step(&mut self) -> Result<Ts<SimSnapshot>, JsError> {
        self.inner.step();
        self.snapshot()
    }

    pub fn run(
        &mut self,
        #[wasm_bindgen(js_name = "maxCycles")] max_cycles: u32,
    ) -> Result<Ts<SimSnapshot>, JsError> {
        let _ = self.inner.run(u64::from(max_cycles));
        self.snapshot()
    }

    pub fn reset(&mut self) -> Result<Ts<SimSnapshot>, JsError> {
        self.inner.reset();
        self.snapshot()
    }

    pub fn snapshot(&self) -> Result<Ts<SimSnapshot>, JsError> {
        Ok(dto::snapshot(&self.inner.snapshot()).into_ts()?)
    }

    #[wasm_bindgen(js_name = readMemory)]
    pub fn read_memory(&self, address: f64, length: u32) -> Vec<u8> {
        self.inner.read_memory(address as u64, length as usize)
    }
}
