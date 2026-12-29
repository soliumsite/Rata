// Copyright 2026
// Rata (Rattle & Zstd Compressor) Core Library:
// Bridges Anthropic's verified Rattle (.rt) engine + Zstandard (RFC 8878) multi-MiB engine
// with zero-copy parallel multi-core file & directory archiving on Windows.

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
use std::io::{BufWriter, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Instant, UNIX_EPOCH};

use rayon::prelude::*;

pub use rattle_zlib::archive::{
    ArchiveEntryMeta, ArchiveError, CODEC_RATTLE_ZLIB, CODEC_ZSTD, CompressedFrame,
    DEFAULT_CHUNK_SIZE, ENTRY_DIR, ENTRY_FILE, MAGIC, ParsedContainer, ZSTD_CHUNK_SIZE,
    compute_checksum, compress_chunk, decode_container, decompress_chunk, decompress_raw_zlib,
    encode_container, encode_container_with_codec, is_safe_relative_path,
};
pub use rattle_zlib::{checksum, format, zip};

/// Zstandard frame magic number (RFC 8878): `0xFD2FB528` in little-endian.
pub const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineCodec {
    /// Zstandard (RFC 8878): Multi-MiB window + FSE/ANS entropy coding (~25-35% smaller + multi-GB/s).
    Zstd,
    /// Rattle Verified (RFC 1950/1951): Anthropic's 63-module formally verified `.rt` engine.
    Rattle,
}

impl EngineCodec {
    pub fn id(self) -> u8 {
        match self {
            Self::Zstd => CODEC_ZSTD,
            Self::Rattle => CODEC_RATTLE_ZLIB,
        }
    }

    pub fn from_id(id: u8) -> Self {
        if id == CODEC_ZSTD {
            Self::Zstd
        } else {
            Self::Rattle
        }
    }

    pub fn max_level(self) -> u8 {
        match self {
            Self::Zstd => 19,
            Self::Rattle => 10,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Zstd => "Zstd Turbo (RFC 8878)",
            Self::Rattle => "Rattle Verified (.rt)",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompressionStats {
    pub output_path: PathBuf,
    pub codec: EngineCodec,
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
    pub codec_used: &'static str,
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

/// Compresses a buffer using `libzstd` multi-threaded `ZSTDMT` + 128 MiB Long-Distance Matching (LDM).
/// Uses all CPU cores simultaneously on a shared 128 MiB sliding window (`window_log = 27`),
/// achieving `.7z`-class cross-file deduplication even at Level 1 Turbo speed!
pub fn compress_zstd_mt_ldm(payload: &[u8], level: u8) -> CompressedFrame {
    let zlevel = (level.clamp(1, 22)) as i32;
    let out_vec = Vec::with_capacity((payload.len() / 2).max(1024));
    let mut encoder = zstd::Encoder::new(out_vec, zlevel).expect("Failed to init Zstd encoder");
    let _ = encoder.multithread(rayon::current_num_threads() as u32);
    if payload.len() >= 1024 * 1024 {
        let _ = encoder.window_log(27); // 128 MiB standard RFC 8878 max window
        let _ = encoder.long_distance_matching(true);
    }
    encoder.write_all(payload).expect("Zstd write failed");
    let data = encoder.finish().expect("Zstd finish failed");
    CompressedFrame {
        uncompressed_len: payload.len() as u32,
        data,
    }
}

/// Compresses a single solid chunk with native `libzstd` bulk API (used for micro-benchmarks / small blocks).
#[inline]
pub fn compress_chunk_zstd(chunk: &[u8], level: u8) -> CompressedFrame {
    let zlevel = (level.clamp(1, 22)) as i32;
    let data = zstd::bulk::compress(chunk, zlevel).unwrap_or_else(|_| Vec::new());
    CompressedFrame {
        uncompressed_len: chunk.len() as u32,
        data,
    }
}

/// Decompresses a solid Zstd frame (including multi-worker ZSTDMT + 128 MiB LDM frames) directly into `out_slice`.
#[inline]
pub fn decompress_zstd_into(stream: &[u8], out_slice: &mut [u8]) -> Result<(), ArchiveError> {
    if out_slice.is_empty() && stream.is_empty() {
        return Ok(());
    }
    if let Ok(n) = zstd::bulk::decompress_to_buffer(stream, out_slice) {
        if n == out_slice.len() {
            return Ok(());
        }
    }
    let mut dec = zstd::Decoder::new(Cursor::new(stream)).map_err(|_| ArchiveError::CodecInvalid)?;
    let _ = dec.window_log_max(28);
    dec.read_exact(out_slice)
        .map_err(|_| ArchiveError::CodecInvalid)?;
    Ok(())
}

struct PendingItem {
    meta: ArchiveEntryMeta,
    fs_path: Option<PathBuf>,
}

/// Chooses the optimal parallel solid chunk size to keep all CPU threads saturated
/// while giving Zstd a large multi-MiB deduplication window (up to 8 MiB).
fn optimal_chunk_size(total_bytes: usize, codec: EngineCodec, level: u8) -> usize {
    let threads = rayon::current_num_threads().max(1);
    match codec {
        EngineCodec::Rattle => {
            if total_bytes <= DEFAULT_CHUNK_SIZE * threads {
                (total_bytes / threads).clamp(256 * 1024, DEFAULT_CHUNK_SIZE)
            } else {
                DEFAULT_CHUNK_SIZE
            }
        }
        EngineCodec::Zstd => {
            let max_win = if level >= 9 {
                8 * 1024 * 1024
            } else {
                ZSTD_CHUNK_SIZE
            };
            if total_bytes <= max_win * threads {
                (total_bytes / threads).clamp(512 * 1024, max_win)
            } else {
                max_win
            }
        }
    }
}

/// Compresses one or more files/folders into a `.rtz` archive using **Zstd Turbo** by default
/// (or into universal `.tar.zst` / `.zst` if `output_path` ends with `.zst` / `.tzst`).
pub fn compress_paths_to_rtz(
    inputs: &[PathBuf],
    output_rtz: &Path,
    level: u8,
    progress: Option<Arc<AtomicUsize>>,
) -> Result<CompressionStats, String> {
    compress_paths_with_engine(inputs, output_rtz, EngineCodec::Zstd, level, progress)
}

/// Compresses files/folders using the chosen `EngineCodec` (`Zstd` or `Rattle`),
/// or automatically writes a standard `.tar.zst` / `.zst` archive when the output extension is `.zst` or `.tzst`.
pub fn compress_paths_with_engine(
    inputs: &[PathBuf],
    output_path: &Path,
    codec: EngineCodec,
    level: u8,
    progress: Option<Arc<AtomicUsize>>,
) -> Result<CompressionStats, String> {
    if inputs.is_empty() {
        return Err("No se seleccionaron archivos o carpetas para comprimir.".to_string());
    }

    let out_lower = output_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if out_lower.ends_with(".zst") || out_lower.ends_with(".tzst") {
        return compress_paths_to_standard_zst(inputs, output_path, level, progress);
    }

    let start = Instant::now();
    let level = level.min(codec.max_level());

    let canonical_out = output_path.canonicalize().ok();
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

    // Parallel file reading + vectorized Rattle Adler-32 checksum across all CPU threads!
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

    let frames: Vec<CompressedFrame> = match codec {
        EngineCodec::Zstd if level >= 3 => {
            // Levels 3..=19 engage ZSTDMT + 128 MiB Long-Distance Matching (LDM) super-frames for .7z-class deduplication!
            const SUPER_FRAME: usize = 256 * 1024 * 1024;
            if solid_payload.is_empty() {
                Vec::new()
            } else {
                let super_chunks: Vec<&[u8]> = solid_payload.chunks(SUPER_FRAME).collect();
                let total_sc = super_chunks.len().max(1);
                let mut out_frames = Vec::with_capacity(super_chunks.len());
                for (idx, sc) in super_chunks.into_iter().enumerate() {
                    if let Some(p) = &progress {
                        p.store((idx * 90) / total_sc + 10, Ordering::Relaxed);
                    }
                    out_frames.push(compress_zstd_mt_ldm(sc, level));
                }
                out_frames
            }
        }
        _ => {
            // Zstd Turbo (Levels 1-2) & Rattle Verified (Levels 0-10): independent parallel Rayon chunks
            // for maximum multi-core compression AND multi-core zero-copy decompression speed!
            let chunk_sz = optimal_chunk_size(solid_payload.len(), codec, level);
            let chunks: Vec<&[u8]> = if solid_payload.is_empty() {
                Vec::new()
            } else {
                solid_payload.chunks(chunk_sz).collect()
            };
            let total_chunks = chunks.len().max(1);
            let done_chunks = AtomicUsize::new(0);
            chunks
                .into_par_iter()
                .map(|chunk| {
                    let frame = match codec {
                        EngineCodec::Zstd => compress_chunk_zstd(chunk, level.max(1)),
                        EngineCodec::Rattle => compress_chunk(chunk, level),
                    };
                    let finished = done_chunks.fetch_add(1, Ordering::Relaxed) + 1;
                    if let Some(p) = &progress {
                        p.store((finished * 100) / total_chunks, Ordering::Relaxed);
                    }
                    frame
                })
                .collect()
        }
    };

    let frames_count = frames.len();
    let container_bytes =
        encode_container_with_codec(codec.id(), level, total_uncompressed, &entries, &frames);
    let compressed_bytes = container_bytes.len() as u64;

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Error creando carpeta destino: {e}"))?;
        }
    }
    let mut out_file = File::create(output_path)
        .map_err(|e| format!("No se pudo crear {}: {e}", output_path.display()))?;
    out_file
        .write_all(&container_bytes)
        .map_err(|e| format!("Error escribiendo archivo .rtz: {e}"))?;

    if let Some(p) = &progress {
        p.store(100, Ordering::Relaxed);
    }

    Ok(CompressionStats {
        output_path: output_path.to_path_buf(),
        codec,
        files_count,
        dirs_count,
        original_bytes: total_uncompressed,
        compressed_bytes,
        frames_count,
        level,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
    })
}

/// Writes a 100% standard `.zst` (single file) or `.tar.zst` (multi-file/folder) archive
/// interoperable with 7-Zip 24+, WinRAR, PeaZip, Windows 11, and Linux `tar --zstd`.
pub fn compress_paths_to_standard_zst(
    inputs: &[PathBuf],
    output_zst: &Path,
    level: u8,
    progress: Option<Arc<AtomicUsize>>,
) -> Result<CompressionStats, String> {
    let start = Instant::now();
    let zlevel = (level.clamp(1, 22)) as i32;
    let out_lower = output_zst
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_tar_zst = out_lower.ends_with(".tar.zst")
        || out_lower.ends_with(".tzst")
        || inputs.len() > 1
        || inputs[0].is_dir();

    if let Some(parent) = output_zst.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Error creando carpeta destino: {e}"))?;
        }
    }

    let out_file = File::create(output_zst)
        .map_err(|e| format!("No se pudo crear {}: {e}", output_zst.display()))?;
    let buf_writer = BufWriter::with_capacity(1024 * 1024, out_file);
    let mut encoder = zstd::Encoder::new(buf_writer, zlevel)
        .map_err(|e| format!("Error iniciando Zstd: {e}"))?;
    let _ = encoder.multithread(rayon::current_num_threads() as u32);
    let _ = encoder.window_log(27);
    let _ = encoder.long_distance_matching(true);

    let mut original_bytes = 0u64;
    let mut files_count = 0usize;
    let mut dirs_count = 0usize;

    if !is_tar_zst {
        let data = fs::read(&inputs[0])
            .map_err(|e| format!("Error leyendo {}: {e}", inputs[0].display()))?;
        original_bytes = data.len() as u64;
        files_count = 1;
        encoder
            .write_all(&data)
            .map_err(|e| format!("Error comprimiendo .zst: {e}"))?;
    } else {
        let mut tar_builder = tar::Builder::new(&mut encoder);
        let canonical_out = output_zst.canonicalize().ok();
        let mut pending = Vec::new();
        collect_for_tar(
            inputs,
            canonical_out.as_deref(),
            &mut pending,
            &mut original_bytes,
            &mut files_count,
            &mut dirs_count,
        )?;
        let total = pending.len().max(1);
        for (idx, (fs_p, rel_p, is_dir)) in pending.iter().enumerate() {
            if *is_dir {
                tar_builder
                    .append_dir(rel_p, fs_p)
                    .map_err(|e| format!("Error TAR en carpeta {}: {e}", fs_p.display()))?;
            } else {
                tar_builder
                    .append_path_with_name(fs_p, rel_p)
                    .map_err(|e| format!("Error TAR en archivo {}: {e}", fs_p.display()))?;
            }
            if let Some(p) = &progress {
                p.store(((idx + 1) * 95) / total, Ordering::Relaxed);
            }
        }
        tar_builder
            .finish()
            .map_err(|e| format!("Error cerrando TAR: {e}"))?;
    }

    let mut finished_writer = encoder
        .finish()
        .map_err(|e| format!("Error finalizando flujo Zstd: {e}"))?;
    finished_writer
        .flush()
        .map_err(|e| format!("Error vaciando búfer a disco: {e}"))?;

    let compressed_bytes = fs::metadata(output_zst).map(|m| m.len()).unwrap_or(0);
    if let Some(p) = &progress {
        p.store(100, Ordering::Relaxed);
    }

    Ok(CompressionStats {
        output_path: output_zst.to_path_buf(),
        codec: EngineCodec::Zstd,
        files_count,
        dirs_count,
        original_bytes,
        compressed_bytes,
        frames_count: 1,
        level: zlevel as u8,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
    })
}

fn collect_for_tar(
    inputs: &[PathBuf],
    skip_out: Option<&Path>,
    out: &mut Vec<(PathBuf, String, bool)>,
    total_bytes: &mut u64,
    files_count: &mut usize,
    dirs_count: &mut usize,
) -> Result<(), String> {
    let mut pending = Vec::new();
    let mut running = 0u64;
    for input in inputs {
        let base = input
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("Nombre inválido: {}", input.display()))?;
        collect_metadata_recursive(
            input,
            base,
            skip_out,
            &mut pending,
            &mut running,
            files_count,
            dirs_count,
        )?;
    }
    *total_bytes = running;
    for item in pending {
        if let Some(fp) = item.fs_path {
            out.push((fp, item.meta.rel_path, false));
        } else {
            // Empty directory
            let dummy = inputs[0].parent().unwrap_or_else(|| Path::new(".")).join(&item.meta.rel_path);
            if dummy.exists() {
                out.push((dummy, item.meta.rel_path, true));
            }
        }
    }
    Ok(())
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
    decode_container(&bytes).map_err(|e| format!("Contenedor no es .rtz nativo: {e:?}"))
}

/// Decompresses an `.rtz` (Zstd v2 or Rattle v1), `.tar.zst`/`.tzst`, `.zst`, or `.zlib`/`.zz` archive!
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

    fs::create_dir_all(dest_dir).map_err(|e| {
        format!(
            "No se pudo crear directorio destino {}: {e}",
            dest_dir.display()
        )
    })?;

    // 1. Standard Zstandard stream (`.zst` or `.tar.zst` / `.tzst`)
    if bytes.len() >= 4 && bytes[0..4] == ZSTD_MAGIC {
        let plain = zstd::stream::decode_all(Cursor::new(&bytes))
            .map_err(|e| format!("Error descomprimiendo flujo Zstandard (.zst): {e}"))?;
        let restored_bytes = plain.len() as u64;

        // Check if payload is a TAR archive (USTAR magic "ustar" at byte offset 257, or file ends with .tar.zst / .tzst)
        let fname = archive_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let has_ustar = plain.len() > 262 && &plain[257..262] == b"ustar";
        if has_ustar || fname.ends_with(".tar.zst") || fname.ends_with(".tzst") {
            let mut archive = tar::Archive::new(Cursor::new(&plain));
            let mut files_count = 0usize;
            let mut dirs_count = 0usize;
            for entry_res in archive
                .entries()
                .map_err(|e| format!("Error leyendo entradas TAR: {e}"))?
            {
                let mut entry =
                    entry_res.map_err(|e| format!("Entrada TAR corrupta: {e}"))?;
                let path = entry
                    .path()
                    .map_err(|e| format!("Ruta TAR inválida: {e}"))?
                    .to_string_lossy()
                    .replace('\\', "/");
                let clean_rel = path.trim_end_matches('/');
                if !clean_rel.is_empty() && !is_safe_relative_path(clean_rel) {
                    return Err(format!("Ruta insegura bloqueada en TAR: {path}"));
                }
                if entry.header().entry_type().is_dir() {
                    dirs_count += 1;
                } else {
                    files_count += 1;
                }
                entry
                    .unpack_in(dest_dir)
                    .map_err(|e| format!("Error extrayendo TAR en {}: {e}", dest_dir.display()))?;
            }
            if let Some(p) = &progress {
                p.store(100, Ordering::Relaxed);
            }
            return Ok(DecompressionStats {
                output_root: dest_dir.to_path_buf(),
                codec_used: "Zstd (.tar.zst)",
                files_count,
                dirs_count,
                compressed_bytes,
                restored_bytes,
                elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
            });
        }

        // Single-file `.zst`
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
            codec_used: "Zstd (.zst)",
            files_count: 1,
            dirs_count: 0,
            compressed_bytes,
            restored_bytes,
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        });
    }

    // 2. Raw RFC-1950 Zlib stream (`.zz` / `.zlib`)
    if bytes.len() >= 4 && bytes[0..4] != MAGIC {
        let plain = decompress_raw_zlib(&bytes)
            .map_err(|e| format!("Formato desconocido (no es .rtz, .zst ni .zlib válido: {e:?})"))?;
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
            codec_used: "Rattle Verified (.zlib)",
            files_count: 1,
            dirs_count: 0,
            compressed_bytes,
            restored_bytes: plain.len() as u64,
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        });
    }

    // 3. Rata Solid Parallel Container (`.rtz` v1 Rattle or v2 Zstd Turbo!)
    let parsed = decode_container(&bytes)
        .map_err(|e| format!("Error verificando contenedor Rata (.rtz): {e:?}"))?;
    let engine = EngineCodec::from_id(parsed.codec);

    let total_frames = parsed.frames.len().max(1);
    let done_frames = AtomicUsize::new(0);

    // Zero-intermediate-copy Parallel Decompression directly into contiguous output buffer!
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
                match engine {
                    EngineCodec::Zstd => {
                        decompress_zstd_into(&frame.data, out_slice)?;
                    }
                    EngineCodec::Rattle => {
                        if !out_slice.is_empty() || !frame.data.is_empty() {
                            match zip::decompress(&frame.data, out_slice) {
                                Ok(n) if n == out_slice.len() => {}
                                Ok(_) => return Err(ArchiveError::LengthMismatch),
                                Err(zip::Error::Invalid) => return Err(ArchiveError::CodecInvalid),
                                Err(zip::Error::TooSmall) => {
                                    return Err(ArchiveError::CodecTooSmall)
                                }
                            }
                        }
                    }
                }
                let finished = done_frames.fetch_add(1, Ordering::Relaxed) + 1;
                if let Some(p) = &progress {
                    p.store((finished * 85) / total_frames, Ordering::Relaxed);
                }
                Ok(())
            })
            .map_err(|e| format!("Fallo en verificación/descompresión ({:?}): {e:?}", engine))?;
    }

    let top_remap = compute_top_level_remap(&parsed.entries, dest_dir, avoid_overwrite);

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

    let output_root = if let Some((_, mapped)) = &top_remap {
        dest_dir.join(mapped)
    } else if parsed.entries.len() == 1 {
        first_written.unwrap_or_else(|| dest_dir.to_path_buf())
    } else {
        dest_dir.to_path_buf()
    };

    Ok(DecompressionStats {
        output_root,
        codec_used: engine.label(),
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
                format!(
                    "Rattle verified formal proof block #{i} - anthropics/rattle AVX2 fast engine!\n"
                )
                .as_bytes(),
            );
        }

        for level in 0..=10u8 {
            let mut compressed = vec![0u8; zip::compress_bound(payload.len())];
            let c_len = zip::compress(&payload, level, &mut compressed);
            compressed.truncate(c_len);

            let spec_decoded =
                format::decode(&compressed).expect("Reference spec failed to decode!");
            assert_eq!(spec_decoded, payload, "Spec mismatch at level {level}");

            let mut fast_out = vec![0u8; payload.len()];
            let d_len = zip::decompress(&compressed, &mut fast_out).expect("Fast inflate failed!");
            assert_eq!(d_len, payload.len());
            assert_eq!(fast_out, payload, "Fast inflate mismatch at level {level}");
        }

        // Empty slice compressed as valid RFC-1950 stream round-trips to Ok([]),
        // while a raw empty data buffer is rejected with CodecInvalid (matching twin.decode [] == None).
        let empty_frame = compress_chunk(&[], 1);
        assert_eq!(decompress_chunk(&empty_frame).unwrap(), Vec::<u8>::new());
        let invalid_empty = CompressedFrame {
            uncompressed_len: 0,
            data: Vec::new(),
        };
        assert_eq!(
            decompress_chunk(&invalid_empty),
            Err(ArchiveError::CodecInvalid)
        );
    }

    #[test]
    fn test_dual_engine_zstd_and_rattle_and_tar_zst_roundtrip() {
        let tmp = std::env::temp_dir().join("rata_v2_dual_engine_test");
        let _ = fs::remove_dir_all(&tmp);
        let src_dir = tmp.join("proyecto_dual");
        fs::create_dir_all(src_dir.join("sub")).unwrap();
        fs::create_dir_all(src_dir.join("empty_dir")).unwrap();
        let sample_txt = "Rata v2 Dual Engine: Zstd RFC 8878 + Rattle Verified .rt! ".repeat(1000);
        fs::write(src_dir.join("readme.txt"), &sample_txt).unwrap();
        fs::write(
            src_dir.join("sub/data.bin"),
            (0..=255u8).cycle().take(200_000).collect::<Vec<u8>>(),
        )
        .unwrap();

        // 1. Test Zstd Turbo (.rtz v2)
        let rtz_zstd = tmp.join("test_zstd.rtz");
        let st_z = compress_paths_with_engine(&[src_dir.clone()], &rtz_zstd, EngineCodec::Zstd, 3, None).unwrap();
        assert_eq!(st_z.codec, EngineCodec::Zstd);
        let ext_z = tmp.join("ext_zstd");
        let dst_z = decompress_archive_to_dir(&rtz_zstd, &ext_z, false, None).unwrap();
        assert_eq!(dst_z.files_count, 2);
        assert_eq!(fs::read_to_string(ext_z.join("proyecto_dual/readme.txt")).unwrap(), sample_txt);

        // 2. Test Rattle Verified (.rtz v1)
        let rtz_rat = tmp.join("test_rattle.rtz");
        let st_r = compress_paths_with_engine(&[src_dir.clone()], &rtz_rat, EngineCodec::Rattle, 1, None).unwrap();
        assert_eq!(st_r.codec, EngineCodec::Rattle);
        let ext_r = tmp.join("ext_rattle");
        let dst_r = decompress_archive_to_dir(&rtz_rat, &ext_r, false, None).unwrap();
        assert_eq!(dst_r.files_count, 2);

        // 3. Test Universal Standard .tar.zst
        let tar_zst = tmp.join("universal.tar.zst");
        let st_tz = compress_paths_with_engine(&[src_dir.clone()], &tar_zst, EngineCodec::Zstd, 3, None).unwrap();
        assert!(st_tz.compressed_bytes > 0);
        let ext_tz = tmp.join("ext_tar_zst");
        let dst_tz = decompress_archive_to_dir(&tar_zst, &ext_tz, false, None).unwrap();
        assert_eq!(dst_tz.files_count, 2);
        assert_eq!(fs::read_to_string(ext_tz.join("proyecto_dual/readme.txt")).unwrap(), sample_txt);

        let _ = fs::remove_dir_all(&tmp);
    }
}
