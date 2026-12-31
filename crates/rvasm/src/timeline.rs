use riscv_sim::{SimSnapshot, StageName};

const MAX_ROWS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellState {
    Run,
    Stall,
    Flush,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub stage: StageName,
    pub state: CellState,
}

impl Cell {
    pub const fn letter(self) -> char {
        match self.stage {
            StageName::If => 'F',
            StageName::Id => 'D',
            StageName::Ex => 'X',
            StageName::Mem => 'M',
            StageName::Wb => 'W',
        }
    }
}

/// One dynamic instruction instance. `cells[i]` is its occupancy at cycle `start + i`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub pc: u64,
    pub disasm: String,
    pub start: u64,
    pub cells: Vec<Cell>,
    pub done: bool,
}

impl Row {
    pub fn cell_at(&self, cycle: u64) -> Option<Cell> {
        let index = usize::try_from(cycle.checked_sub(self.start)?).ok()?;
        self.cells.get(index).copied()
    }
}

/// The cycle-by-instruction grid, built by folding one snapshot per cycle. The simulator's own
/// history covers retired instructions only, so flushed and in-flight ones need this fold.
#[derive(Debug, Clone, Default)]
pub struct Timeline {
    pub rows: Vec<Row>,
    pub cycle: Option<u64>,
}

impl Timeline {
    pub fn clear(&mut self) {
        self.rows.clear();
        self.cycle = None;
    }

    pub fn first_cycle(&self) -> u64 {
        self.rows
            .first()
            .map_or(self.cycle.unwrap_or(0), |r| r.start)
    }

    pub fn fold(&mut self, snap: &SimSnapshot) {
        match self.cycle {
            Some(c) if snap.cycle <= c => {
                if snap.cycle == 0 {
                    self.clear();
                } else {
                    return;
                }
            }
            Some(c) if snap.cycle > c + 1 => self.clear(),
            _ => {}
        }
        let active: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.done)
            .map(|(i, _)| i)
            .collect();
        let mut matched = vec![false; self.rows.len()];

        for (k, slot) in snap.pipeline.iter().enumerate().rev() {
            let Some(pc) = slot.pc.filter(|_| !slot.bubble) else {
                continue;
            };
            let state = if slot.flushed {
                CellState::Flush
            } else if slot.stalled {
                CellState::Stall
            } else {
                CellState::Run
            };
            let cell = Cell {
                stage: slot.stage,
                state,
            };
            let behind = k.checked_sub(1);
            let wanted = if slot.stalled {
                [Some(k), behind]
            } else {
                [behind, Some(k)]
            };
            let hit = wanted.into_iter().flatten().find_map(|stage| {
                active.iter().copied().find(|&i| {
                    !matched[i]
                        && self.rows[i].pc == pc
                        && self.rows[i]
                            .cells
                            .last()
                            .is_some_and(|c| c.stage as usize == stage)
                })
            });
            match hit {
                Some(i) => {
                    self.rows[i].cells.push(cell);
                    matched[i] = true;
                }
                None => {
                    self.rows.push(Row {
                        pc,
                        disasm: slot.disasm.clone(),
                        start: snap.cycle,
                        cells: vec![cell],
                        done: false,
                    });
                    matched.push(true);
                }
            }
        }
        for &i in &active {
            if !matched[i] {
                self.rows[i].done = true;
            }
        }
        if self.rows.len() > MAX_ROWS {
            let excess = self.rows.len() - MAX_ROWS;
            let _ = self.rows.drain(..excess);
        }
        self.cycle = Some(snap.cycle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riscv_asm::assemble;
    use riscv_isa::IsaConfig;
    use riscv_sim::{LoadImage, SimConfig, Simulator};

    fn run(source: &str, cycles: usize) -> Timeline {
        let program = assemble(source, &IsaConfig::RV32I);
        let mut sim = Simulator::new(
            LoadImage::from_program(&program).unwrap(),
            SimConfig::default(),
        );
        let mut tl = Timeline::default();
        for _ in 0..cycles {
            sim.step();
            tl.fold(&sim.snapshot());
        }
        tl
    }

    #[test]
    fn independent_instructions_walk_the_pipe() {
        let tl = run("addi a0, zero, 1\naddi a1, zero, 2\nebreak\n", 5);
        let first = &tl.rows[0];
        let letters: String = first.cells.iter().map(|c| c.letter()).collect();
        assert_eq!(letters, "FDXMW");
        assert_eq!(first.start, 1);
    }

    #[test]
    fn load_use_shows_a_stall_cell() {
        let tl = run("lw a0, 0(sp)\naddi a1, a0, 1\nebreak\n", 8);
        let addi = tl
            .rows
            .iter()
            .find(|r| r.disasm.starts_with("addi"))
            .unwrap();
        assert!(addi.cells.iter().any(|c| c.state == CellState::Stall));
    }

    #[test]
    fn taken_branch_leaves_flushed_cells() {
        let tl = run("beq zero, zero, t\nnop\nnop\nt: ebreak\n", 8);
        assert!(
            tl.rows
                .iter()
                .flat_map(|r| &r.cells)
                .any(|c| c.state == CellState::Flush)
        );
    }
}
