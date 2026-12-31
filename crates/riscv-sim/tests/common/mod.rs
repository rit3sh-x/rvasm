#![allow(dead_code)]

use riscv_isa::IsaConfig;
use riscv_sim::{BranchPredictor, LoadImage, Segment, SimConfig};
use riscv_testkit::{Block, Corpus, Fixture, Golden, ProgramExpectation, fixtures};

/// The image of a `programs/<name>.golden`. `.bss` blocks need no segment: memory is zero-filled.
pub fn image_of_golden(golden: &Golden) -> LoadImage {
    let mut image = image_of_bytes(golden.target, golden.text_bytes());
    image
        .segments
        .extend(golden.blocks.iter().filter_map(|block| match block {
            Block::Bytes { address, bytes, .. } => Some(Segment {
                address: *address,
                bytes: bytes.clone(),
            }),
            Block::Bss { .. } => None,
        }));
    image
}

pub struct Program {
    pub fixture: Fixture,
    pub image: LoadImage,
    pub expected: ProgramExpectation,
}

pub fn programs() -> Vec<Program> {
    fixtures(Corpus::Programs)
        .into_iter()
        .map(|fixture| Program {
            image: image_of_golden(&fixture.golden()),
            expected: fixture.program_expectation(),
            fixture,
        })
        .collect()
}

/// Non-pipelined, then pipelined with and without forwarding under every predictor.
pub fn all_configs() -> Vec<SimConfig> {
    let mut configs = vec![SimConfig {
        pipeline: false,
        ..SimConfig::default()
    }];
    for forwarding in [true, false] {
        for branch_prediction in BranchPredictor::ALL {
            configs.push(SimConfig {
                pipeline: true,
                forwarding,
                branch_prediction,
            });
        }
    }
    configs
}

/// A `.text`-only image of `insts`, encoded as 32-bit instructions from address 0.
pub fn image_of(isa: IsaConfig, insts: &[riscv_isa::Inst]) -> LoadImage {
    let bytes: Vec<u8> = insts
        .iter()
        .flat_map(|i| riscv_isa::encode(i, &isa).expect("encodable").to_le_bytes())
        .collect();
    image_of_bytes(isa, bytes)
}

/// A `.text`-only image of raw code bytes at address 0.
pub fn image_of_bytes(isa: IsaConfig, bytes: Vec<u8>) -> LoadImage {
    let end = bytes.len() as u64;
    LoadImage {
        isa,
        entry: 0,
        segments: vec![Segment { address: 0, bytes }],
        text_range: 0..end,
    }
}
