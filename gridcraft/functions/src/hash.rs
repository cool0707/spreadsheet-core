//! xljs: a fast hash for the maps the functions look up on every call: the registry of functions
//! by name, and the indexes of a kept block (`block.rs`). This file is xljs's.
//!
//! The standard hash (SipHash) resists keys chosen to collide, which these maps don't need: their
//! keys are the names of the functions and the values of cells. This one takes 8 bytes at a time
//! with the multiply-rotate step of FxHash, and mixes the high bits into the low ones at the end
//! (the last step of MurmurHash3): the bits of a number such as `1001.0` end in zeros, which the
//! multiplication keeps, and the table picks a bucket by the low bits.

use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default, Clone, Copy)]
pub(crate) struct FastHasher(u64);

const K: u64 = 0x51_7c_c1_b7_27_22_0a_95;

impl Hasher for FastHasher {
    fn finish(&self) -> u64 {
        // The last step of MurmurHash3's 64-bit mix: every bit reaches the low ones.
        let h = (self.0 ^ (self.0 >> 33)).wrapping_mul(0xff_51_af_d7_ed_55_8c_cd);
        h ^ (h >> 33)
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for c in &mut chunks {
            let mut w = [0u8; 8];
            w.copy_from_slice(c);
            self.write_u64(u64::from_le_bytes(w));
        }
        let rest = chunks.remainder();
        if !rest.is_empty() {
            let mut w = [0u8; 8];
            if let Some(head) = w.get_mut(..rest.len()) {
                head.copy_from_slice(rest);
            }
            // The last byte, which the 1 to 7 left over never fill, tells how many there were.
            w[7] = rest.len() as u8;
            self.write_u64(u64::from_le_bytes(w));
        }
    }

    fn write_u8(&mut self, i: u8) {
        self.write_u64(u64::from(i));
    }

    fn write_u32(&mut self, i: u32) {
        self.write_u64(u64::from(i));
    }

    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(K);
    }

    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64);
    }
}

pub(crate) type HashMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<FastHasher>>;

#[cfg(test)]
mod tests {
    use std::hash::BuildHasher;

    use super::*;

    #[test]
    fn numbers_that_end_in_zeros_spread_over_the_low_bits() {
        let b = BuildHasherDefault::<FastHasher>::default();
        let low: std::collections::HashSet<u64> = (1001..2001).map(|n| b.hash_one(f64::from(n).to_bits()) & 0xfff).collect();
        assert!(low.len() > 500, "{} buckets of 4096", low.len());
    }

    #[test]
    fn text_of_any_length_hashes_by_every_byte() {
        let b = BuildHasherDefault::<FastHasher>::default();
        assert_ne!(b.hash_one("VLOOKUP"), b.hash_one("VLOOKUQ"));
        assert_ne!(b.hash_one("ABCDEFGH1"), b.hash_one("ABCDEFGH2"));
        assert_ne!(b.hash_one("A"), b.hash_one("A\0"));
    }
}
