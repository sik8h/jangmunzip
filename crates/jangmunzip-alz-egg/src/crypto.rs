//! EGG entry decryption: ZipCrypto, WinZip-style AES-128/256, LEA-128/256.
//!
//! Parameter layout (salt/password-verify/auth-code sizes in the encrypt
//! header) follows the EggDotNet reference implementation:
//!   https://github.com/akolman/EggDotNet
//!   (commit 78b64f54026a8687dac1cdd4c86eb5fe5abf04ae)
//!   MIT License, Copyright (c) 2026 Andrew Kolman (akolman)
//! ZipCrypto and WinZip AES are public, widely documented schemes; this is
//! an original Rust implementation verified against the EggDotNet test
//! fixtures (MIT). Extraction only: nothing here encrypts archives.
//!
//! Passwords are taken as UTF-8 bytes (matching the verified prototype).
//! Whether archives created with non-ASCII passwords by Korean tools use
//! CP949 bytes instead is unverified.

use crate::{Error, Result};
use aes::cipher::{BlockEncrypt, KeyInit};
use hmac::{Hmac, Mac};
use sha1::Sha1;

/// Constant-time equality for password-verify values and auth codes,
/// so a local timing side channel cannot byte-by-byte the check.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Overwrite derived-key material before it goes out of scope.
fn wipe(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        *b = 0;
    }
    std::hint::black_box(buf);
}

// ---------- ZipCrypto (traditional PKWARE stream cipher) ----------

/// Raw CRC32 update used by the ZipCrypto key schedule (no final xor).
fn crc32_update(mut crc: u32, byte: u8) -> u32 {
    crc ^= byte as u32;
    for _ in 0..8 {
        crc = if crc & 1 != 0 {
            0xEDB8_8320 ^ (crc >> 1)
        } else {
            crc >> 1
        };
    }
    crc
}

struct ZipCryptoKeys {
    k0: u32,
    k1: u32,
    k2: u32,
}
impl ZipCryptoKeys {
    fn new(password: &[u8]) -> Self {
        let mut keys = ZipCryptoKeys {
            k0: 305_419_896,
            k1: 591_751_049,
            k2: 878_082_192,
        };
        for &b in password {
            keys.update(b);
        }
        keys
    }
    fn update(&mut self, b: u8) {
        self.k0 = crc32_update(self.k0, b);
        self.k1 = self
            .k1
            .wrapping_add(self.k0 & 0xFF)
            .wrapping_mul(134_775_813)
            .wrapping_add(1);
        self.k2 = crc32_update(self.k2, (self.k1 >> 24) as u8);
    }
    fn decrypt_byte(&self) -> u8 {
        let t = (self.k2 | 2) as u16;
        (((t as u32 * (t as u32 ^ 1)) >> 8) & 0xFF) as u8
    }
}

/// `header` is the 12-byte encryption header, `footer` the 4-byte trailer
/// whose last byte must match the decrypted header's last byte.
pub fn zipcrypto_decrypt(
    password: &[u8],
    header: &[u8],
    footer: &[u8],
    data: &[u8],
) -> Result<Vec<u8>> {
    if header.len() != 12 || footer.len() != 4 {
        return Err(Error::Invalid("zipcrypto parameter size"));
    }
    let mut keys = ZipCryptoKeys::new(password);
    let mut verify = 0u8;
    for &b in header {
        verify = b ^ keys.decrypt_byte();
        keys.update(verify);
    }
    if verify != footer[3] {
        return Err(Error::WrongPassword);
    }
    let mut out = Vec::with_capacity(data.len());
    for &b in data {
        let p = b ^ keys.decrypt_byte();
        keys.update(p);
        out.push(p);
    }
    Ok(out)
}

// ---------- WinZip AES (PBKDF2-HMAC-SHA1 + AES-CTR + HMAC-SHA1) ----------

/// `header` is salt + 2-byte password verification value
/// (10 bytes for AES-128, 18 for AES-256); `footer` is the 10-byte
/// truncated HMAC-SHA1 authentication code over the ciphertext.
pub fn aes_decrypt(
    bits: u32,
    password: &[u8],
    header: &[u8],
    footer: &[u8],
    data: &[u8],
) -> Result<Vec<u8>> {
    let key_len = (bits / 8) as usize;
    let salt_len = (bits / 16) as usize;
    if header.len() != salt_len + 2 || footer.len() != 10 {
        return Err(Error::Invalid("aes parameter size"));
    }
    let (salt, pv) = header.split_at(salt_len);
    let mut dk = vec![0u8; key_len * 2 + 2];
    pbkdf2::pbkdf2_hmac::<Sha1>(password, salt, 1000, &mut dk);
    let (key, rest) = dk.split_at(key_len);
    let (mac_key, gen_pv) = rest.split_at(key_len);
    if !ct_eq(gen_pv, pv) {
        wipe(&mut dk);
        return Err(Error::WrongPassword);
    }
    // Authenticate before decrypting so tampered data is rejected early.
    let mut mac = <Hmac<Sha1> as Mac>::new_from_slice(mac_key)
        .map_err(|_| Error::Invalid("hmac key size"))?;
    mac.update(data);
    if !ct_eq(&mac.finalize().into_bytes()[..10], footer) {
        wipe(&mut dk);
        return Err(Error::WrongPassword);
    }
    // WinZip AES CTR: little-endian counter starting at 1, ECB keystream.
    let mut out = Vec::with_capacity(data.len());
    for (i, chunk) in data.chunks(16).enumerate() {
        let mut counter = [0u8; 16];
        counter[..4].copy_from_slice(&((i as u32) + 1).to_le_bytes());
        let keystream = match bits {
            128 => {
                let mut block = counter.into();
                aes::Aes128::new(key.into()).encrypt_block(&mut block);
                block
            }
            256 => {
                let mut block = counter.into();
                aes::Aes256::new(key.into()).encrypt_block(&mut block);
                block
            }
            _ => return Err(Error::Unsupported(format!("aes-{bits}"))),
        };
        out.extend(chunk.iter().zip(keystream.iter()).map(|(a, b)| a ^ b));
    }
    wipe(&mut dk);
    Ok(out)
}

// ---------- LEA-128/256 (PBKDF2-HMAC-SHA1 + LEA-CTR + HMAC-SHA1) ----------
//
// Parameter layout confirmed from the EggDotNet provider structure and
// verified against its LEA fixtures. EggDotNet's own LEA code carries no
// third-party attribution, so none of it is copied: the block cipher is
// our clean-room `jangmunzip-lea` crate (KS X 3246) and the mode wiring
// below is an original implementation of the observed parameters:
//   header  = salt (8 bytes LEA-128 / 16 bytes LEA-256) + 2-byte PV
//   footer  = 10-byte truncated HMAC-SHA1 over the ciphertext
//   derive  = PBKDF2-HMAC-SHA1(password UTF-8, salt, 1000), output split
//             as encryption key || MAC key || PV (each key = bits/8)
//   CTR     = 128-bit big-endian counter starting at 0, incremented
//             after each block; keystream = LEA-encrypt(counter)
// (Note the counter differs from WinZip AES above: big-endian from 0,
// not little-endian from 1.)

/// `header` is salt + 2-byte password verification value
/// (10 bytes for LEA-128, 18 for LEA-256); `footer` is the 10-byte
/// truncated HMAC-SHA1 authentication code over the ciphertext.
pub fn lea_decrypt(
    bits: u32,
    password: &[u8],
    header: &[u8],
    footer: &[u8],
    data: &[u8],
) -> Result<Vec<u8>> {
    let key_len = (bits / 8) as usize;
    let salt_len = (bits / 16) as usize;
    if header.len() != salt_len + 2 || footer.len() != 10 {
        return Err(Error::Invalid("lea parameter size"));
    }
    let (salt, pv) = header.split_at(salt_len);
    let mut dk = vec![0u8; key_len * 2 + 2];
    pbkdf2::pbkdf2_hmac::<Sha1>(password, salt, 1000, &mut dk);
    let (key, rest) = dk.split_at(key_len);
    let (mac_key, gen_pv) = rest.split_at(key_len);
    if !ct_eq(gen_pv, pv) {
        wipe(&mut dk);
        return Err(Error::WrongPassword);
    }
    // Authenticate before decrypting so tampered data is rejected early.
    let mut mac = <Hmac<Sha1> as Mac>::new_from_slice(mac_key)
        .map_err(|_| Error::Invalid("hmac key size"))?;
    mac.update(data);
    if !ct_eq(&mac.finalize().into_bytes()[..10], footer) {
        wipe(&mut dk);
        return Err(Error::WrongPassword);
    }
    let cipher = match bits {
        128 => jangmunzip_lea::Lea::new_128(key.try_into().unwrap()),
        256 => jangmunzip_lea::Lea::new_256(key.try_into().unwrap()),
        _ => return Err(Error::Unsupported(format!("lea-{bits}"))),
    };
    let mut out = Vec::with_capacity(data.len());
    for (i, chunk) in data.chunks(16).enumerate() {
        let counter = (i as u128).to_be_bytes();
        let keystream = cipher.encrypt_block(&counter);
        out.extend(chunk.iter().zip(keystream.iter()).map(|(a, b)| a ^ b));
    }
    wipe(&mut dk);
    Ok(out)
}
