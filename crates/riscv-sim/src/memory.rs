use std::collections::HashMap;

const PAGE_BITS: u32 = 12;
const PAGE_SIZE: usize = 1 << PAGE_BITS;

/// Sparse, zero-filled, little-endian byte memory with an LR/SC reservation.
#[derive(Debug, Clone, Default)]
pub(crate) struct Memory {
    pages: HashMap<u64, Box<[u8; PAGE_SIZE]>>,
    reservation: Option<u64>,
}

impl Memory {
    pub(crate) fn new() -> Memory {
        Memory::default()
    }

    pub(crate) fn read_u8(&self, addr: u64) -> u8 {
        self.pages
            .get(&(addr >> PAGE_BITS))
            .map_or(0, |page| page[(addr as usize) & (PAGE_SIZE - 1)])
    }

    pub(crate) fn write_u8(&mut self, addr: u64, value: u8) {
        let page = self
            .pages
            .entry(addr >> PAGE_BITS)
            .or_insert_with(|| Box::new([0; PAGE_SIZE]));
        page[(addr as usize) & (PAGE_SIZE - 1)] = value;
    }

    /// Reads `size` bytes (1, 2, 4 or 8) little-endian, zero-extended.
    pub(crate) fn load(&self, addr: u64, size: u32) -> u64 {
        (0..u64::from(size)).fold(0, |acc, i| {
            acc | u64::from(self.read_u8(addr.wrapping_add(i))) << (8 * i)
        })
    }

    /// Writes the low `size` bytes (1, 2, 4 or 8) of `value` little-endian.
    pub(crate) fn store(&mut self, addr: u64, size: u32, value: u64) {
        for i in 0..u64::from(size) {
            self.write_u8(addr.wrapping_add(i), (value >> (8 * i)) as u8);
        }
    }

    pub(crate) fn read_bytes(&self, addr: u64, len: usize) -> Vec<u8> {
        (0..len as u64)
            .map(|i| self.read_u8(addr.wrapping_add(i)))
            .collect()
    }

    pub(crate) fn write_bytes(&mut self, addr: u64, bytes: &[u8]) {
        for (i, &b) in bytes.iter().enumerate() {
            self.write_u8(addr.wrapping_add(i as u64), b);
        }
    }

    pub(crate) fn reserve(&mut self, addr: u64) {
        self.reservation = Some(addr);
    }

    /// Consumes the reservation, returning whether it covered `addr`.
    pub(crate) fn take_reservation(&mut self, addr: u64) -> bool {
        self.reservation.take() == Some(addr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn little_endian_across_pages() {
        let mut m = Memory::new();
        m.store(0xffe, 4, 0x1122_3344);
        assert_eq!(m.load(0xffe, 4), 0x1122_3344);
        assert_eq!(m.read_bytes(0xffe, 4), [0x44, 0x33, 0x22, 0x11]);
        assert_eq!(m.load(0x5000, 8), 0);
        m.store(0x10, 8, u64::MAX);
        assert_eq!(m.load(0x11, 2), 0xffff);
    }

    #[test]
    fn reservation_is_single_use() {
        let mut m = Memory::new();
        m.reserve(0x40);
        assert!(!m.take_reservation(0x44));
        m.reserve(0x40);
        assert!(m.take_reservation(0x40));
        assert!(!m.take_reservation(0x40));
    }
}
