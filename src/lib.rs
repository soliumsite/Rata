// Copyright 2026
// RattleZip Core Library: Bridges the compiled Rattle (.rt) verified compression engine
// with parallel multi-core file & directory archiving on Windows.

pub mod context_menu;
pub mod rattle_std;

#[allow(
    unused_imports,
    unused_parens,
    unused_variables,
    dead_code,
    unused_labels,
    mismatched_lifetime_syntaxes,
    clippy::all
)]
pub mod rattle_zlib {
    include!(concat!(env!("OUT_DIR"), "/rattle_zlib/mod.rs"));
}

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Instant, UNIX_EPOCH};

use rayon::prelude::*;

pub use rattle_zlib::archive::{
    ArchiveEntryMeta, ArchiveError, CompressedFrame, DEFAULT_CHUNK_SIZE, ENTRY_DIR, ENTRY_FILE,
    MAGIC, ParsedContainer, compute_checksum, compress_chunk, decode_container, decompress_chunk,
    decompress_raw_zlib, encode_container,
};
pub use rattle_zlib::{checksum, format, zip};

#[derive(Clone, Debug)]
pub struct CompressionStats {
    pub output_path: PathBuf,
    pub files_count: usize,
    pub dirs_count: usize,
    pub original_bytes: u64,
    pub compressed_bytes: u64,
    pub frames_count: usize,
    pub level: u8,
    pub elapsed_ms: f64,
}

impl CompressionStats {
    pub fn ratio_percent(&self) -> f64 {
        if self.original_bytes == 0 {
            100.0
        } else {
            (self.compressed_bytes as f64 / self.original_bytes as f64) * 100.0
        }
    }

    pub fn saved_percent(&self) -> f64 {
        if self.original_bytes == 0 {
            0.0
        } else {
            (1.0 - (self.compressed_bytes as f64 / self.original_bytes as f64)) * 100.0
        }
    }

    pub fn throughput_mbs(&self) -> f64 {
        let secs = (self.elapsed_ms / 1000.0).max(1e-6);
        (self.original_bytes as f64 / (1024.0 * 1024.0)) / secs
    }
}

#[derive(Clone, Debug)]
pub struct DecompressionStats {
    pub output_root: PathBuf,
    pub files_count: usize,
    pub dirs_count: usize,
    pub compressed_bytes: u64,
    pub restored_bytes: u64,
    pub elapsed_ms: f64,
}

impl DecompressionStats {
    pub fn throughput_mbs(&self) -> f64 {
        let secs = (self.elapsed_ms / 1000.0).max(1e-6);
        (self.restored_bytes as f64 / (1024.0 * 1024.0)) / secs
    }
}

struct PendingItem {
    meta: ArchiveEntryMeta,
    fs_path: Option<PathBuf>,
}

/// Compresses one or more files/folders into a `.rtz` Rattle Solid Parallel Archive.
pub fn compress_paths_to_rtz(
    inputs: &[PathBuf],
    output_rtz: &Path,
    level: u8,
    progress: Option<Arc<AtomicUsize>>,
) -> Result<CompressionStats, String> {
    if inputs.is_empty() {
        return Err("No se seleccionaron archivos o carpetas para comprimir.".to_string());
    }
    let start = Instant::now();
    let level = level.min(10);

    let canonical_out = output_rtz.canonicalize().ok();
    let mut pending = Vec::new();
    let mut running_offset = 0u64;
    let mut files_count = 0usize;
    let mut dirs_count = 0usize;

    for input in inputs {
        if !input.exists() {
            return Err(format!("La ruta no existe: {}", input.display()));
        }
        let base_name = input
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("Nombre de archivo inválido: {}", input.display()))?;

        collect_metadata_recursive(
            input,
            base_name,
            canonical_out.as_deref(),
            &mut pending,
            &mut running_offset,
            &mut files_count,
            &mut dirs_count,
        )?;
    }

    let total_uncompressed = running_offset;
    let mut solid_payload = vec![0u8; total_uncompressed as usize];

    // Split contiguous solid buffer into exact per-file mutable slices and read + Adler-32 in parallel!
    {
        let mut tasks: Vec<(&mut PendingItem, &mut [u8])> = Vec::new();
        let mut rest = solid_payload.as_mut_slice();
        for item in &mut pending {
            if item.meta.kind == ENTRY_FILE {
                let sz = item.meta.size as usize;
                let (head, tail) = rest.split_at_mut(sz);
                tasks.push((item, head));
                rest = tail;
            }
        }

        tasks
            .into_par_iter()
            .try_for_each(|(item, dst_slice)| -> Result<(), String> {
                if let Some(path) = &item.fs_path {
                    let mut f = File::open(path)
                        .map_err(|e| format!("No se pudo abrir {}: {e}", path.display()))?;
                    f.read_exact(dst_slice)
                        .map_err(|e| format!("Error leyendo {}: {e}", path.display()))?;
                    item.meta.checksum = compute_checksum(dst_slice);
                }
                Ok(())
            })?;
    }

    let entries: Vec<ArchiveEntryMeta> = pending.into_iter().map(|p| p.meta).collect();

    let chunks: Vec<&[u8]> = if solid_payload.is_empty() {
        Vec::new()
    } else {
        solid_payload.chunks(DEFAULT_CHUNK_SIZE).collect()
    };

    let total_chunks = chunks.len().max(1);
    let done_chunks = AtomicUsize::new(0);

    // Parallel Rattle Verified Compression across all CPU threads!
    let frames: Vec<CompressedFrame> = chunks
        .into_par_iter()
        .map(|chunk| {
            let frame = compress_chunk(chunk, level);
            let finished = done_chunks.fetch_add(1, Ordering::Relaxed) + 1;
            if let Some(p) = &progress {
                p.store((finished * 100) / total_chunks, Ordering::Relaxed);
            }
            frame
        })
        .collect();

    let frames_count = frames.len();
    let container_bytes = encode_container(level, total_uncompressed, &entries, &frames);
    let compressed_bytes = container_bytes.len() as u64;

    if let Some(parent) = output_rtz.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta destino: {e}"))?;
        }
    }
    let mut out_file = File::create(output_rtz)
        .map_err(|e| format!("No se pudo crear {}: {e}", output_rtz.display()))?;
    out_file
        .write_all(&container_bytes)
        .map_err(|e| format!("Error escribiendo archivo .rtz: {e}"))?;

    if let Some(p) = &progress {
        p.store(100, Ordering::Relaxed);
    }

    Ok(CompressionStats {
        output_path: output_rtz.to_path_buf(),
        files_count,
        dirs_count,
        original_bytes: total_uncompressed,
        compressed_bytes,
        frames_count,
        level,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
    })
}

fn collect_metadata_recursive(
    fs_path: &Path,
    rel_path: &str,
    skip_output: Option<&Path>,
    pending: &mut Vec<PendingItem>,
    running_offset: &mut u64,
    files_count: &mut usize,
    dirs_count: &mut usize,
) -> Result<(), String> {
    if let (Some(skip), Ok(canon)) = (skip_output, fs_path.canonicalize()) {
        if skip == canon {
            return Ok(());
        }
    }

    let meta = fs::symlink_metadata(fs_path)
        .map_err(|e| format!("No se pudo leer metadatos de {}: {e}", fs_path.display()))?;

    let modified_unix = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    if meta.is_dir() {
        let mut child_entries: Vec<_> = fs::read_dir(fs_path)
            .map_err(|e| format!("No se pudo leer carpeta {}: {e}", fs_path.display()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Error listando carpeta {}: {e}", fs_path.display()))?;

        child_entries.sort_by_key(|e| e.file_name());

        if child_entries.is_empty() {
            *dirs_count += 1;
            pending.push(PendingItem {
                meta: ArchiveEntryMeta {
                    kind: ENTRY_DIR,
                    rel_path: rel_path.replace('\\', "/"),
                    offset: *running_offset,
                    size: 0,
                    modified_unix,
                    checksum: 1,
                },
                fs_path: None,
            });
        } else {
            *dirs_count += 1;
            for child in child_entries {
                let name = child.file_name();
                let name_str = name.to_string_lossy();
                let next_rel = format!("{}/{}", rel_path.replace('\\', "/"), name_str);
                collect_metadata_recursive(
                    &child.path(),
                    &next_rel,
                    skip_output,
                    pending,
                    running_offset,
                    files_count,
                    dirs_count,
                )?;
            }
        }
    } else if meta.is_file() {
        let size = meta.len();
        let offset = *running_offset;
        *running_offset += size;
        *files_count += 1;
        pending.push(PendingItem {
            meta: ArchiveEntryMeta {
                kind: ENTRY_FILE,
                rel_path: rel_path.replace('\\', "/"),
                offset,
                size,
                modified_unix,
                checksum: 1,
            },
            fs_path: Some(fs_path.to_path_buf()),
        });
    }
    Ok(())
}

/// Inspects an `.rtz` archive without decompressing its solid data frames.
pub fn inspect_rtz_file(archive_path: &Path) -> Result<ParsedContainer, String> {
    let bytes = fs::read(archive_path)
        .map_err(|e| format!("No se pudo abrir {}: {e}", archive_path.display()))?;
    decode_container(&bytes).map_err(|e| format!("Archivo .rtz inválido o corrupto: {e:?}"))
}

/// Decompresses an `.rtz` archive (or raw `.zz`/`.zlib` stream) into `dest_dir` using parallel Rattle threads.
pub fn decompress_archive_to_dir(
    archive_path: &Path,
    dest_dir: &Path,
    avoid_overwrite: bool,
    progress: Option<Arc<AtomicUsize>>,
) -> Result<DecompressionStats, String> {
    let start = Instant::now();
    let bytes = fs::read(archive_path)
        .map_err(|e| format!("No se pudo leer {}: {e}", archive_path.display()))?;
    let compressed_bytes = bytes.len() as u64;

    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("No se pudo crear directorio destino {}: {e}", dest_dir.display()))?;

    // Support both Rattle Solid Parallel (.rtz) AND raw single-file RFC 1950 (.zlib / .zz)
    if bytes.len() >= 4 && bytes[0..4] != MAGIC {
        let plain = decompress_raw_zlib(&bytes)
            .map_err(|e| format!("No es un archivo .rtz ni un flujo zlib válido ({e:?})"))?;
        let stem = archive_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("restored.bin");
        let out_file = unique_destination_path(&dest_dir.join(stem), avoid_overwrite);
        fs::write(&out_file, &plain)
            .map_err(|e| format!("Error escribiendo {}: {e}", out_file.display()))?;
        if let Some(p) = &progress {
            p.store(100, Ordering::Relaxed);
        }
        return Ok(DecompressionStats {
            output_root: out_file,
            files_count: 1,
            dirs_count: 0,
            compressed_bytes,
            restored_bytes: plain.len() as u64,
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        });
    }

    let parsed = decode_container(&bytes)
        .map_err(|e| format!("Error verificando contenedor Rattle (.rtz): {e:?}"))?;

    let total_frames = parsed.frames.len().max(1);
    let done_frames = AtomicUsize::new(0);

    // Zero-intermediate-copy Parallel Rattle Verified Decompression directly into contiguous output buffer!
    let mut solid_plain = vec![0u8; parsed.total_uncompressed as usize];
    {
        let mut frame_slices: Vec<(&CompressedFrame, &mut [u8])> =
            Vec::with_capacity(parsed.frames.len());
        let mut rest = solid_plain.as_mut_slice();
        for frame in &parsed.frames {
            let flen = frame.uncompressed_len as usize;
            if flen > rest.len() {
                return Err(
                    "Tamaño de bloque excede el tamaño descomprimido total declarado.".to_string(),
                );
            }
            let (head, tail) = rest.split_at_mut(flen);
            frame_slices.push((frame, head));
            rest = tail;
        }
        if !rest.is_empty() {
            return Err(
                "Tamaño descomprimido total no coincide con la suma de bloques.".to_string(),
            );
        }

        frame_slices
            .into_par_iter()
            .try_for_each(|(frame, out_slice)| -> Result<(), ArchiveError> {
                if !out_slice.is_empty() || !frame.data.is_empty() {
                    match zip::decompress(&frame.data, out_slice) {
                        Ok(n) if n == out_slice.len() => {}
                        Ok(_) => return Err(ArchiveError::LengthMismatch),
                        Err(zip::Error::Invalid) => return Err(ArchiveError::CodecInvalid),
                        Err(zip::Error::TooSmall) => return Err(ArchiveError::CodecTooSmall),
                    }
                }
                let finished = done_frames.fetch_add(1, Ordering::Relaxed) + 1;
                if let Some(p) = &progress {
                    p.store((finished * 85) / total_frames, Ordering::Relaxed);
                }
                Ok(())
            })
            .map_err(|e| format!("Fallo en verificación/descompresión Rattle: {e:?}"))?;
    }

    // Determine root renaming if `avoid_overwrite` is true and single top-level item already exists
    let top_remap = compute_top_level_remap(&parsed.entries, dest_dir, avoid_overwrite);

    // Pre-create all unique directories first so parallel file writes never contend on mkdir
    let mut dirs_count = 0usize;
    let mut unique_parent_dirs = std::collections::BTreeSet::new();
    let mut first_written: Option<PathBuf> = None;

    let resolved_entries: Vec<(&ArchiveEntryMeta, PathBuf)> = parsed
        .entries
        .iter()
        .map(|entry| {
            let rel = remap_rel_path(&entry.rel_path, top_remap.as_ref());
            let out_path = dest_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            (entry, out_path)
        })
        .collect();

    for (entry, out_path) in &resolved_entries {
        if first_written.is_none() {
            first_written = Some(out_path.clone());
        }
        if entry.kind == ENTRY_DIR {
            unique_parent_dirs.insert(out_path.clone());
            dirs_count += 1;
        } else if let Some(parent) = out_path.parent() {
            unique_parent_dirs.insert(parent.to_path_buf());
        }
    }

    for dir in &unique_parent_dirs {
        fs::create_dir_all(dir)
            .map_err(|e| format!("Error creando directorio {}: {e}", dir.display()))?;
    }

    // Parallel Adler-32 verification + multi-threaded file extraction!
    let file_entries: Vec<&(&ArchiveEntryMeta, PathBuf)> = resolved_entries
        .iter()
        .filter(|(e, _)| e.kind != ENTRY_DIR)
        .collect();
    let files_count = file_entries.len();

    file_entries
        .into_par_iter()
        .try_for_each(|(entry, out_path)| -> Result<(), String> {
            let start_off = entry.offset as usize;
            let end_off = start_off
                .checked_add(entry.size as usize)
                .ok_or_else(|| "Desbordamiento de índice en archivo .rtz".to_string())?;
            if end_off > solid_plain.len() {
                return Err("Archivo truncado dentro del bloque sólido .rtz".to_string());
            }
            let slice = &solid_plain[start_off..end_off];
            let actual_crc = compute_checksum(slice);
            if actual_crc != entry.checksum {
                return Err(format!(
                    "Fallo de integridad Adler-32 en '{}': esperado {:08x}, obtenido {:08x}",
                    entry.rel_path, entry.checksum, actual_crc
                ));
            }
            fs::write(out_path, slice)
                .map_err(|e| format!("Error escribiendo {}: {e}", out_path.display()))?;
            Ok(())
        })?;

    if let Some(p) = &progress {
        p.store(100, Ordering::Relaxed);
    }

    let output_root = if let Some(( _, mapped)) = &top_remap {
        dest_dir.join(mapped)
    } else if parsed.entries.len() == 1 {
        first_written.unwrap_or_else(|| dest_dir.to_path_buf())
    } else {
        dest_dir.to_path_buf()
    };

    Ok(DecompressionStats {
        output_root,
        files_count,
        dirs_count,
        compressed_bytes,
        restored_bytes: parsed.total_uncompressed,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
    })
}

fn compute_top_level_remap(
    entries: &[ArchiveEntryMeta],
    dest_dir: &Path,
    avoid_overwrite: bool,
) -> Option<(String, String)> {
    if !avoid_overwrite || entries.is_empty() {
        return None;
    }
    let first_top = entries[0].rel_path.split('/').next()?.to_string();
    let all_same_top = entries
        .iter()
        .all(|e| e.rel_path.split('/').next() == Some(first_top.as_str()));
    if !all_same_top {
        return None;
    }
    let candidate = dest_dir.join(&first_top);
    if !candidate.exists() {
        return None;
    }
    let unique = unique_destination_path(&candidate, true);
    let new_top = unique.file_name()?.to_str()?.to_string();
    Some((first_top, new_top))
}

fn remap_rel_path(rel_path: &str, remap: Option<&(String, String)>) -> String {
    if let Some((old_top, new_top)) = remap {
        if rel_path == old_top {
            return new_top.clone();
        }
        if let Some(rest) = rel_path.strip_prefix(&format!("{old_top}/")) {
            return format!("{new_top}/{rest}");
        }
    }
    rel_path.to_string()
}

pub fn unique_destination_path(base: &Path, avoid_overwrite: bool) -> PathBuf {
    if !avoid_overwrite || !base.exists() {
        return base.to_path_buf();
    }
    let parent = base.parent().unwrap_or_else(|| Path::new("."));
    let stem = base
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("archivo");
    let ext = base.extension().and_then(|s| s.to_str());

    for idx in 1..10_000 {
        let name = match ext {
            Some(e) => format!("{stem} ({idx}).{e}"),
            None => format!("{stem} ({idx})"),
        };
        let candidate = parent.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    base.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rattle_verified_zlib_all_levels_and_reference_spec() {
        let mut payload = Vec::new();
        for i in 0..2000 {
            payload.extend_from_slice(
                format!("Rattle verified formal proof block #{i} - anthropics/rattle AVX2 fast engine!\n").as_bytes(),
            );
        }

        for level in 0..=10u8 {
            let mut compressed = vec![0u8; zip::compress_bound(payload.len())];
            let c_len = zip::compress(&payload, level, &mut compressed);
            compressed.truncate(c_len);

            // 1. Verify against Rattle's 500-line RFC-1950/1951 formal reference specification decoder!
            let spec_decoded = format::decode(&compressed).expect("Reference spec failed to decode!");
            assert_eq!(spec_decoded, payload, "Spec mismatch at level {level}");

            // 2. Verify against Rattle's high-speed `faster` decoder!
            let mut fast_out = vec![0u8; payload.len()];
            let d_len = zip::decompress(&compressed, &mut fast_out).expect("Fast inflate failed!");
            assert_eq!(d_len, payload.len());
            assert_eq!(fast_out, payload, "Fast inflate mismatch at level {level}");
        }
    }

    #[test]
    fn test_rtz_parallel_archive_roundtrip() {
        let tmp = std::env::temp_dir().join("rattlezip_unit_test");
        let _ = fs::remove_dir_all(&tmp);
        let src_dir = tmp.join("proyecto_prueba");
        fs::create_dir_all(src_dir.join("subcarpeta")).unwrap();
        fs::create_dir_all(src_dir.join("vacia")).unwrap();
        fs::write(src_dir.join("hola.txt"), "¡Hola desde el lenguaje Rattle de Anthropic! ".repeat(500)).unwrap();
        fs::write(src_dir.join("subcarpeta/datos.bin"), (0..=255u8).cycle().take(150_000).collect::<Vec<u8>>()).unwrap();

        let archive = tmp.join("proyecto_prueba.rtz");
        let stats = compress_paths_to_rtz(&[src_dir.clone()], &archive, 9, None).unwrap();
        assert_eq!(stats.files_count, 2);
        assert!(stats.compressed_bytes < stats.original_bytes / 10);

        let extract_dir = tmp.join("extraido");
        let d_stats = decompress_archive_to_dir(&archive, &extract_dir, true, None).unwrap();
        assert_eq!(d_stats.files_count, 2);
        assert_eq!(d_stats.restored_bytes, stats.original_bytes);
        assert!(extract_dir.join("proyecto_prueba/vacia").is_dir());
        assert_eq!(
            fs::read(extract_dir.join("proyecto_prueba/hola.txt")).unwrap(),
            fs::read(src_dir.join("hola.txt")).unwrap()
        );
        assert_eq!(
            fs::read(extract_dir.join("proyecto_prueba/subcarpeta/datos.bin")).unwrap(),
            fs::read(src_dir.join("subcarpeta/datos.bin")).unwrap()
        );
        let _ = fs::remove_dir_all(&tmp);
    }
}
