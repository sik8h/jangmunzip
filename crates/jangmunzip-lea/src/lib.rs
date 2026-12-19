//! LEA block cipher, clean-room implementation from the public standard
//! specification (KS X 3246 / ISO/IEC 29192-2).
//!
//! LEA is a 128-bit block cipher with 128/192/256-bit keys and 24/28/32
//! rounds. It consists only of ARX operations (modular addition, bitwise
//! rotation, XOR) on 32-bit words. Words are loaded/stored little-endian,
//! matching the standard test vectors.
//!
//! This code was written from the standard's formulas only. It does not
//! reference any existing LEA implementation.

#![forbid(unsafe_code)]

/// Key-schedule constants delta[0..8] from the standard.
const DELTA: [u32; 8] = [
    0xc3ef_e9db,
    0x4462_6b02,
    0x79e2_7c8a,
    0x78df_30ec,
    0x715e_a49e,
    0xc785_da0a,
    0xe04e_f22a,
    0xe5c4_0957,
];

/// Rotation amounts applied to T[j] in the key schedule, j = 0..6.
const SCHEDULE_ROT: [u32; 6] = [1, 3, 6, 11, 13, 17];

const MAX_ROUNDS: usize = 32;

fn load_words<const N: usize>(bytes: &[u8]) -> [u32; N] {
    let mut words = [0u32; N];
    for (i, w) in words.iter_mut().enumerate() {
        *w = u32::from_le_bytes([
            bytes[4 * i],
            bytes[4 * i + 1],
            bytes[4 * i + 2],
            bytes[4 * i + 3],
        ]);
    }
    words
}

fn store_words(words: &[u32; 4]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for (i, w) in words.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    out
}

/// A LEA cipher instance with expanded round keys.
#[derive(Clone)]
pub struct Lea {
    round_keys: [[u32; 6]; MAX_ROUNDS],
    rounds: usize,
}

impl Lea {
    /// LEA-128: 16-byte key, 24 rounds.
    pub fn new_128(key: &[u8; 16]) -> Self {
        let mut t = load_words::<4>(key);
        let mut round_keys = [[0u32; 6]; MAX_ROUNDS];
        for (i, rk) in round_keys.iter_mut().take(24).enumerate() {
            let d = DELTA[i % 4];
            for j in 0..4 {
                t[j] = t[j]
                    .wrapping_add(d.rotate_left((i + j) as u32))
                    .rotate_left(SCHEDULE_ROT[j]);
            }
            *rk = [t[0], t[1], t[2], t[1], t[3], t[1]];
        }
        Self {
            round_keys,
            rounds: 24,
        }
    }

    /// LEA-192: 24-byte key, 28 rounds. (Not needed for EGG, included
    /// because the standard defines it and it shares the same code path.)
    pub fn new_192(key: &[u8; 24]) -> Self {
        let mut t = load_words::<6>(key);
        let mut round_keys = [[0u32; 6]; MAX_ROUNDS];
        for (i, rk) in round_keys.iter_mut().take(28).enumerate() {
            let d = DELTA[i % 6];
            for j in 0..6 {
                t[j] = t[j]
                    .wrapping_add(d.rotate_left((i + j) as u32))
                    .rotate_left(SCHEDULE_ROT[j]);
            }
            *rk = t;
        }
        Self {
            round_keys,
            rounds: 28,
        }
    }

    /// LEA-256: 32-byte key, 32 rounds.
    pub fn new_256(key: &[u8; 32]) -> Self {
        let mut t = load_words::<8>(key);
        let mut round_keys = [[0u32; 6]; MAX_ROUNDS];
        for (i, rk) in round_keys.iter_mut().take(32).enumerate() {
            let d = DELTA[i % 8];
            let mut rk_words = [0u32; 6];
            for j in 0..6 {
                let idx = (6 * i + j) % 8;
                t[idx] = t[idx]
                    .wrapping_add(d.rotate_left((i + j) as u32))
                    .rotate_left(SCHEDULE_ROT[j]);
                rk_words[j] = t[idx];
            }
            *rk = rk_words;
        }
        Self {
            round_keys,
            rounds: 32,
        }
    }

    /// Number of rounds for this instance (24, 28, or 32).
    pub fn rounds(&self) -> usize {
        self.rounds
    }

    /// Encrypt one 16-byte block.
    pub fn encrypt_block(&self, block: &[u8; 16]) -> [u8; 16] {
        let mut x = load_words::<4>(block);
        for rk in self.round_keys.iter().take(self.rounds) {
            x = [
                ((x[0] ^ rk[0]).wrapping_add(x[1] ^ rk[1])).rotate_left(9),
                ((x[1] ^ rk[2]).wrapping_add(x[2] ^ rk[3])).rotate_right(5),
                ((x[2] ^ rk[4]).wrapping_add(x[3] ^ rk[5])).rotate_right(3),
                x[0],
            ];
        }
        store_words(&x)
    }

    /// Decrypt one 16-byte block.
    pub fn decrypt_block(&self, block: &[u8; 16]) -> [u8; 16] {
        let mut x = load_words::<4>(block);
        for rk in self.round_keys.iter().take(self.rounds).rev() {
            let x0 = x[3];
            let x1 = (x[0].rotate_right(9).wrapping_sub(x0 ^ rk[0])) ^ rk[1];
            let x2 = (x[1].rotate_left(5).wrapping_sub(x1 ^ rk[2])) ^ rk[3];
            let x3 = (x[2].rotate_left(3).wrapping_sub(x2 ^ rk[4])) ^ rk[5];
            x = [x0, x1, x2, x3];
        }
        store_words(&x)
    }

    /// Apply CTR-mode keystream in place. The counter is a 128-bit
    /// little-endian integer starting at `initial_counter`, incremented
    /// per block. Encryption and decryption are the same operation.
    ///
    /// NOTE: the exact counter construction used by EGG's LEA mode is not
    /// yet confirmed (see EGG_LEA_NOTES.md); this helper exists so the
    /// integration step can plug in the confirmed parameters.
    pub fn apply_ctr_le(&self, initial_counter: &[u8; 16], data: &mut [u8]) {
        let mut counter = u128::from_le_bytes(*initial_counter);
        for chunk in data.chunks_mut(16) {
            let keystream = self.encrypt_block(&counter.to_le_bytes());
            for (b, k) in chunk.iter_mut().zip(keystream.iter()) {
                *b ^= k;
            }
            counter = counter.wrapping_add(1);
        }
    }
}
