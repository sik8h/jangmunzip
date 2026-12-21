//! 7Z create/extract via sevenz-rust2 (LZMA2, non-solid in the spike).
//! 7Z entry names are UTF-16 in the format, so no CP949 recovery is needed;
//! extraction still goes through our own path guard instead of the
//! library's bulk extractor.

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

use sevenz_rust2::{ArchiveEntry, ArchiveReader, ArchiveWriter, Password};

use crate::{
    cleanup_created, create_new_file, enclosed_path, ensure_dest_dir, ensure_parent_dirs, formats,
    publish_no_overwrite, unique_temp_sibling, validate_output_name, ArchiveInput, Error, Result,
};
use std::collections::HashSet;

fn sevenz_err(e: sevenz_rust2::Error) -> Error {
    match e {
        // Header-encrypted archive opened without a password.
        sevenz_rust2::Error::PasswordRequired => Error::PasswordRequired,
        sevenz_rust2::Error::MaybeBadPassword(_) => Error::WrongPassword,
        other => Error::SevenZ(other.to_string()),
    }
}

/// Create a 7Z archive at `output` containing `inputs`.
pub fn create_7z(inputs: &[ArchiveInput], output: &Path) -> Result<()> {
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
    let result = create_7z_inner(inputs, &temp);
    match result {
        Ok(()) => publish_no_overwrite(&temp, output),
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(e)
        }
    }
}

fn create_7z_inner(inputs: &[ArchiveInput], output: &Path) -> Result<()> {
    let mut writer = ArchiveWriter::create(output).map_err(sevenz_err)?;
    writer.set_encrypt_header(false);
    for input in inputs {
        writer.set_content_methods(crate::archive_ops::sevenz_methods(1, input, None));
        let entry = ArchiveEntry::from_path(&input.source, input.name.clone());
        let src = BufReader::with_capacity(256 << 10, File::open(&input.source)?);
        writer
            .push_archive_entry(entry, Some(src))
            .map_err(sevenz_err)?;
    }
    writer.finish().map_err(Error::Io)?;
    Ok(())
}

/// Extract every entry of the 7Z at `archive` into `dest`.
/// Returns the extracted file paths. Unsafe entry paths abort extraction.
pub fn extract_7z(archive: &Path, dest: &Path) -> Result<Vec<PathBuf>> {
    ensure_dest_dir(dest)?;
    let mut reader = ArchiveReader::open(archive, Password::empty()).map_err(sevenz_err)?;
    // H1/M3 declared guard.
    let lim = formats::Limits::default();
    if reader.archive().files.len() > lim.max_entries {
        return Err(Error::Bomb("entry count exceeds limit".into()));
    }
    let mut total = 0u64;
    let mut seen: HashSet<String> = HashSet::new();
    for f in &reader.archive().files {
        if f.has_windows_attributes && f.windows_attributes & 0x400 != 0 {
            return Err(Error::UnsafePath(format!("symlink entry: {}", f.name)));
        }
        if f.is_directory {
            continue;
        }
        if !seen.insert(crate::canonical_entry_key(&f.name)) {
            return Err(Error::UnsafePath(format!("duplicate entry: {}", f.name)));
        }
        if f.size > lim.max_entry_bytes {
            return Err(Error::Bomb(format!(
                "entry {} declared {} > limit {}",
                f.name, f.size, lim.max_entry_bytes
            )));
        }
        total = total.saturating_add(f.size);
    }
    let packed = std::fs::metadata(archive).map(|m| m.len()).ok();
    formats::check_declared(packed, total, &lim).map_err(|e| Error::Bomb(e.to_string()))?;
    let mut created_files: Vec<PathBuf> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let mut extracted = Vec::new();
    let mut failure: Option<Error> = None;
    let dest_buf = dest.to_path_buf();
    let result = reader.for_each_entries(|entry, entry_reader| {
        if failure.is_some() {
            return Ok(false);
        }
        let name = crate::filename::compose_hangul(&entry.name);
        match enclosed_path(&dest_buf, &name) {
            Ok(out_path) => {
                if entry.is_directory {
                    let dir_result = (|| -> Result<()> {
                        ensure_parent_dirs(&dest_buf, &out_path, &mut created_dirs)?;
                        match std::fs::symlink_metadata(&out_path) {
                            Ok(md) => {
                                if md.file_type().is_symlink() || !md.is_dir() {
                                    Err(Error::UnsafePath(out_path.display().to_string()))
                                } else {
                                    Ok(())
                                }
                            }
                            Err(_) => {
                                std::fs::create_dir(&out_path)?;
                                created_dirs.push(out_path.clone());
                                Ok(())
                            }
                        }
                    })();
                    if let Err(e) = dir_result {
                        failure = Some(e);
                        return Ok(false);
                    }
                    return Ok(true);
                }
                let write_result = (|| -> Result<()> {
                    ensure_parent_dirs(&dest_buf, &out_path, &mut created_dirs)?;
                    let mut out = create_new_file(&out_path)?;
                    created_files.push(out_path.clone());
                    let mut limited = entry_reader.take(entry.size);
                    io::copy(&mut limited, &mut out)?;
                    Ok(())
                })();
                match write_result {
                    Ok(()) => {
                        extracted.push(out_path);
                        Ok(true)
                    }
                    Err(e) => {
                        failure = Some(e);
                        Ok(false)
                    }
                }
            }
            Err(e) => {
                failure = Some(e);
                Ok(false)
            }
        }
    });
    if let Some(e) = failure {
        cleanup_created(&created_files, &created_dirs);
        return Err(e);
    }
    if let Err(e) = result {
        cleanup_created(&created_files, &created_dirs);
        return Err(sevenz_err(e));
    }
    Ok(extracted)
}
