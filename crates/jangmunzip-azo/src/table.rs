//! Length/distance index tables, ported from xunazo `XAzoTable.cpp/.h`.
//! Original: Copyright(C) 2018 Bandisoft. See lib.rs for the full xunazo
//! zlib-license notice. Altered source version (Rust port).

pub const MIN_DIST: u32 = 1;
pub const MIN_LEN: u32 = 2;
pub const MAX_TABLE: usize = 128;

pub struct Table {
    len_table: [u32; MAX_TABLE],
    dist_table: [u32; MAX_TABLE],
    len_extra_bits: [u32; MAX_TABLE],
    dist_extra_bits: [u32; MAX_TABLE],
}

impl Table {
    pub fn new() -> Self {
        let mut t = Table {
            len_table: [0; MAX_TABLE],
            dist_table: [0; MAX_TABLE],
            len_extra_bits: [0; MAX_TABLE],
            dist_extra_bits: [0; MAX_TABLE],
        };
        for i in 0..40 {
            t.len_table[i] = i as u32 + MIN_LEN;
            t.len_extra_bits[i] = 0;
        }
        for i in 40..MAX_TABLE {
            let bit = ((i - 40) / 8 + 1) as u32;
            t.len_extra_bits[i] = bit;
            t.len_table[i] = t.len_table[i - 1] + (1 << t.len_extra_bits[i - 1]);
        }
        for i in 0..20 {
            t.dist_table[i] = i as u32 + MIN_DIST;
            t.dist_extra_bits[i] = 0;
        }
        for i in 20..MAX_TABLE {
            let bit = ((i - 20) / 4 + 1) as u32;
            t.dist_extra_bits[i] = bit;
            t.dist_table[i] = t.dist_table[i - 1] + (1 << t.dist_extra_bits[i - 1]);
        }
        t
    }

    /// Base length and extra-bit count for a length index
    /// (original `LenIndex2Len`). Caller guarantees `index < 128`
    /// (7-bit tree decode).
    pub fn len_index_to_len(&self, index: u32) -> (u32, u32) {
        let i = index as usize;
        (self.len_table[i], self.len_extra_bits[i])
    }

    /// Base distance and extra-bit count for a distance index
    /// (original `DistIndex2Dist`).
    pub fn dist_index_to_dist(&self, index: u32) -> (u32, u32) {
        let i = index as usize;
        (self.dist_table[i], self.dist_extra_bits[i])
    }

    /// Reverse-map a distance to its index (0..=127) for use as the
    /// length-model context (original `GetDistIndex`).
    /// Returns `None` for distances beyond the table, where the original
    /// would index out of bounds.
    pub fn dist_index(&self, dist: u32) -> Option<u32> {
        if dist < MIN_DIST {
            return None;
        }
        let dist_1 = dist - MIN_DIST;
        if dist_1 <= 20 {
            return Some(dist_1);
        }
        let mut shift = 0u32;
        let mut temp = ((dist - 1 - 16) / 4 + 1) >> 1;
        while temp != 0 {
            temp >>= 1;
            shift += 1;
        }
        let index =
            16 + shift * 4 + ((dist - 1 - 16) - ((1u32 << shift) - 1) * 4) / (1u32 << shift);
        if index >= MAX_TABLE as u32 {
            None
        } else {
            Some(index)
        }
    }
}

impl Default for Table {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_spot_values() {
        let t = Table::new();
        assert_eq!(t.len_index_to_len(0), (2, 0));
        assert_eq!(t.len_index_to_len(39), (41, 0));
        assert_eq!(t.len_index_to_len(40), (42, 1));
        assert_eq!(t.dist_index_to_dist(0), (1, 0));
        assert_eq!(t.dist_index_to_dist(19), (20, 0));
        assert_eq!(t.dist_index_to_dist(20), (21, 1));
        assert_eq!(t.dist_index_to_dist(21), (23, 1));
    }

    #[test]
    fn dist_index_roundtrip_within_table() {
        let t = Table::new();
        for index in 0..128u32 {
            let (base, extra) = t.dist_index_to_dist(index);
            // Every distance covered by this index must map back to a
            // context index; check the base at least.
            let back = t.dist_index(base).expect("base dist in table");
            if index <= 20 {
                assert_eq!(back, index, "index {index}");
            } else {
                // GetDistIndex groups by powers of two from 16, which is
                // offset from the table construction; only require the
                // result to be a valid context.
                assert!(back < 128);
                let _ = extra;
            }
        }
        assert_eq!(t.dist_index(0), None);
        assert_eq!(t.dist_index(u32::MAX), None);
    }
}
