#![no_main]
//! Fuzz the ALZ/EGG parser (own code, highest risk surface): header parse,
//! entry walk, and bounded extraction of small entries.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    for archive in [
        jangmunzip_alz_egg::Archive::parse_egg(&[data]),
        jangmunzip_alz_egg::Archive::parse_alz(data),
    ] {
        let Ok(archive) = archive else { continue };
        // Bound work: extraction of a crafted entry must not turn the
        // fuzzer into a decompression-bomb benchmark.
        if archive.entries.len() > 64 {
            continue;
        }
        for entry in &archive.entries {
            if entry.uncompressed_size <= 1_000_000 {
                let _ = archive.extract(entry);
                let _ = archive.extract_with_password(entry, Some("fuzz"));
            }
        }
    }
});
