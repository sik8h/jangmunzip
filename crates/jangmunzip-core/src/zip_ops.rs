//! ZIP create/extract (Deflate). Entry names are recovered through
//! [`crate::filename`] so legacy CP949 names extract as proper Hangul.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::filename::recover_filename;
use crate::{
    cleanup_created, create_new_file, enclosed_path, ensure_dest_dir, ensure_parent_dirs,
    formats, publish_no_overwrite, unique_temp_sibling, validate_output_name, ArchiveInput,
    Error, Result,
};
use std::collections::HashSet;

fn zip_err(e: zip::result::ZipError) -> Error {
    Error::Zip(e.to_string())
}

/// Create a ZIP archive at `output` containing `inputs` (Deflate, level 6).
pub fn create_zip(inputs: &[ArchiveInput], output: &Path) -> Result<()> {
    create_zip_with_level(inputs, output, Some(6))
}

pub fn create_zip_with_level(
    inputs: &[ArchiveInput],
    output: &Path,
    level: Option<i64>,
) -> Result<()> {
    validate_output_name(
        &output
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )?;
    if output.symlink_metadata().is_ok() {
        return Err(Error::AlreadyExists(output.display().to_string()));
    }
    let temp = unique_temp_sibling(output);
    let result = create_zip_inner(inputs, &temp, level);
    match result {
        Ok(()) => publish_no_overwrite(&temp, output),
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(e)
        }
    }
}

fn create_zip_inner(inputs: &[ArchiveInput], output: &Path, level: Option<i64>) -> Result<()> {
    let file = File::create(output)?;
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(level)
        .large_file(true);
    let mut buf = [0u8; 64 * 1024];
    for input in inputs {
        writer
            .start_file(input.name.clone(), options)
            .map_err(zip_err)?;
        let mut src = File::open(&input.source)?;
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            writer.write_all(&buf[..n])?;
        }
    }
    writer.finish().map_err(zip_err)?;
    Ok(())
}

/// Extract every entry of the ZIP at `archive` into `dest`.
/// Returns the extracted file paths. Unsafe entry paths abort extraction.
pub fn extract_zip(archive: &Path, dest: &Path) -> Result<Vec<PathBuf>> {
    crate::check_zip_duplicates(archive)?;
    let file = File::open(archive)?;
    let mut zip = ZipArchive::new(file).map_err(zip_err)?;
    // H1/M3: declared guard before writing (formats::Limits unified).
    let lim = formats::Limits::default();
    if zip.len() > lim.max_entries {
        return Err(Error::Bomb("entry count exceeds limit".into()));
    }
    let mut total = 0u64;
    let mut seen: HashSet<String> = HashSet::new();
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(zip_err)?;
        let name = recover_filename(entry.name_raw(), false);
        if entry
            .unix_mode()
            .map(|m| m & 0o170000 == 0o120000)
            .unwrap_or(false)
        {
            return Err(Error::UnsafePath(format!("symlink entry: {name}")));
        }
        if name.ends_with('/') || name.ends_with('\\') {
            continue;
        }
        if !seen.insert(crate::canonical_entry_key(&name)) {
            return Err(Error::UnsafePath(format!("duplicate entry: {name}")));
        }
        if entry.size() > lim.max_entry_bytes {
            return Err(Error::Bomb(format!(
                "entry {name} declared {} > limit {}",
                entry.size(),
                lim.max_entry_bytes
            )));
        }
        total = total.saturating_add(entry.size());
    }
    let packed = std::fs::metadata(archive).map(|m| m.len()).ok();
    formats::check_declared(packed, total, &lim).map_err(|e| Error::Bomb(e.to_string()))?;

    ensure_dest_dir(dest)?;
    let mut created_files: Vec<PathBuf> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let result = (|| -> Result<Vec<PathBuf>> {
        let mut extracted = Vec::new();
        let mut written_total = 0u64;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(zip_err)?;
            let name = recover_filename(entry.name_raw(), false);
            let is_dir = name.ends_with('/') || name.ends_with('\\');
            let out_path = enclosed_path(dest, &name)?;
            if is_dir {
                ensure_parent_dirs(dest, &out_path, &mut created_dirs)?;
                match std::fs::symlink_metadata(&out_path) {
                    Ok(md) => {
                        if md.file_type().is_symlink() || !md.is_dir() {
                            return Err(Error::UnsafePath(out_path.display().to_string()));
                        }
                    }
                    Err(_) => {
                        std::fs::create_dir(&out_path)?;
                        created_dirs.push(out_path.clone());
                    }
                }
                continue;
            }
            ensure_parent_dirs(dest, &out_path, &mut created_dirs)?;
            let mut out = create_new_file(&out_path)?;
            created_files.push(out_path.clone());
            // Lying-header guard: cap actual bytes at declared+limits.
            let mut limited = (&mut entry).take(lim.max_entry_bytes + 1);
            let n = io::copy(&mut limited, &mut out)?;
            written_total += n;
            if n > lim.max_entry_bytes || written_total > lim.max_total_bytes {
                return Err(Error::Bomb("written size exceeds limit".into()));
            }
            if let Some(comp) = packed {
                if written_total > 1024 * 1024
                    && written_total > comp.saturating_mul(lim.max_ratio)
                {
                    return Err(Error::Bomb("ratio exceeds limit".into()));
                }
            }
            extracted.push(out_path);
        }
        Ok(extracted)
    })();
    if result.is_err() {
        cleanup_created(&created_files, &created_dirs);
    }
    result
}
