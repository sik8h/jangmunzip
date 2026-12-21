//! Korean filename recovery for archive entries.
//!
//! Legacy Korean archives (old ALZip/Bandizip/Windows Explorer ZIPs) store
//! filenames as CP949 bytes without the UTF-8 flag. macOS archives store
//! decomposed Hangul jamo (NFD). Both look broken on a modern Windows PC;
//! this module turns raw entry-name bytes into a clean NFC string.

/// Recover a display/extract filename from raw archive entry-name bytes.
///
/// - `utf8_flag`: the archive format's "name is UTF-8" marker (ZIP GP bit 11).
/// - Valid UTF-8 is kept (then Hangul jamo are composed to NFC).
/// - Invalid UTF-8 is decoded as CP949 (WHATWG EUC-KR, a CP949 superset).
pub fn recover_filename(raw: &[u8], utf8_flag: bool) -> String {
    if raw.is_ascii() {
        return String::from_utf8_lossy(raw).into_owned();
    }
    match std::str::from_utf8(raw) {
        Ok(s) if utf8_flag || looks_like_real_utf8(s) => compose_hangul(s),
        Ok(s) => {
            // Valid UTF-8 bytes but no flag: could be CP949 bytes that happen
            // to parse as UTF-8. Prefer CP949 only when it yields Hangul and
            // the UTF-8 reading does not.
            let (cp949, had_errors) = crate::alz_egg::decode_cp949(raw);
            // café.txt: valid UTF-8 Latin text must not be
            // reinterpreted as CP949 Hangul (caf챕.txt).
            let real_text = s
                .chars()
                .any(|c| matches!(c as u32, 0x00C0..=0x024F | 0x0370..=0x03FF | 0x0400..=0x04FF));
            if !had_errors && contains_hangul(&cp949) && !contains_hangul(s) && !real_text {
                compose_hangul(&cp949)
            } else {
                compose_hangul(s)
            }
        }
        Err(_) => {
            let (decoded, _) = crate::alz_egg::decode_cp949(raw);
            compose_hangul(&decoded)
        }
    }
}

/// Recover a filename that was already mis-decoded as Latin-1/CP437-ish text
/// (each original byte became the char with that code point), a common way
/// CP949 names surface from tools that ignore the encoding. Returns the
/// input unchanged when the mojibake theory does not produce Hangul.
pub fn recover_mojibake_str(name: &str) -> String {
    if name.is_ascii() || contains_hangul(name) {
        return compose_hangul(name);
    }
    if name.chars().any(|c| (c as u32) > 0xFF) {
        return compose_hangul(name);
    }
    let bytes: Vec<u8> = name.chars().map(|c| c as u8).collect();
    let (decoded, had_errors) = crate::alz_egg::decode_cp949(&bytes);
    if !had_errors && contains_hangul(&decoded) {
        compose_hangul(&decoded)
    } else {
        compose_hangul(name)
    }
}

fn looks_like_real_utf8(s: &str) -> bool {
    // Real UTF-8 Korean names contain Hangul syllables/jamo. CP949 byte
    // strings that accidentally parse as UTF-8 almost never do.
    contains_hangul(s)
}

pub fn contains_hangul(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c as u32,
            0xAC00..=0xD7A3   // Hangul syllables
            | 0x1100..=0x11FF // Hangul jamo
            | 0x3130..=0x318F // Hangul compatibility jamo
        )
    })
}

/// Compose decomposed Hangul jamo (NFD, as produced by macOS) into syllables
/// (NFC). Only Hangul composition is handled; other scripts pass through.
pub fn compose_hangul(s: &str) -> String {
    const S_BASE: u32 = 0xAC00;
    const L_BASE: u32 = 0x1100;
    const V_BASE: u32 = 0x1161;
    const T_BASE: u32 = 0x11A7;
    const L_COUNT: u32 = 19;
    const V_COUNT: u32 = 21;
    const T_COUNT: u32 = 28;
    const N_COUNT: u32 = V_COUNT * T_COUNT;

    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        let cp = c as u32;
        // L jamo followed by V jamo -> LV syllable, maybe + T jamo.
        if (L_BASE..L_BASE + L_COUNT).contains(&cp) {
            if let Some(&next) = chars.peek() {
                let v = next as u32;
                if (V_BASE..V_BASE + V_COUNT).contains(&v) {
                    chars.next();
                    let mut syllable = S_BASE + ((cp - L_BASE) * V_COUNT + (v - V_BASE)) * T_COUNT;
                    if let Some(&next2) = chars.peek() {
                        let t = next2 as u32;
                        if (T_BASE + 1..T_BASE + T_COUNT).contains(&t) {
                            chars.next();
                            syllable += t - T_BASE;
                        }
                    }
                    out.push(char::from_u32(syllable).unwrap_or(c));
                    continue;
                }
            }
        }
        // LV syllable followed by T jamo -> LVT syllable.
        if (S_BASE..S_BASE + L_COUNT * N_COUNT).contains(&cp)
            && (cp - S_BASE).is_multiple_of(T_COUNT)
        {
            if let Some(&next) = chars.peek() {
                let t = next as u32;
                if (T_BASE + 1..T_BASE + T_COUNT).contains(&t) {
                    chars.next();
                    out.push(char::from_u32(cp + (t - T_BASE)).unwrap_or(c));
                    continue;
                }
            }
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // "한글자료.txt" in CP949 bytes.
    const CP949_NAME: &[u8] = &[
        0xC7, 0xD1, 0xB1, 0xDB, 0xC0, 0xDA, 0xB7, 0xE1, b'.', b't', b'x', b't',
    ];

    #[test]
    fn cp949_bytes_recover_to_hangul() {
        assert_eq!(recover_filename(CP949_NAME, false), "한글자료.txt");
    }

    #[test]
    fn utf8_name_kept() {
        assert_eq!(
            recover_filename("한글자료.txt".as_bytes(), true),
            "한글자료.txt"
        );
        assert_eq!(
            recover_filename("한글자료.txt".as_bytes(), false),
            "한글자료.txt"
        );
    }

    #[test]
    fn ascii_name_kept() {
        assert_eq!(recover_filename(b"readme.txt", false), "readme.txt");
    }

    #[test]
    fn latin1_mojibake_recovers() {
        // CP949 bytes misread as Latin-1 chars: ÇÑ±ÛÀÚ·á.txt
        let mojibake: String = CP949_NAME.iter().map(|&b| b as char).collect();
        assert_eq!(recover_mojibake_str(&mojibake), "한글자료.txt");
    }

    #[test]
    fn nfd_jamo_compose_to_nfc() {
        // "한글" decomposed: 한글
        let nfd = "\u{1112}\u{1161}\u{11AB}\u{1100}\u{1173}\u{11AF}.txt";
        assert_eq!(compose_hangul(nfd), "한글.txt");
        assert_eq!(recover_filename(nfd.as_bytes(), true), "한글.txt");
    }

    #[test]
    fn non_korean_utf8_kept() {
        assert_eq!(recover_filename("café.txt".as_bytes(), true), "café.txt");
        // Even without the UTF-8 flag (callers cannot always read it).
        assert_eq!(recover_filename("café.txt".as_bytes(), false), "café.txt");
    }
}
