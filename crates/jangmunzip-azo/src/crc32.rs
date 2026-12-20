//! CRC-32 (IEEE, pre/post-conditioned), ported from xunazo `_private.cpp`
//! (Karl Malbrain's compact table). See lib.rs for the full xunazo
//! zlib-license notice. Altered source version (Rust port).

const TABLE: [u32; 16] = [
    0x0000_0000,
    0x1db7_1064,
    0x3b6e_20c8,
    0x26d9_30ac,
    0x76dc_4190,
    0x6b6b_51f4,
    0x4db2_6158,
    0x5005_713c,
    0xedb8_8320,
    0xf00f_9344,
    0xd6d6_a3e8,
    0xcb61_b38c,
    0x9b64_c2b0,
    0x86d3_d2d4,
    0xa00a_e278,
    0xbdbd_f21c,
];

pub fn crc32(crc: u32, buf: &[u8]) -> u32 {
    let mut crc = !crc;
    for &b in buf {
        crc = (crc >> 4) ^ TABLE[((crc & 0xf) ^ (b as u32 & 0xf)) as usize];
        crc = (crc >> 4) ^ TABLE[((crc & 0xf) ^ (b as u32 >> 4)) as usize];
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_vectors() {
        assert_eq!(crc32(0, b""), 0);
        assert_eq!(crc32(0, b"123456789"), 0xcbf4_3926);
        // Incremental use matches one-shot, as the original accumulates.
        let c = crc32(crc32(0, b"1234"), b"56789");
        assert_eq!(c, 0xcbf4_3926);
    }
}
