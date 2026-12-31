use crate::info::InstClass;

/// Branch prediction strategy used by the fetch stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BranchPredictor {
    /// No prediction: fetch stalls after a branch or jump until it resolves in EX.
    None,
    /// Always fetch the fall-through instruction.
    #[default]
    StaticNotTaken,
    /// One history bit per BHT entry, plus a BTB for targets.
    OneBit,
    /// Two-bit saturating counters per BHT entry, plus a BTB for targets.
    TwoBit,
}

impl BranchPredictor {
    pub const ALL: [BranchPredictor; 4] = [
        BranchPredictor::None,
        BranchPredictor::StaticNotTaken,
        BranchPredictor::OneBit,
        BranchPredictor::TwoBit,
    ];

    /// The contract's spelling: `"none"`, `"static-not-taken"`, `"1-bit"`, `"2-bit"`.
    pub const fn name(self) -> &'static str {
        match self {
            BranchPredictor::None => "none",
            BranchPredictor::StaticNotTaken => "static-not-taken",
            BranchPredictor::OneBit => "1-bit",
            BranchPredictor::TwoBit => "2-bit",
        }
    }

    pub fn from_name(name: &str) -> Option<BranchPredictor> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }
}

pub(crate) const TABLE_ENTRIES: usize = 64;

/// Where fetch goes after an instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Prediction {
    Next(u64),
    /// No prediction: wait for the instruction to resolve.
    Wait,
}

/// BHT (indexed by `pc >> 1`) and direct-mapped BTB (tagged by full pc).
#[derive(Debug, Clone)]
pub(crate) struct Predictor {
    kind: BranchPredictor,
    bht: [u8; TABLE_ENTRIES],
    btb: [Option<(u64, u64)>; TABLE_ENTRIES],
}

fn index(pc: u64) -> usize {
    ((pc >> 1) as usize) % TABLE_ENTRIES
}

impl Predictor {
    pub(crate) fn new(kind: BranchPredictor) -> Predictor {
        let initial = match kind {
            BranchPredictor::TwoBit => 1,
            _ => 0,
        };
        Predictor {
            kind,
            bht: [initial; TABLE_ENTRIES],
            btb: [None; TABLE_ENTRIES],
        }
    }

    fn btb_target(&self, pc: u64) -> Option<u64> {
        self.btb[index(pc)]
            .filter(|(tag, _)| *tag == pc)
            .map(|(_, target)| target)
    }

    fn predicts_taken(&self, pc: u64) -> bool {
        let state = self.bht[index(pc)];
        match self.kind {
            BranchPredictor::OneBit => state == 1,
            BranchPredictor::TwoBit => state >= 2,
            BranchPredictor::None | BranchPredictor::StaticNotTaken => false,
        }
    }

    pub(crate) fn predict(&self, pc: u64, fallthrough: u64, class: InstClass) -> Prediction {
        let dynamic = matches!(self.kind, BranchPredictor::OneBit | BranchPredictor::TwoBit);
        match class {
            InstClass::Branch | InstClass::Jump if self.kind == BranchPredictor::None => {
                Prediction::Wait
            }
            InstClass::Jump if dynamic => {
                Prediction::Next(self.btb_target(pc).unwrap_or(fallthrough))
            }
            InstClass::Branch if dynamic && self.predicts_taken(pc) => {
                Prediction::Next(self.btb_target(pc).unwrap_or(fallthrough))
            }
            _ => Prediction::Next(fallthrough),
        }
    }

    pub(crate) fn update(&mut self, pc: u64, class: InstClass, taken: bool, target: u64) {
        if !matches!(self.kind, BranchPredictor::OneBit | BranchPredictor::TwoBit) {
            return;
        }
        if class == InstClass::Branch {
            let state = &mut self.bht[index(pc)];
            *state = match (self.kind, taken) {
                (BranchPredictor::OneBit, t) => u8::from(t),
                (_, true) => (*state + 1).min(3),
                (_, false) => state.saturating_sub(1),
            };
        }
        if taken {
            self.btb[index(pc)] = Some((pc, target));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_bit_needs_two_misses_to_flip() {
        let mut p = Predictor::new(BranchPredictor::TwoBit);
        let (pc, ft, tgt) = (0x10, 0x14, 0x4);
        assert_eq!(p.predict(pc, ft, InstClass::Branch), Prediction::Next(ft));
        p.update(pc, InstClass::Branch, true, tgt);
        assert_eq!(p.predict(pc, ft, InstClass::Branch), Prediction::Next(tgt));
        p.update(pc, InstClass::Branch, true, tgt);
        p.update(pc, InstClass::Branch, false, tgt);
        assert_eq!(p.predict(pc, ft, InstClass::Branch), Prediction::Next(tgt));
        p.update(pc, InstClass::Branch, false, tgt);
        assert_eq!(p.predict(pc, ft, InstClass::Branch), Prediction::Next(ft));
    }

    #[test]
    fn one_bit_follows_last_outcome() {
        let mut p = Predictor::new(BranchPredictor::OneBit);
        p.update(0x10, InstClass::Branch, true, 0x4);
        assert_eq!(
            p.predict(0x10, 0x14, InstClass::Branch),
            Prediction::Next(0x4)
        );
        p.update(0x10, InstClass::Branch, false, 0x4);
        assert_eq!(
            p.predict(0x10, 0x14, InstClass::Branch),
            Prediction::Next(0x14)
        );
    }

    #[test]
    fn none_waits_and_static_falls_through() {
        let none = Predictor::new(BranchPredictor::None);
        assert_eq!(none.predict(0, 4, InstClass::Jump), Prediction::Wait);
        assert_eq!(none.predict(0, 4, InstClass::Alu), Prediction::Next(4));
        let stat = Predictor::new(BranchPredictor::StaticNotTaken);
        assert_eq!(stat.predict(0, 4, InstClass::Jump), Prediction::Next(4));
    }
}
