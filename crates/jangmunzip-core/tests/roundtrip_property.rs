//! Property-style roundtrip tests: pseudo-random file sets (Korean names,
//! empty files, deep paths, large files, boundary sizes) must survive
//! ZIP and 7Z compress -> extract byte-for-byte, with no missing or
//! extra files. Seeds are fixed so failures reproduce exactly; the seed
//! is printed in every assertion message.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use jangmunzip_core::{sevenz_ops, zip_ops, ArchiveInput};
use sha2::{Digest, Sha256};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn test_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir =
        std::env::temp_dir().join(format!("jangmunzip-prop-{}-{tag}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// xorshift64* — deterministic, dependency-free.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}

fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

const NAME_STEMS: &[&str] = &[
    "자료",
    "문서 파일",
    "한글 이름",
    "보고서(최종)",
    "사진-2026",
    "백업_복사본",
    "장문집",
    "거래처 목록",
    "data",
    "a",
    "긴파일이름긴파일이름긴파일이름",
    "특수문자!@#",
];
const EXTS: &[&str] = &["txt", "bin", "dat", "hwp", "xlsx", "jpg", ""];
const DIR_STEMS: &[&str] = &["하위폴더", "자료실", "2026년", "깊은 곳", "sub", "가나다"];

/// Content generator: pattern chosen per file so archives mix highly
/// compressible, incompressible, and boundary-crossing payloads.
fn gen_content(rng: &mut Rng, size: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(size);
    match rng.below(4) {
        0 => v.resize(size, 0), // zeros
        1 => {
            // repeated Korean text
            let unit = "장문집 왕복 속성 테스트\n".as_bytes();
            while v.len() < size {
                let take = (size - v.len()).min(unit.len());
                v.extend_from_slice(&unit[..take]);
            }
        }
        2 => {
            // incompressible random bytes
            while v.len() < size {
                v.extend_from_slice(&rng.next().to_le_bytes());
            }
            v.truncate(size);
        }
        _ => {
            // semi-compressible: runs of a slowly changing byte
            let mut b = rng.next() as u8;
            while v.len() < size {
                let run = 1 + rng.below(512) as usize;
                let take = run.min(size - v.len());
                v.resize(v.len() + take, b);
                b = b.wrapping_add(1 + rng.below(7) as u8);
            }
        }
    }
    v
}

fn gen_size(rng: &mut Rng) -> usize {
    match rng.below(8) {
        0 => 0,
        1 => 1,
        2 => rng.below(100) as usize,
        3 => 65_535, // 64KiB boundary - 1
        4 => 65_536, // 64KiB boundary
        5 => 65_537, // 64KiB boundary + 1
        6 => 50_000 + rng.below(100_000) as usize,
        _ => rng.below(10_000) as usize,
    }
}

/// One generated file set: archive entry name -> content.
fn gen_file_set(seed: u64) -> Vec<(String, Vec<u8>)> {
    let mut rng = Rng::new(seed);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();

    // Guaranteed edge cases in every set.
    files.push(("빈 파일.txt".to_string(), Vec::new()));
    files.push(("한바이트.bin".to_string(), vec![0xAB]));
    let deep = (0..8)
        .map(|i| format!("{}단계{i}", DIR_STEMS[i % DIR_STEMS.len()]))
        .collect::<Vec<_>>()
        .join("/")
        + "/깊은 파일.txt";
    files.push((deep, gen_content(&mut rng, 12_345)));
    // Large file: 384-512 KiB, pattern varies by seed. Still crosses
    // LZMA dictionary/block boundaries many times over while keeping
    // the debug-profile 7Z pass CI-friendly (suite target <60s).
    let large_size = 384 * 1024 + rng.below(128 * 1024) as usize;
    files.push(("큰 파일.bin".to_string(), gen_content(&mut rng, large_size)));

    // Random bulk. Index suffix guarantees unique entry names.
    let count = 4 + rng.below(20) as usize;
    for i in 0..count {
        let depth = rng.below(4) as usize;
        let mut name = String::new();
        for d in 0..depth {
            name.push_str(&format!("{}{d}/", rng.pick(DIR_STEMS)));
        }
        let ext = rng.pick(EXTS);
        name.push_str(&format!("{}-{i}", rng.pick(NAME_STEMS)));
        if !ext.is_empty() {
            name.push('.');
            name.push_str(ext);
        }
        let size = gen_size(&mut rng);
        files.push((name, gen_content(&mut rng, size)));
    }
    files
}

fn write_inputs(dir: &Path, files: &[(String, Vec<u8>)]) -> Vec<ArchiveInput> {
    let src = dir.join("src");
    let mut inputs = Vec::new();
    for (i, (name, data)) in files.iter().enumerate() {
        // Source files live flat under src/; entry name carries the path.
        let path = src.join(format!("src-{i}"));
        fs::create_dir_all(&src).unwrap();
        fs::write(&path, data).unwrap();
        inputs.push(ArchiveInput::new(name.clone(), path));
    }
    inputs
}

/// Recursively collect extracted files as entry-name -> sha256.
fn collect_extracted(dest: &Path) -> BTreeMap<String, String> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, sha256_hex(&fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dest, dest, &mut out);
    out
}

fn assert_roundtrip(
    seed: u64,
    format: &str,
    extracted_count: usize,
    dest: &Path,
    files: &[(String, Vec<u8>)],
) {
    assert_eq!(
        extracted_count,
        files.len(),
        "seed={seed} format={format}: extracted count mismatch"
    );
    let expected: BTreeMap<String, String> = files
        .iter()
        .map(|(name, data)| (name.clone(), sha256_hex(data)))
        .collect();
    let actual = collect_extracted(dest);
    assert_eq!(
        actual.len(),
        expected.len(),
        "seed={seed} format={format}: file set size mismatch\nmissing/extra diff: {:?}",
        expected
            .keys()
            .filter(|k| !actual.contains_key(*k))
            .chain(actual.keys().filter(|k| !expected.contains_key(*k)))
            .collect::<Vec<_>>()
    );
    for (name, hash) in &expected {
        assert_eq!(
            actual.get(name),
            Some(hash),
            "seed={seed} format={format}: content mismatch for {name}"
        );
    }
}

const SEEDS: &[u64] = &[1, 42, 0xDEAD_BEEF, 2026_1220, 987_654_321, 0x5EED];

#[test]
fn zip_random_file_sets_roundtrip() {
    // Rotate deflate levels across seeds: fast / normal / max.
    let levels = [Some(1), Some(6), Some(9)];
    for (idx, &seed) in SEEDS.iter().enumerate() {
        let dir = test_dir(&format!("zip-{seed}"));
        let files = gen_file_set(seed);
        let inputs = write_inputs(&dir, &files);
        let archive = dir.join("prop.zip");
        zip_ops::create_zip_with_level(&inputs, &archive, levels[idx % levels.len()])
            .unwrap_or_else(|e| panic!("seed={seed}: zip create failed: {e:?}"));
        let dest = dir.join("out");
        let extracted = zip_ops::extract_zip(&archive, &dest)
            .unwrap_or_else(|e| panic!("seed={seed}: zip extract failed: {e:?}"));
        assert_roundtrip(seed, "zip", extracted.len(), &dest, &files);
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn sevenz_random_file_sets_roundtrip() {
    for &seed in SEEDS {
        let dir = test_dir(&format!("7z-{seed}"));
        let files = gen_file_set(seed);
        let inputs = write_inputs(&dir, &files);
        let archive = dir.join("prop.7z");
        sevenz_ops::create_7z(&inputs, &archive)
            .unwrap_or_else(|e| panic!("seed={seed}: 7z create failed: {e:?}"));
        let dest = dir.join("out");
        let extracted = sevenz_ops::extract_7z(&archive, &dest)
            .unwrap_or_else(|e| panic!("seed={seed}: 7z extract failed: {e:?}"));
        assert_roundtrip(seed, "7z", extracted.len(), &dest, &files);
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn single_empty_and_single_large_file_roundtrip() {
    // Degenerate sets: only an empty file; only one large random file.
    let sets: Vec<Vec<(String, Vec<u8>)>> = vec![
        vec![("빈 파일만.txt".to_string(), Vec::new())],
        vec![(
            "하나뿐인 큰 파일.bin".to_string(),
            gen_content(&mut Rng::new(7), 1024 * 1024 + 13),
        )],
    ];
    for (idx, files) in sets.iter().enumerate() {
        for format in ["zip", "7z"] {
            let dir = test_dir(&format!("degenerate-{idx}-{format}"));
            let inputs = write_inputs(&dir, files);
            let dest = dir.join("out");
            let extracted = if format == "zip" {
                let archive = dir.join("one.zip");
                zip_ops::create_zip(&inputs, &archive).unwrap();
                zip_ops::extract_zip(&archive, &dest).unwrap()
            } else {
                let archive = dir.join("one.7z");
                sevenz_ops::create_7z(&inputs, &archive).unwrap();
                sevenz_ops::extract_7z(&archive, &dest).unwrap()
            };
            assert_roundtrip(idx as u64, format, extracted.len(), &dest, files);
            let _ = fs::remove_dir_all(&dir);
        }
    }
}
