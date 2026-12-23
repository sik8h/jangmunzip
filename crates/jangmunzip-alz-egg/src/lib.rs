//! ALZ/EGG extraction-only parser for JangmunZip, stage 1.
//!
//! Format layout (magic values, header field order/sizes) follows the
//! EggDotNet reference implementation:
//!   https://github.com/akolman/EggDotNet
//!   (commit 78b64f54026a8687dac1cdd4c86eb5fe5abf04ae)
//!   MIT License, Copyright (c) 2026 Andrew Kolman (akolman)
//! This crate is an original Rust re-implementation; no EggDotNet source
//! code is copied verbatim. No ESTsoft module/specification file is used.
//! Extraction only: this crate cannot create ALZ/EGG archives.
//!
//! Supported: ALZ store/deflate; EGG store/deflate/bzip2/LZMA/AZO, split
//! volumes, solid blocks, locale codepage filenames (CP949/Shift-JIS/...),
//! ZipCrypto, AES-128/256 and LEA-128/256 entry decryption
//! (password required). AZO decoding is delegated to the
//! `jangmunzip-azo` crate (ported from xunazo, zlib license), capped at
//! the entry's declared uncompressed size.
//! Parsed but not extracted yet (returns `Error::Unsupported`):
//! solid + encryption.

pub mod cp949;
mod crypto;
pub use cp949::{decode_cp949, decode_shift_jis, decode_single_byte};

use std::fmt;
use std::io::Read;

#[derive(Debug)]
pub enum Error {
    NotArchive(&'static str),
    UnsupportedVersion {
        kind: &'static str,
        version: i64,
    },
    Truncated {
        at: usize,
        want: usize,
    },
    Invalid(&'static str),
    Unsupported(String),
    SizeMismatch {
        name: String,
        expected: u64,
        actual: u64,
    },
    CrcMismatch {
        name: String,
        expected: u32,
        actual: u32,
    },
    Codec(String),
    /// Entry is encrypted but no password was supplied.
    PasswordRequired,
    /// Password verification (or AES authentication) failed.
    WrongPassword,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotArchive(k) => write!(f, "not a {k} archive"),
            Error::UnsupportedVersion { kind, version } => {
                write!(f, "unsupported {kind} version {version}")
            }
            Error::Truncated { at, want } => {
                write!(f, "truncated archive at {at}, wanted {want} bytes")
            }
            Error::Invalid(m) => write!(f, "invalid archive: {m}"),
            Error::Unsupported(m) => write!(f, "unsupported: {m}"),
            Error::SizeMismatch {
                name,
                expected,
                actual,
            } => {
                write!(f, "{name}: size {actual} != expected {expected}")
            }
            Error::CrcMismatch {
                name,
                expected,
                actual,
            } => {
                write!(f, "{name}: crc32 {actual:08X} != expected {expected:08X}")
            }
            Error::Codec(m) => write!(f, "codec error: {m}"),
            Error::PasswordRequired => write!(f, "password required"),
            Error::WrongPassword => write!(f, "wrong password"),
        }
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Store,
    Deflate,
    Bzip2,
    Azo,
    Lzma,
    Unknown(u8),
}
impl Method {
    fn from_egg(v: u8) -> Self {
        match v {
            0 => Method::Store,
            1 => Method::Deflate,
            2 => Method::Bzip2,
            3 => Method::Azo,
            4 => Method::Lzma,
            other => Method::Unknown(other),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub method: Method,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    /// 0 when the archive does not carry a per-entry CRC (e.g. solid).
    pub crc32: u32,
    /// Filename codepage (65001 = UTF-8).
    pub codepage: u16,
    /// Encryption method byte if present (0 ZipCrypto, 1 AES-128,
    /// 2 AES-256, 5 LEA-128, 6 LEA-256).
    pub encryption: Option<u8>,
    /// Encryption header bytes (ZipCrypto: 12; AES/LEA-128:
    /// salt+verify=10; AES/LEA-256: 18). Empty when unencrypted.
    pub enc_header: Vec<u8>,
    /// Encryption trailer bytes (ZipCrypto: 4; AES/LEA: 10-byte auth code).
    pub enc_footer: Vec<u8>,
    pub comment: String,
    data_pos: usize,
}

#[derive(Debug, Clone, Copy)]
struct Block {
    method: Method,
    compressed_size: u64,
    crc32: u32,
    data_pos: usize,
}

#[derive(Debug)]
pub struct Archive {
    pub kind: &'static str, // "egg" | "alz"
    pub entries: Vec<Entry>,
    pub comment: String,
    pub is_split: bool,
    pub is_solid: bool,
    data: Vec<u8>,
    solid_block: Option<Block>,
}

// ---------- byte reader ----------
struct R<'a> {
    d: &'a [u8],
    p: usize,
}
impl<'a> R<'a> {
    fn new(d: &'a [u8]) -> Self {
        R { d, p: 0 }
    }
    fn read(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .p
            .checked_add(n)
            .ok_or(Error::Invalid("offset overflow"))?;
        let b = self.d.get(self.p..end).ok_or(Error::Truncated {
            at: self.p,
            want: n,
        })?;
        self.p = end;
        Ok(b)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.read(1)?[0])
    }
    fn i16(&mut self) -> Result<i16> {
        Ok(i16::from_le_bytes(self.read(2)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.read(4)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.read(4)?.try_into().unwrap()))
    }
    fn i64(&mut self) -> Result<i64> {
        Ok(i64::from_le_bytes(self.read(8)?.try_into().unwrap()))
    }
    fn eof(&self) -> bool {
        self.p >= self.d.len()
    }
}

fn nonneg(v: i64, what: &'static str) -> Result<u64> {
    u64::try_from(v).map_err(|_| Error::Invalid(what))
}

// ---------- crc32 (IEEE, own implementation) ----------
pub fn crc32(data: &[u8]) -> u32 {
    static TABLE: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 {
                    0xEDB88320 ^ (c >> 1)
                } else {
                    c >> 1
                };
                k += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = TABLE[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

// ---------- filename decoding ----------
fn decode_name(bytes: &[u8], codepage: u16) -> Result<String> {
    if codepage == 65001 {
        return String::from_utf8(bytes.to_vec())
            .map_err(|_| Error::Invalid("filename is not valid UTF-8"));
    }
    // Own tables (cp949.rs) instead of encoding_rs for size.
    // GBK(936)/Big5(950) intentionally unsupported.
    let (s, had_errors) = match codepage {
        949 => decode_cp949(bytes),
        932 => decode_shift_jis(bytes),
        874 | 1250..=1258 => decode_single_byte(bytes, codepage)
            .ok_or_else(|| Error::Unsupported(format!("filename codepage {codepage}")))?,
        _ => return Err(Error::Unsupported(format!("filename codepage {codepage}"))),
    };
    if had_errors {
        return Err(Error::Invalid("filename decode error"));
    }
    Ok(s)
}

// ---------- decompression ----------
fn decompress(method: Method, raw: &[u8], uncompressed_size: u64) -> Result<Vec<u8>> {
    // Reject implausible expansion before any decoder allocates based on
    // the declared size (fuzz OOM 2026-12-21: a solid EGG entry declared
    // 275 GB against a few hundred compressed bytes, and the AZO decoder
    // pre-allocated the claimed block). Same policy as the app-level bomb
    // guard: 1000x ratio with a 1 MiB floor for small entries.
    if uncompressed_size > 1024 * 1024
        && uncompressed_size > (raw.len() as u64).saturating_mul(1000)
    {
        return Err(Error::Invalid(
            "declared size exceeds 1000x compressed size",
        ));
    }
    // Read at most uncompressed_size+1 so a lying header cannot force an
    // unbounded allocation; the caller checks the exact size afterwards.
    let limit = uncompressed_size.saturating_add(1);
    let mut out = Vec::new();
    match method {
        Method::Store => {
            // Cap like every other method: a lying header must not
            // copy gigabytes before the size check rejects it.
            let take = (limit as usize).min(raw.len());
            out.extend_from_slice(&raw[..take]);
        }
        Method::Deflate => {
            flate2::read::DeflateDecoder::new(raw)
                .take(limit)
                .read_to_end(&mut out)
                .map_err(|e| Error::Codec(format!("deflate: {e}")))?;
        }
        Method::Bzip2 => {
            bzip2::read::BzDecoder::new(raw)
                .take(limit)
                .read_to_end(&mut out)
                .map_err(|e| Error::Codec(format!("bzip2: {e}")))?;
        }
        Method::Lzma => {
            // EGG LZMA block: 4 unknown bytes + 5 props bytes
            // (1 props byte + 4 dict-size LE) + raw LZMA1 stream.
            if raw.len() < 9 {
                return Err(Error::Invalid("lzma block too short"));
            }
            let props = raw[4];
            let dict_size = u32::from_le_bytes(raw[5..9].try_into().unwrap());
            if dict_size > 512 * 1024 * 1024 {
                return Err(Error::Invalid("lzma dictionary too large"));
            }
            // The decoder allocates the dictionary up front, but matches can
            // only reach back over bytes already produced, so a dictionary
            // larger than the output is never needed.
            let dict_size =
                dict_size.min(uncompressed_size.clamp(4096, u64::from(u32::MAX)) as u32);
            let reader = lzma_rust2::LzmaReader::new_with_props(
                &raw[9..],
                uncompressed_size,
                props,
                dict_size,
                None,
            )
            .map_err(|e| Error::Codec(format!("lzma init: {e}")))?;
            reader
                .take(limit)
                .read_to_end(&mut out)
                .map_err(|e| Error::Codec(format!("lzma: {e}")))?;
        }
        Method::Azo => {
            // Cap output at the declared size so a lying header or a
            // decompression bomb cannot force unbounded allocation;
            // the caller verifies exact size and CRC32 afterwards.
            let max_output = usize::try_from(uncompressed_size)
                .map_err(|_| Error::Invalid("uncompressed size overflow"))?;
            let (data, decoder_crc) = jangmunzip_azo::decompress_limited(raw, max_output)
                .map_err(|e| Error::Codec(format!("azo: {e}")))?;
            if crc32(&data) != decoder_crc {
                return Err(Error::Codec("azo: decoder crc32 mismatch".into()));
            }
            out = data;
        }
        Method::Unknown(v) => return Err(Error::Unsupported(format!("compression method {v}"))),
    }
    Ok(out)
}

fn check_entry(entry: &Entry, data: &[u8]) -> Result<()> {
    if data.len() as u64 != entry.uncompressed_size {
        return Err(Error::SizeMismatch {
            name: entry.name.clone(),
            expected: entry.uncompressed_size,
            actual: data.len() as u64,
        });
    }
    if entry.crc32 != 0 && crc32(data) != entry.crc32 {
        return Err(Error::CrcMismatch {
            name: entry.name.clone(),
            expected: entry.crc32,
            actual: crc32(data),
        });
    }
    Ok(())
}

// ---------- EGG ----------
const EGG_MAGIC: u32 = 0x4147_4745;
const END_MAGIC: u32 = 0x08E2_8222;
const SPLIT_MAGIC: u32 = 0x24F5_A262;
const SOLID_MAGIC: u32 = 0x24E5_A060;
const FILE_MAGIC: u32 = 0x0A85_90E3;
const FILENAME_MAGIC: u32 = 0x0A85_91AC;
const BLOCK_MAGIC: u32 = 0x02B5_0C13;
const ENCRYPT_MAGIC: u32 = 0x08D1_470F;
const COMMENT_MAGIC: u32 = 0x04C6_3672;
const DUMMY_MAGIC: u32 = 0x0746_3307;
const WIN_MAGIC: u32 = 0x2C86_950B;
const POSIX_MAGIC: u32 = 0x1EE9_22E5;

struct EggVolume<'a> {
    header_id: i32,
    next_id: Option<i32>,
    solid: bool,
    body: &'a [u8],
}

fn parse_egg_volume(data: &[u8]) -> Result<EggVolume<'_>> {
    let mut r = R::new(data);
    if r.u32()? != EGG_MAGIC {
        return Err(Error::NotArchive("EGG"));
    }
    let version = r.i16()?;
    if version != 256 {
        return Err(Error::UnsupportedVersion {
            kind: "EGG",
            version: version as i64,
        });
    }
    let header_id = r.i32()?;
    r.i32()?; // reserved
    let mut next_id = None;
    let mut solid = false;
    while !r.eof() {
        match r.u32()? {
            SPLIT_MAGIC => {
                let buf = r.read(11)?;
                next_id = Some(i32::from_le_bytes(buf[7..11].try_into().unwrap()));
            }
            SOLID_MAGIC => {
                r.read(3)?;
                solid = true;
            }
            _ => break, // END_MAGIC or unknown: header chain ends here
        }
    }
    Ok(EggVolume {
        header_id,
        next_id,
        solid,
        body: &data[r.p..],
    })
}

fn parse_block(r: &mut R) -> Result<Block> {
    while !r.eof() {
        if r.u32()? == BLOCK_MAGIC {
            let method = Method::from_egg((r.i16()? & 0xFF) as u8);
            r.i32()?; // block uncompressed size (entry header is authoritative)
            let compressed_size = nonneg(r.i32()? as i64, "negative compressed size")?;
            let crc = r.u32()?;
            r.read(4)?; // unknown, consumed by EggDotNet BlockHeader
            return Ok(Block {
                method,
                compressed_size,
                crc32: crc,
                data_pos: r.p,
            });
        }
    }
    Err(Error::Invalid("block header not found"))
}

impl Archive {
    /// Parse an EGG archive from one or more volume byte slices.
    /// Split volumes may be given in any order; they are chained by
    /// header_id. The first slice must be the first volume when split
    /// (matching the prototype), unless it carries no split header.
    pub fn parse_egg(volumes: &[&[u8]]) -> Result<Archive> {
        if volumes.is_empty() {
            return Err(Error::Invalid("no volumes"));
        }
        let mut vols: Vec<EggVolume> = volumes
            .iter()
            .map(|v| parse_egg_volume(v))
            .collect::<Result<_>>()?;
        if vols[0].next_id.is_some() {
            let mut ordered = Vec::with_capacity(vols.len());
            let mut cur = 0usize;
            loop {
                if ordered.contains(&cur) {
                    return Err(Error::Invalid("split volume chain cycle"));
                }
                ordered.push(cur);
                match vols[cur].next_id {
                    Some(0) | None => break,
                    Some(next) => {
                        cur = vols
                            .iter()
                            .position(|v| v.header_id == next)
                            .ok_or(Error::Invalid("missing split volume"))?;
                    }
                }
            }
            if ordered.len() != vols.len() {
                return Err(Error::Invalid("extra volumes not in split chain"));
            }
            let mut taken: Vec<Option<EggVolume>> = vols.into_iter().map(Some).collect();
            vols = ordered
                .into_iter()
                .map(|i| taken[i].take().unwrap())
                .collect();
        } else if vols.len() > 1 {
            return Err(Error::Invalid("multiple volumes but no split header"));
        }
        let is_solid = vols.iter().any(|v| v.solid);
        let is_split = vols.len() > 1;
        let mut data = Vec::new();
        for v in &vols {
            data.extend_from_slice(v.body);
        }

        let mut arc = Archive {
            kind: "egg",
            entries: Vec::new(),
            comment: String::new(),
            is_split,
            is_solid,
            data,
            solid_block: None,
        };
        let mut r = R::new(&arc.data);
        while !r.eof() {
            let mut entry = Entry {
                name: String::new(),
                method: Method::Store,
                compressed_size: 0,
                uncompressed_size: 0,
                crc32: 0,
                codepage: 65001,
                encryption: None,
                enc_header: Vec::new(),
                enc_footer: Vec::new(),
                comment: String::new(),
                data_pos: 0,
            };
            let mut found_data = false;
            let mut inside = false;
            while !r.eof() {
                match r.u32()? {
                    FILE_MAGIC => {
                        r.i32()?;
                        entry.uncompressed_size = nonneg(r.i64()?, "negative uncompressed size")?;
                        inside = true;
                    }
                    FILENAME_MAGIC => {
                        let flag = r.u8()?;
                        let size = nonneg(r.i16()? as i64, "negative filename size")? as usize;
                        if flag & 4 != 0 {
                            return Err(Error::Unsupported("encrypted filename".into()));
                        }
                        if flag & 8 != 0 {
                            entry.codepage = r.i16()? as u16;
                        }
                        if flag & 16 != 0 {
                            r.read(4)?;
                        }
                        entry.name = decode_name(r.read(size)?, entry.codepage)?;
                    }
                    WIN_MAGIC => {
                        r.read(12)?;
                    }
                    POSIX_MAGIC => {
                        r.read(23)?;
                    }
                    ENCRYPT_MAGIC => {
                        r.u8()?;
                        let size = nonneg(r.i16()? as i64, "negative encrypt size")? as usize;
                        let buf = r.read(size)?;
                        let method = buf.first().copied();
                        entry.encryption = method;
                        // Parameter layout per EggDotNet: header + trailer.
                        let split = match method {
                            Some(0) => Some((12, 4)),            // ZipCrypto
                            Some(1) | Some(5) => Some((10, 10)), // AES/LEA-128
                            Some(2) | Some(6) => Some((18, 10)), // AES/LEA-256
                            _ => None,
                        };
                        if let Some((h, f)) = split {
                            if buf.len() != 1 + h + f {
                                return Err(Error::Invalid("encrypt parameter size"));
                            }
                            entry.enc_header = buf[1..1 + h].to_vec();
                            entry.enc_footer = buf[1 + h..1 + h + f].to_vec();
                        }
                    }
                    COMMENT_MAGIC => {
                        r.u8()?;
                        let size = nonneg(r.i16()? as i64, "negative comment size")? as usize;
                        let text = decode_name(r.read(size)?, 65001)?;
                        if inside {
                            entry.comment = text;
                        } else {
                            arc.comment = text;
                        }
                    }
                    DUMMY_MAGIC => {
                        r.u8()?;
                        let size = nonneg(r.i16()? as i64, "negative dummy size")? as usize;
                        r.read(size)?;
                    }
                    END_MAGIC => break,
                    BLOCK_MAGIC => {
                        r.p -= 4;
                        found_data = true;
                        break;
                    }
                    _ => break,
                }
            }
            if arc.is_solid {
                if found_data || r.eof() {
                    if !arc.entries.is_empty() {
                        // The shared solid block follows all entry headers.
                        arc.solid_block = Some(parse_block(&mut r)?);
                    }
                    break;
                }
                if !entry.name.is_empty() {
                    arc.entries.push(entry);
                }
            } else {
                if r.eof() && entry.name.is_empty() {
                    break;
                }
                if entry.uncompressed_size > 0 || found_data {
                    let blk = parse_block(&mut r)?;
                    entry.method = blk.method;
                    entry.compressed_size = blk.compressed_size;
                    entry.crc32 = blk.crc32;
                    entry.data_pos = blk.data_pos;
                    let end = blk
                        .data_pos
                        .checked_add(blk.compressed_size as usize)
                        .ok_or(Error::Invalid("offset overflow"))?;
                    if end > arc.data.len() {
                        return Err(Error::Truncated {
                            at: blk.data_pos,
                            want: blk.compressed_size as usize,
                        });
                    }
                    r.p = end;
                }
                if !entry.name.is_empty() {
                    arc.entries.push(entry);
                }
                if r.eof() {
                    break;
                }
            }
        }
        Ok(arc)
    }

    /// Parse an ALZ archive (store/deflate; EggDotNet mapping).
    pub fn parse_alz(data: &[u8]) -> Result<Archive> {
        let mut r = R::new(data);
        if r.u32()? != 0x015A_4C41 {
            return Err(Error::NotArchive("ALZ"));
        }
        let version = r.i16()?;
        if version != 10 {
            return Err(Error::UnsupportedVersion {
                kind: "ALZ",
                version: version as i64,
            });
        }
        r.i16()?; // header id
        let mut arc = Archive {
            kind: "alz",
            entries: Vec::new(),
            comment: String::new(),
            is_split: false,
            is_solid: false,
            data: data.to_vec(),
            solid_block: None,
        };
        while !r.eof() {
            match r.u32()? {
                0x025A_4C43 => break, // end
                0x015A_4C42 => {}     // file header
                _ => break,
            }
            let name_len = nonneg(r.i16()? as i64, "negative filename size")? as usize;
            r.u8()?;
            r.u32()?;
            let flags = r.i16()?;
            let mut entry = Entry {
                name: String::new(),
                method: Method::Store,
                compressed_size: 0,
                uncompressed_size: 0,
                crc32: 0,
                codepage: 65001,
                encryption: None,
                enc_header: Vec::new(),
                enc_footer: Vec::new(),
                comment: String::new(),
                data_pos: 0,
            };
            if flags != 0 {
                let rfs = ((flags & 0xF0) >> 4) as usize;
                if rfs > 8 {
                    return Err(Error::Invalid("alz size field too wide"));
                }
                let info = r.read(rfs * 2 + 6)?;
                let method_val = i16::from_le_bytes(info[0..2].try_into().unwrap());
                // EggDotNet mapping: 2 -> deflate, anything else -> store.
                entry.method = if method_val == 2 {
                    Method::Deflate
                } else {
                    Method::Store
                };
                entry.crc32 = u32::from_le_bytes(info[2..6].try_into().unwrap());
                let comp = i64::from_le_bytes({
                    let mut b = [0u8; 8];
                    b[..rfs].copy_from_slice(&info[6..6 + rfs]);
                    if rfs > 0 && info[6 + rfs - 1] & 0x80 != 0 {
                        b[rfs..].fill(0xFF);
                    }
                    b
                });
                let uncomp = i64::from_le_bytes({
                    let mut b = [0u8; 8];
                    b[..rfs].copy_from_slice(&info[6 + rfs..6 + 2 * rfs]);
                    if rfs > 0 && info[6 + 2 * rfs - 1] & 0x80 != 0 {
                        b[rfs..].fill(0xFF);
                    }
                    b
                });
                entry.compressed_size = nonneg(comp, "negative compressed size")?;
                entry.uncompressed_size = nonneg(uncomp, "negative uncompressed size")?;
            }
            let name_bytes = r.read(name_len)?;
            // EggDotNet decodes ALZ names as UTF-8; fall back to CP949 for
            // archives written by old Korean tools (known breakage risk).
            entry.name = match decode_name(name_bytes, 65001) {
                Ok(n) => n,
                Err(_) => {
                    entry.codepage = 949;
                    decode_name(name_bytes, 949)?
                }
            };
            entry.data_pos = r.p;
            let end =
                r.p.checked_add(entry.compressed_size as usize)
                    .ok_or(Error::Invalid("offset overflow"))?;
            if end > data.len() {
                return Err(Error::Truncated {
                    at: entry.data_pos,
                    want: entry.compressed_size as usize,
                });
            }
            r.p = end;
            arc.entries.push(entry);
        }
        Ok(arc)
    }

    fn raw(&self, pos: usize, size: u64) -> Result<&[u8]> {
        let end = pos
            .checked_add(size as usize)
            .ok_or(Error::Invalid("offset overflow"))?;
        self.data.get(pos..end).ok_or(Error::Truncated {
            at: pos,
            want: size as usize,
        })
    }

    /// Extract one entry, verifying size and CRC32 (when present).
    /// Encrypted entries return `Error::PasswordRequired`; use
    /// `extract_with_password` for those.
    pub fn extract(&self, entry: &Entry) -> Result<Vec<u8>> {
        self.extract_with_password(entry, None)
    }

    /// Extract one entry with an optional password (UTF-8 bytes).
    pub fn extract_with_password(&self, entry: &Entry, password: Option<&str>) -> Result<Vec<u8>> {
        if self.is_solid {
            let all = self.extract_solid()?;
            let idx = self
                .entries
                .iter()
                .position(|e| std::ptr::eq(e, entry))
                .ok_or(Error::Invalid("entry does not belong to this archive"))?;
            return Ok(all.into_iter().nth(idx).unwrap());
        }
        if entry.uncompressed_size == 0 && entry.encryption.is_none() {
            return Ok(Vec::new());
        }
        let raw = self.raw(entry.data_pos, entry.compressed_size)?;
        let plain;
        let raw = match entry.encryption {
            None => raw,
            Some(method) => {
                let password = password.ok_or(Error::PasswordRequired)?;
                plain = match method {
                    0 => crypto::zipcrypto_decrypt(
                        password.as_bytes(),
                        &entry.enc_header,
                        &entry.enc_footer,
                        raw,
                    )?,
                    1 => crypto::aes_decrypt(
                        128,
                        password.as_bytes(),
                        &entry.enc_header,
                        &entry.enc_footer,
                        raw,
                    )?,
                    2 => crypto::aes_decrypt(
                        256,
                        password.as_bytes(),
                        &entry.enc_header,
                        &entry.enc_footer,
                        raw,
                    )?,
                    5 => crypto::lea_decrypt(
                        128,
                        password.as_bytes(),
                        &entry.enc_header,
                        &entry.enc_footer,
                        raw,
                    )?,
                    6 => crypto::lea_decrypt(
                        256,
                        password.as_bytes(),
                        &entry.enc_header,
                        &entry.enc_footer,
                        raw,
                    )?,
                    other => return Err(Error::Unsupported(format!("encryption method {other}"))),
                };
                &plain
            }
        };
        let out = decompress(entry.method, raw, entry.uncompressed_size)?;
        check_entry(entry, &out)?;
        Ok(out)
    }

    fn extract_solid(&self) -> Result<Vec<Vec<u8>>> {
        let blk = self
            .solid_block
            .ok_or(Error::Invalid("solid archive without solid block"))?;
        if self.entries.iter().any(|e| e.encryption.is_some()) {
            return Err(Error::Unsupported(
                "solid + encryption (no EggDotNet code path)".into(),
            ));
        }
        let total: u64 = self
            .entries
            .iter()
            .map(|e| e.uncompressed_size)
            .fold(0u64, u64::saturating_add);
        let raw = self.raw(blk.data_pos, blk.compressed_size)?;
        let whole = decompress(blk.method, raw, total)?;
        if whole.len() as u64 != total {
            return Err(Error::SizeMismatch {
                name: "(solid block)".into(),
                expected: total,
                actual: whole.len() as u64,
            });
        }
        if blk.crc32 != 0 && crc32(&whole) != blk.crc32 {
            return Err(Error::CrcMismatch {
                name: "(solid block)".into(),
                expected: blk.crc32,
                actual: crc32(&whole),
            });
        }
        let mut out = Vec::with_capacity(self.entries.len());
        let mut pos = 0usize;
        for e in &self.entries {
            let n = e.uncompressed_size as usize;
            let slice = whole[pos..pos + n].to_vec();
            check_entry(e, &slice)?;
            out.push(slice);
            pos += n;
        }
        Ok(out)
    }

    /// Extract all entries in archive order.
    pub fn extract_all(&self) -> Result<Vec<(String, Vec<u8>)>> {
        self.extract_all_with_password(None)
    }

    /// Extract all entries with an optional password (UTF-8 bytes).
    pub fn extract_all_with_password(
        &self,
        password: Option<&str>,
    ) -> Result<Vec<(String, Vec<u8>)>> {
        if self.is_solid {
            let all = self.extract_solid()?;
            return Ok(self
                .entries
                .iter()
                .map(|e| e.name.clone())
                .zip(all)
                .collect());
        }
        self.entries
            .iter()
            .map(|e| Ok((e.name.clone(), self.extract_with_password(e, password)?)))
            .collect()
    }
}
