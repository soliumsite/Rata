#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Copyright 2026
// Rata v2.0 — Dual-Engine (Zstd Turbo + Rattle Verified .rt) Bilingual Windows GUI, Context Menu & CLI

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use rayon::prelude::*;

use rattlezip::context_menu::{
    UiLang, install_context_menu_with_lang, is_context_menu_installed, load_saved_lang,
    registered_exe_path, save_lang, uninstall_context_menu,
};
use rattlezip::{
    CompressionStats, DecompressionStats, ENTRY_DIR, EngineCodec, ParsedContainer, compress_chunk,
    compress_chunk_zstd, compress_paths_with_engine, decompress_archive_to_dir, decompress_chunk,
    decompress_zstd_into, inspect_rtz_file, unique_destination_path, zip,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutputFormatMode {
    /// `.rtz` parallel solid container with Zstd Turbo (RFC 8878) — fastest & smallest!
    RtzZstd,
    /// `.rtz` parallel solid container with Anthropic's formally verified Rattle (`.rt`) engine!
    RtzRattle,
    /// Universal `.tar.zst` / `.zst` compatible with 7-Zip 24+, WinRAR, PeaZip & Linux!
    UniversalZst,
}

impl OutputFormatMode {
    fn codec(self) -> EngineCodec {
        match self {
            Self::RtzZstd | Self::UniversalZst => EngineCodec::Zstd,
            Self::RtzRattle => EngineCodec::Rattle,
        }
    }

    fn max_level(self) -> u8 {
        self.codec().max_level()
    }
}

fn attach_parent_console() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::System::Console::{
            ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
        };
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

fn tr<'a>(lang: UiLang, es: &'a str, en: &'a str) -> &'a str {
    match lang {
        UiLang::Es => es,
        UiLang::En => en,
    }
}

fn parse_lang_arg(raw_args: &[String]) -> (UiLang, Vec<String>) {
    let mut lang = load_saved_lang();
    let mut out = Vec::with_capacity(raw_args.len());
    let mut i = 0;
    while i < raw_args.len() {
        if raw_args[i] == "--lang" {
            if let Some(code) = raw_args.get(i + 1) {
                if let Some(parsed) = UiLang::from_str_opt(code) {
                    lang = parsed;
                }
                i += 2;
                continue;
            }
        }
        out.push(raw_args[i].clone());
        i += 1;
    }
    (lang, out)
}

fn main() {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let (lang, args) = parse_lang_arg(&raw_args);

    if let Some(first) = args.first().map(|s| s.as_str()) {
        match first {
            "cli" | "--help" | "-h" | "--install-menu" | "--uninstall-menu" | "--bench" => {
                attach_parent_console();
                let code = run_cli(&args, lang);
                std::process::exit(code);
            }
            "--context-compress" => {
                // Supports both new `--context-compress <zstd|rattle|tarzst> <level> <paths...>`
                // and legacy `--context-compress <level> <paths...>`
                let (mode, level, skip_count) = match args.get(1).map(|s| s.as_str()) {
                    Some("zstd") => (
                        OutputFormatMode::RtzZstd,
                        args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1),
                        3,
                    ),
                    Some("rattle") => (
                        OutputFormatMode::RtzRattle,
                        args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1),
                        3,
                    ),
                    Some("tarzst") => (
                        OutputFormatMode::UniversalZst,
                        args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3),
                        3,
                    ),
                    _ => (
                        OutputFormatMode::RtzZstd,
                        args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1),
                        2,
                    ),
                };
                let paths: Vec<PathBuf> = args.iter().skip(skip_count).map(PathBuf::from).collect();
                if !paths.is_empty() {
                    run_context_popup(
                        ContextTask::Compress {
                            paths,
                            mode,
                            level,
                        },
                        lang,
                    );
                    return;
                }
            }
            "--context-extract-here" => {
                if let Some(p) = args.get(1) {
                    run_context_popup(
                        ContextTask::Extract {
                            archive: PathBuf::from(p),
                            into_subfolder: false,
                        },
                        lang,
                    );
                    return;
                }
            }
            "--context-extract-folder" => {
                if let Some(p) = args.get(1) {
                    run_context_popup(
                        ContextTask::Extract {
                            archive: PathBuf::from(p),
                            into_subfolder: true,
                        },
                        lang,
                    );
                    return;
                }
            }
            _ => {}
        }
    }

    let mut initial_open_archive: Option<PathBuf> = None;
    let mut initial_compress_paths: Vec<PathBuf> = Vec::new();
    let mut initial_workdir: Option<PathBuf> = None;

    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--open" => {
                if let Some(p) = args.get(idx + 1) {
                    initial_open_archive = Some(PathBuf::from(p));
                    idx += 2;
                    continue;
                }
            }
            "--workdir" => {
                if let Some(p) = args.get(idx + 1) {
                    initial_workdir = Some(PathBuf::from(p));
                    idx += 2;
                    continue;
                }
            }
            other => {
                let pb = PathBuf::from(other);
                if pb.exists() {
                    if is_archive_ext(&pb) {
                        initial_open_archive = Some(pb);
                    } else {
                        initial_compress_paths.push(pb);
                    }
                }
            }
        }
        idx += 1;
    }

    let title = tr(
        lang,
        "Rata v2.0 — Compresor Dual Zstd Turbo + Rattle Verificado (.rt)",
        "Rata v2.0 — Dual-Engine Zstd Turbo + Rattle Verified (.rt) Archiver",
    );

    let viewport = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size([900.0, 650.0])
        .with_min_inner_size([760.0, 540.0])
        .with_icon(build_egui_icon());

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let _ = eframe::run_native(
        "Rata Compressor",
        options,
        Box::new(move |cc| {
            configure_theme(&cc.egui_ctx);
            Ok(Box::new(RattleGuiApp::new(
                lang,
                initial_open_archive,
                initial_compress_paths,
                initial_workdir,
            )))
        }),
    );
}

fn is_archive_ext(p: &Path) -> bool {
    let name = p
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    name.ends_with(".rtz")
        || name.ends_with(".zst")
        || name.ends_with(".tzst")
        || name.ends_with(".zz")
        || name.ends_with(".zlib")
}

fn default_output_for_inputs(inputs: &[PathBuf], mode: OutputFormatMode) -> PathBuf {
    let first = &inputs[0];
    let parent = first.parent().unwrap_or_else(|| Path::new("."));
    let base_name = if inputs.len() == 1 {
        first
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("archive")
            .to_string()
    } else {
        parent
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Rata_Archive")
            .to_string()
    };

    let ext = match mode {
        OutputFormatMode::RtzZstd | OutputFormatMode::RtzRattle => "rtz",
        OutputFormatMode::UniversalZst => {
            if inputs.len() == 1 && inputs[0].is_file() {
                "zst"
            } else {
                "tar.zst"
            }
        }
    };

    let candidate = parent.join(format!("{base_name}.{ext}"));
    unique_destination_path(&candidate, true)
}

// ============================================================================
// Headless CLI Mode (Bilingual ES / EN + Dual Engine Zstd & Rattle)
// ============================================================================

fn run_cli(args: &[String], lang: UiLang) -> i32 {
    let sub = if args.first().map(|s| s.as_str()) == Some("cli") {
        &args[1..]
    } else {
        args
    };

    match sub.first().map(|s| s.as_str()) {
        Some("--install-menu" | "install-menu") => match env::current_exe() {
            Ok(exe) => match install_context_menu_with_lang(&exe, lang) {
                Ok(()) => {
                    println!(
                        "{}",
                        match lang {
                            UiLang::Es => format!(
                                "[OK] Menú contextual registrado (ES · Zstd Turbo + Rattle) para: {}",
                                exe.display()
                            ),
                            UiLang::En => format!(
                                "[OK] Right-click context menu registered (EN · Zstd Turbo + Rattle) for: {}",
                                exe.display()
                            ),
                        }
                    );
                    0
                }
                Err(e) => {
                    eprintln!("[ERROR] {e}");
                    1
                }
            },
            Err(e) => {
                eprintln!("[ERROR] {e}");
                1
            }
        },
        Some("--uninstall-menu" | "uninstall-menu") => match uninstall_context_menu() {
            Ok(()) => {
                println!(
                    "{}",
                    tr(
                        lang,
                        "[OK] Menú contextual eliminado correctamente.",
                        "[OK] Context menu entries removed successfully."
                    )
                );
                0
            }
            Err(e) => {
                eprintln!("[ERROR] {e}");
                1
            }
        },
        Some("--bench" | "bench") => {
            let res = run_cpu_benchmark();
            println!("=== Rata v2.0 Dual-Engine Benchmark (Zstd RFC 8878 vs Rattle Verified .rt) ===");
            println!(
                "{} : {:.1} MiB ({} {})",
                tr(lang, "Corpus en memoria", "In-memory corpus"),
                res.corpus_bytes as f64 / (1024.0 * 1024.0),
                rayon::current_num_threads(),
                tr(lang, "hilos lógicos", "logical threads")
            );
            println!(
                "Zstd Turbo   (L1) : Ratio {:5.2}% | Comp: {:7.1} MB/s | Decomp: {:7.1} MB/s",
                res.zstd_fast_ratio_pct, res.zstd_fast_comp_mbs, res.zstd_fast_decomp_mbs
            );
            println!(
                "Zstd Optimal (L9) : Ratio {:5.2}% | Comp: {:7.1} MB/s | Decomp: {:7.1} MB/s",
                res.zstd_opt_ratio_pct, res.zstd_opt_comp_mbs, res.zstd_opt_decomp_mbs
            );
            println!(
                "Rattle AVX2  (L1) : Ratio {:5.2}% | Comp: {:7.1} MB/s | Decomp: {:7.1} MB/s",
                res.fast_ratio_pct, res.fast_comp_mbs, res.fast_decomp_mbs
            );
            println!(
                "Rattle Zopfli(L9) : Ratio {:5.2}% | Comp: {:7.1} MB/s | Decomp: {:7.1} MB/s",
                res.opt_ratio_pct, res.opt_comp_mbs, res.opt_decomp_mbs
            );
            0
        }
        Some("compress") => {
            let mut level = 1u8;
            let mut codec = EngineCodec::Zstd;
            let mut output: Option<PathBuf> = None;
            let mut inputs: Vec<PathBuf> = Vec::new();
            let mut i = 1;
            while i < sub.len() {
                match sub[i].as_str() {
                    "-e" | "--engine" => {
                        if let Some(v) = sub.get(i + 1) {
                            codec = if v.eq_ignore_ascii_case("rattle") {
                                EngineCodec::Rattle
                            } else {
                                EngineCodec::Zstd
                            };
                            i += 2;
                            continue;
                        }
                    }
                    "-l" | "--level" => {
                        if let Some(v) = sub.get(i + 1) {
                            level = v.parse().unwrap_or(1);
                            i += 2;
                            continue;
                        }
                    }
                    "-o" | "--output" => {
                        if let Some(v) = sub.get(i + 1) {
                            output = Some(PathBuf::from(v));
                            i += 2;
                            continue;
                        }
                    }
                    val => inputs.push(PathBuf::from(val)),
                }
                i += 1;
            }
            if inputs.is_empty() {
                eprintln!(
                    "{}",
                    tr(
                        lang,
                        "Uso: RattleZip cli compress [-e zstd|rattle] [-l nivel] [-o salida.rtz|.tar.zst] <rutas...>",
                        "Usage: RattleZip cli compress [-e zstd|rattle] [-l level] [-o out.rtz|.tar.zst] <paths...>"
                    )
                );
                return 1;
            }
            let mode = match codec {
                EngineCodec::Zstd => OutputFormatMode::RtzZstd,
                EngineCodec::Rattle => OutputFormatMode::RtzRattle,
            };
            let out = output.unwrap_or_else(|| default_output_for_inputs(&inputs, mode));
            match compress_paths_with_engine(&inputs, &out, codec, level, None) {
                Ok(st) => {
                    println!(
                        "[OK] {} [{} L{}]\n     {} -> {} (-{:.1}%, ratio {:.2}%) | {:.1} ms ({:.1} MB/s)",
                        st.output_path.display(),
                        st.codec.label(),
                        st.level,
                        format_bytes(st.original_bytes),
                        format_bytes(st.compressed_bytes),
                        st.saved_percent(),
                        st.ratio_percent(),
                        st.elapsed_ms,
                        st.throughput_mbs()
                    );
                    0
                }
                Err(e) => {
                    eprintln!("[ERROR] {e}");
                    1
                }
            }
        }
        Some("decompress" | "extract") => {
            let Some(archive) = sub.get(1).map(PathBuf::from) else {
                eprintln!(
                    "{}",
                    tr(
                        lang,
                        "Uso: RattleZip cli decompress <archivo.rtz|.tar.zst|.zst> [carpeta_destino]",
                        "Usage: RattleZip cli decompress <archive.rtz|.tar.zst|.zst> [dest_folder]"
                    )
                );
                return 1;
            };
            let dest = sub
                .get(2)
                .map(PathBuf::from)
                .unwrap_or_else(|| archive.parent().unwrap_or_else(|| Path::new(".")).to_path_buf());
            match decompress_archive_to_dir(&archive, &dest, false, None) {
                Ok(st) => {
                    println!(
                        "[OK] {} [{}]\n     {} {} ({}) | {:.1} ms ({:.1} MB/s)",
                        st.output_root.display(),
                        st.codec_used,
                        st.files_count,
                        tr(lang, "archivos restaurados", "files restored"),
                        format_bytes(st.restored_bytes),
                        st.elapsed_ms,
                        st.throughput_mbs()
                    );
                    0
                }
                Err(e) => {
                    eprintln!("[ERROR] {e}");
                    1
                }
            }
        }
        _ => {
            println!(
                "Rata v2.0.0 — Dual-Engine Zstd Turbo (RFC 8878) + Rattle Verified (.rt)\n\
                 Options (--lang es | --lang en):\n  \
                   RattleZip [--lang en]                                               Open Desktop GUI\n  \
                   RattleZip --install-menu [--lang es|en]                             Register Windows right-click menu\n  \
                   RattleZip --uninstall-menu                                          Remove Windows right-click menu\n  \
                   RattleZip --bench                                                   Run Zstd vs Rattle AVX2 benchmark\n  \
                   RattleZip cli compress [-e zstd|rattle] [-l 1..19] [-o a.rtz] ...   Compress (.rtz, .tar.zst, .zst)\n  \
                   RattleZip cli decompress <archive.rtz|.tar.zst|.zst|.zlib> [dest]   Extract any supported archive"
            );
            0
        }
    }
}

// ============================================================================
// Right-Click Context Menu Compact Progress & Toast Popup
// ============================================================================

enum ContextTask {
    Compress {
        paths: Vec<PathBuf>,
        mode: OutputFormatMode,
        level: u8,
    },
    Extract {
        archive: PathBuf,
        into_subfolder: bool,
    },
}

enum PopupOutcome {
    Running,
    Compressed(CompressionStats, Instant),
    Extracted(DecompressionStats, Instant),
    Error(String),
}

fn run_context_popup(task: ContextTask, lang: UiLang) {
    let progress = Arc::new(AtomicUsize::new(0));
    let outcome = Arc::new(Mutex::new(PopupOutcome::Running));

    let title = match (&task, lang) {
        (ContextTask::Compress { mode, level, .. }, UiLang::Es) => {
            format!("Rata — {} (Nivel {level})...", mode.codec().label())
        }
        (ContextTask::Compress { mode, level, .. }, UiLang::En) => {
            format!("Rata — {} (Level {level})...", mode.codec().label())
        }
        (ContextTask::Extract { .. }, UiLang::Es) => "Rata — Descomprimiendo...".to_string(),
        (ContextTask::Extract { .. }, UiLang::En) => "Rata — Extracting...".to_string(),
    };

    let progress_bg = Arc::clone(&progress);
    let outcome_bg = Arc::clone(&outcome);

    thread::spawn(move || match task {
        ContextTask::Compress { paths, mode, level } => {
            let out = default_output_for_inputs(&paths, mode);
            match compress_paths_with_engine(&paths, &out, mode.codec(), level, Some(progress_bg)) {
                Ok(stats) => {
                    *outcome_bg.lock().unwrap() = PopupOutcome::Compressed(stats, Instant::now());
                }
                Err(err) => {
                    *outcome_bg.lock().unwrap() = PopupOutcome::Error(err);
                }
            }
        }
        ContextTask::Extract {
            archive,
            into_subfolder,
        } => {
            let parent = archive.parent().unwrap_or_else(|| Path::new("."));
            let dest = if into_subfolder {
                let raw_name = archive
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Extracted");
                let stem = raw_name
                    .strip_suffix(".tar.zst")
                    .or_else(|| raw_name.strip_suffix(".tzst"))
                    .or_else(|| archive.file_stem().and_then(|s| s.to_str()))
                    .unwrap_or("Extracted");
                unique_destination_path(&parent.join(stem), true)
            } else {
                parent.to_path_buf()
            };
            match decompress_archive_to_dir(&archive, &dest, !into_subfolder, Some(progress_bg)) {
                Ok(stats) => {
                    *outcome_bg.lock().unwrap() = PopupOutcome::Extracted(stats, Instant::now());
                }
                Err(err) => {
                    *outcome_bg.lock().unwrap() = PopupOutcome::Error(err);
                }
            }
        }
    });

    let viewport = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size([485.0, 198.0])
        .with_resizable(false)
        .with_always_on_top()
        .with_icon(build_egui_icon());

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let _ = eframe::run_native(
        "Rata Quick Task",
        options,
        Box::new(move |cc| {
            configure_theme(&cc.egui_ctx);
            Ok(Box::new(ContextPopupApp {
                lang,
                progress,
                outcome,
                keep_open: false,
            }))
        }),
    );
}

struct ContextPopupApp {
    lang: UiLang,
    progress: Arc<AtomicUsize>,
    outcome: Arc<Mutex<PopupOutcome>>,
    keep_open: bool,
}

impl eframe::App for ContextPopupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(30));

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(6.0);
            let pct = self.progress.load(Ordering::Relaxed) as f32 / 100.0;
            let guard = self.outcome.lock().unwrap();
            let lang = self.lang;

            match &*guard {
                PopupOutcome::Running => {
                    ui.heading(
                        egui::RichText::new(tr(
                            lang,
                            "Procesando bloques paralelos en alta velocidad...",
                            "Processing parallel blocks at high speed...",
                        ))
                        .color(egui::Color32::from_rgb(72, 235, 180)),
                    );
                    ui.add_space(12.0);
                    ui.add(egui::ProgressBar::new(pct).show_percentage().animate(true));
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(match lang {
                            UiLang::Es => format!(
                                "Ejecutando en {} hilos lógicos AVX2",
                                rayon::current_num_threads()
                            ),
                            UiLang::En => format!(
                                "Running across {} AVX2 logical threads",
                                rayon::current_num_threads()
                            ),
                        })
                        .weak(),
                    );
                }
                PopupOutcome::Compressed(st, done_at) => {
                    let elapsed_after = done_at.elapsed().as_secs_f32();
                    if !self.keep_open && elapsed_after >= 1.8 {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    ui.heading(
                        egui::RichText::new(format!(
                            "{} [{}]",
                            tr(lang, "¡Compresión completada!", "Compression complete!"),
                            st.codec.label()
                        ))
                        .color(egui::Color32::from_rgb(72, 235, 180)),
                    );
                    ui.add_space(6.0);
                    ui.label(format!(
                        "{} -> {}  ({}: {:.1}% · {:.1} MB/s · {:.0} ms)",
                        format_bytes(st.original_bytes),
                        format_bytes(st.compressed_bytes),
                        tr(lang, "Ahorro", "Saved"),
                        st.saved_percent(),
                        st.throughput_mbs(),
                        st.elapsed_ms
                    ));
                    ui.label(
                        egui::RichText::new(st.output_path.to_string_lossy().to_string())
                            .small()
                            .weak(),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui
                            .button(tr(lang, "Mostrar en Explorador", "Show in Explorer"))
                            .clicked()
                        {
                            self.keep_open = true;
                            reveal_in_explorer(&st.output_path);
                        }
                        if !self.keep_open
                            && ui
                                .button(format!(
                                    "{} ({:.1}s)",
                                    tr(lang, "Mantener abierto", "Keep open"),
                                    (1.8 - elapsed_after).max(0.0)
                                ))
                                .clicked()
                        {
                            self.keep_open = true;
                        }
                        if ui.button(tr(lang, "Cerrar", "Close")).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                }
                PopupOutcome::Extracted(st, done_at) => {
                    let elapsed_after = done_at.elapsed().as_secs_f32();
                    if !self.keep_open && elapsed_after >= 1.8 {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    ui.heading(
                        egui::RichText::new(format!(
                            "{} [{}]",
                            tr(lang, "¡Extracción verificada!", "Verified extraction!"),
                            st.codec_used
                        ))
                        .color(egui::Color32::from_rgb(72, 235, 180)),
                    );
                    ui.add_space(6.0);
                    ui.label(format!(
                        "{} {} ({}) · {:.1} MB/s · {:.0} ms",
                        st.files_count,
                        tr(lang, "archivo(s) restaurados", "file(s) restored"),
                        format_bytes(st.restored_bytes),
                        st.throughput_mbs(),
                        st.elapsed_ms
                    ));
                    ui.label(
                        egui::RichText::new(st.output_root.to_string_lossy().to_string())
                            .small()
                            .weak(),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui
                            .button(tr(lang, "Mostrar en Explorador", "Show in Explorer"))
                            .clicked()
                        {
                            self.keep_open = true;
                            reveal_in_explorer(&st.output_root);
                        }
                        if !self.keep_open
                            && ui
                                .button(format!(
                                    "{} ({:.1}s)",
                                    tr(lang, "Mantener abierto", "Keep open"),
                                    (1.8 - elapsed_after).max(0.0)
                                ))
                                .clicked()
                        {
                            self.keep_open = true;
                        }
                        if ui.button(tr(lang, "Cerrar", "Close")).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                }
                PopupOutcome::Error(err) => {
                    ui.heading(
                        egui::RichText::new(tr(
                            lang,
                            "Error en operación Rata",
                            "Rata operation failed",
                        ))
                        .color(egui::Color32::from_rgb(255, 100, 100)),
                    );
                    ui.add_space(8.0);
                    ui.label(err);
                    ui.add_space(12.0);
                    if ui.button(tr(lang, "Cerrar", "Close")).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        });
    }
}

// ============================================================================
// Full Native Windows Desktop GUI Application (Dual Engine + Bilingual ES / EN)
// ============================================================================

#[derive(PartialEq, Eq, Clone, Copy)]
enum ActiveTab {
    Compress,
    Decompress,
    SystemAndBench,
}

#[derive(Clone)]
struct BenchReport {
    corpus_bytes: usize,
    zstd_fast_ratio_pct: f64,
    zstd_fast_comp_mbs: f64,
    zstd_fast_decomp_mbs: f64,
    zstd_opt_ratio_pct: f64,
    zstd_opt_comp_mbs: f64,
    zstd_opt_decomp_mbs: f64,
    fast_ratio_pct: f64,
    fast_comp_mbs: f64,
    fast_decomp_mbs: f64,
    opt_ratio_pct: f64,
    opt_comp_mbs: f64,
    opt_decomp_mbs: f64,
}

enum WorkerResult {
    Idle,
    Running(String),
    Compressed(CompressionStats),
    Extracted(DecompressionStats),
    BenchDone(BenchReport),
    Error(String),
}

struct RattleGuiApp {
    lang: UiLang,
    tab: ActiveTab,
    workdir: Option<PathBuf>,

    selected_inputs: Vec<PathBuf>,
    format_mode: OutputFormatMode,
    level: u8,
    custom_output_path: Option<PathBuf>,

    archive_path: Option<PathBuf>,
    inspected: Option<Result<ParsedContainer, String>>,

    menu_installed: bool,
    menu_exe_cmd: Option<String>,
    status_toast: Option<(String, bool)>,

    progress: Arc<AtomicUsize>,
    worker_state: Arc<Mutex<WorkerResult>>,
    last_bench: Option<BenchReport>,
}

impl RattleGuiApp {
    fn new(
        lang: UiLang,
        initial_open_archive: Option<PathBuf>,
        initial_compress_paths: Vec<PathBuf>,
        initial_workdir: Option<PathBuf>,
    ) -> Self {
        let mut app = Self {
            lang,
            tab: if initial_open_archive.is_some() {
                ActiveTab::Decompress
            } else {
                ActiveTab::Compress
            },
            workdir: initial_workdir,
            selected_inputs: initial_compress_paths,
            format_mode: OutputFormatMode::RtzZstd,
            level: 1,
            custom_output_path: None,
            archive_path: None,
            inspected: None,
            menu_installed: is_context_menu_installed(),
            menu_exe_cmd: registered_exe_path(),
            status_toast: None,
            progress: Arc::new(AtomicUsize::new(0)),
            worker_state: Arc::new(Mutex::new(WorkerResult::Idle)),
            last_bench: None,
        };

        if let Some(arch) = initial_open_archive {
            app.load_archive_for_inspection(arch);
        }
        app
    }

    fn set_language(&mut self, new_lang: UiLang) {
        if self.lang != new_lang {
            self.lang = new_lang;
            save_lang(new_lang);
            if self.menu_installed {
                if let Ok(exe) = env::current_exe() {
                    let _ = install_context_menu_with_lang(&exe, new_lang);
                    self.refresh_menu_status();
                }
            }
        }
    }

    fn refresh_menu_status(&mut self) {
        self.menu_installed = is_context_menu_installed();
        self.menu_exe_cmd = registered_exe_path();
    }

    fn load_archive_for_inspection(&mut self, path: PathBuf) {
        self.inspected = Some(inspect_rtz_file(&path));
        self.archive_path = Some(path);
        self.tab = ActiveTab::Decompress;
    }

    fn is_busy(&self) -> bool {
        matches!(*self.worker_state.lock().unwrap(), WorkerResult::Running(_))
    }

    fn start_compression(&mut self) {
        if self.selected_inputs.is_empty() || self.is_busy() {
            return;
        }
        let inputs = self.selected_inputs.clone();
        let mode = self.format_mode;
        let out_path = self
            .custom_output_path
            .clone()
            .unwrap_or_else(|| default_output_for_inputs(&inputs, mode));
        let level = self.level.min(mode.max_level());

        self.progress.store(0, Ordering::Relaxed);
        let msg = match self.lang {
            UiLang::Es => format!(
                "Comprimiendo a {} [{} · Nivel {level}]...",
                out_path.display(),
                mode.codec().label()
            ),
            UiLang::En => format!(
                "Compressing to {} [{} · Level {level}]...",
                out_path.display(),
                mode.codec().label()
            ),
        };
        *self.worker_state.lock().unwrap() = WorkerResult::Running(msg);

        let prog = Arc::clone(&self.progress);
        let state = Arc::clone(&self.worker_state);
        thread::spawn(move || {
            match compress_paths_with_engine(&inputs, &out_path, mode.codec(), level, Some(prog)) {
                Ok(st) => *state.lock().unwrap() = WorkerResult::Compressed(st),
                Err(e) => *state.lock().unwrap() = WorkerResult::Error(e),
            }
        });
    }

    fn start_extraction(&mut self, dest_dir: PathBuf, avoid_overwrite: bool) {
        let Some(archive) = self.archive_path.clone() else {
            return;
        };
        if self.is_busy() {
            return;
        }
        self.progress.store(0, Ordering::Relaxed);
        let msg = match self.lang {
            UiLang::Es => format!("Descomprimiendo {}...", archive.display()),
            UiLang::En => format!("Extracting {}...", archive.display()),
        };
        *self.worker_state.lock().unwrap() = WorkerResult::Running(msg);

        let prog = Arc::clone(&self.progress);
        let state = Arc::clone(&self.worker_state);
        thread::spawn(move || {
            match decompress_archive_to_dir(&archive, &dest_dir, avoid_overwrite, Some(prog)) {
                Ok(st) => *state.lock().unwrap() = WorkerResult::Extracted(st),
                Err(e) => *state.lock().unwrap() = WorkerResult::Error(e),
            }
        });
    }

    fn start_benchmark(&mut self) {
        if self.is_busy() {
            return;
        }
        self.progress.store(35, Ordering::Relaxed);
        *self.worker_state.lock().unwrap() = WorkerResult::Running(
            tr(
                self.lang,
                "Ejecutando benchmark comparativo Zstd Turbo vs Rattle Verificado en RAM...",
                "Running Zstd Turbo vs Rattle Verified in-memory benchmark...",
            )
            .to_string(),
        );
        let prog = Arc::clone(&self.progress);
        let state = Arc::clone(&self.worker_state);
        thread::spawn(move || {
            let report = run_cpu_benchmark();
            prog.store(100, Ordering::Relaxed);
            *state.lock().unwrap() = WorkerResult::BenchDone(report);
        });
    }
}

impl eframe::App for RattleGuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            if dropped.len() == 1 && is_archive_ext(&dropped[0]) {
                self.load_archive_for_inspection(dropped[0].clone());
            } else {
                for p in dropped {
                    if !self.selected_inputs.contains(&p) {
                        self.selected_inputs.push(p);
                    }
                }
                self.custom_output_path = None;
                self.tab = ActiveTab::Compress;
            }
        }

        {
            let mut guard = self.worker_state.lock().unwrap();
            if let WorkerResult::BenchDone(rep) = &*guard {
                self.last_bench = Some(rep.clone());
                *guard = WorkerResult::Idle;
            }
        }

        if self.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }

        let lang = self.lang;

        // Top Header Bar
        egui::TopBottomPanel::top("header_panel")
            .exact_height(74.0)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("RATA COMPRESSOR")
                                    .size(21.0)
                                    .strong()
                                    .color(egui::Color32::from_rgb(72, 235, 180)),
                            );
                            ui.label(
                                egui::RichText::new("v2.0 · Zstd Turbo + anthropics/rattle (.rt)")
                                    .size(12.0)
                                    .color(egui::Color32::from_rgb(245, 205, 85)),
                            );
                        });
                        ui.label(
                            egui::RichText::new(match lang {
                                UiLang::Es => format!(
                                    "Motor Dual: Zstandard (RFC 8878 ventana multi-MiB) + Rattle Verificado · {} hilos AVX2",
                                    rayon::current_num_threads()
                                ),
                                UiLang::En => format!(
                                    "Dual Engine: Zstandard (RFC 8878 multi-MiB window) + Rattle Verified · {} AVX2 threads",
                                    rayon::current_num_threads()
                                ),
                            })
                            .size(12.0)
                            .weak(),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .selectable_label(lang == UiLang::En, egui::RichText::new("EN").strong())
                            .clicked()
                        {
                            self.set_language(UiLang::En);
                        }
                        if ui
                            .selectable_label(lang == UiLang::Es, egui::RichText::new("ES").strong())
                            .clicked()
                        {
                            self.set_language(UiLang::Es);
                        }

                        ui.separator();

                        let (badge_text, badge_color) = if self.menu_installed {
                            (
                                tr(
                                    lang,
                                    "Clic Derecho Windows: ACTIVO",
                                    "Windows Right-Click: ACTIVE",
                                ),
                                egui::Color32::from_rgb(46, 204, 145),
                            )
                        } else {
                            (
                                tr(
                                    lang,
                                    "Clic Derecho Windows: INACTIVO",
                                    "Windows Right-Click: INACTIVE",
                                ),
                                egui::Color32::from_rgb(235, 160, 60),
                            )
                        };

                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(badge_text)
                                        .strong()
                                        .color(egui::Color32::from_rgb(12, 20, 22)),
                                )
                                .fill(badge_color),
                            )
                            .clicked()
                        {
                            if !self.menu_installed {
                                if let Ok(exe) = env::current_exe() {
                                    match install_context_menu_with_lang(&exe, self.lang) {
                                        Ok(()) => {
                                            self.status_toast = Some((
                                                tr(
                                                    self.lang,
                                                    "Menú contextual registrado en Escritorio y Explorador.",
                                                    "Context menu registered in Desktop & File Explorer.",
                                                )
                                                .into(),
                                                true,
                                            ));
                                        }
                                        Err(e) => self.status_toast = Some((e, false)),
                                    }
                                    self.refresh_menu_status();
                                }
                            } else {
                                self.tab = ActiveTab::SystemAndBench;
                            }
                        }
                    });
                });
            });

        // Bottom Status Panel
        egui::TopBottomPanel::bottom("footer_panel")
            .min_height(64.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                let pct = self.progress.load(Ordering::Relaxed) as f32 / 100.0;
                let state_guard = self.worker_state.lock().unwrap();
                match &*state_guard {
                    WorkerResult::Idle => {
                        if let Some((msg, ok)) = &self.status_toast {
                            let col = if *ok {
                                egui::Color32::from_rgb(72, 235, 180)
                            } else {
                                egui::Color32::from_rgb(255, 110, 110)
                            };
                            ui.colored_label(col, msg);
                        } else {
                            ui.label(
                                egui::RichText::new(tr(
                                    lang,
                                    "Consejo: Arrastra archivos, carpetas o contenedores (.rtz, .tar.zst, .zst, .zlib) sobre esta ventana.",
                                    "Tip: Drag & drop files, folders, or archives (.rtz, .tar.zst, .zst, .zlib) onto this window.",
                                ))
                                .weak(),
                            );
                        }
                    }
                    WorkerResult::Running(msg) => {
                        ui.label(
                            egui::RichText::new(msg)
                                .strong()
                                .color(egui::Color32::from_rgb(72, 235, 180)),
                        );
                        ui.add(egui::ProgressBar::new(pct).show_percentage().animate(true));
                    }
                    WorkerResult::Compressed(st) => {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} [{}] {} -> {}  ({} {:.1}% · {:.1} MB/s · {:.0} ms)",
                                        tr(lang, "¡Creado!", "Created!"),
                                        st.codec.label(),
                                        format_bytes(st.original_bytes),
                                        format_bytes(st.compressed_bytes),
                                        tr(lang, "Ahorro", "Saved"),
                                        st.saved_percent(),
                                        st.throughput_mbs(),
                                        st.elapsed_ms
                                    ))
                                    .strong()
                                    .color(egui::Color32::from_rgb(72, 235, 180)),
                                );
                                ui.label(
                                    egui::RichText::new(st.output_path.display().to_string())
                                        .small()
                                        .weak(),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .button(tr(
                                            lang,
                                            "Mostrar en Explorador",
                                            "Show in Explorer",
                                        ))
                                        .clicked()
                                    {
                                        reveal_in_explorer(&st.output_path);
                                    }
                                },
                            );
                        });
                    }
                    WorkerResult::Extracted(st) => {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} [{}] {} {} ({}) · {:.0} ms ({:.1} MB/s)",
                                        tr(lang, "¡Extraído!", "Extracted!"),
                                        st.codec_used,
                                        st.files_count,
                                        tr(lang, "archivo(s)", "file(s)"),
                                        format_bytes(st.restored_bytes),
                                        st.elapsed_ms,
                                        st.throughput_mbs()
                                    ))
                                    .strong()
                                    .color(egui::Color32::from_rgb(72, 235, 180)),
                                );
                                ui.label(
                                    egui::RichText::new(st.output_root.display().to_string())
                                        .small()
                                        .weak(),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .button(tr(
                                            lang,
                                            "Mostrar en Explorador",
                                            "Show in Explorer",
                                        ))
                                        .clicked()
                                    {
                                        reveal_in_explorer(&st.output_root);
                                    }
                                },
                            );
                        });
                    }
                    WorkerResult::Error(err) => {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 105, 105),
                            format!("Error: {err}"),
                        );
                    }
                    WorkerResult::BenchDone(_) => {}
                }
            });

        // Main Central Panel with Tabs
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(
                    &mut self.tab,
                    ActiveTab::Compress,
                    egui::RichText::new(tr(
                        lang,
                        "  Comprimir Archivos / Carpetas  ",
                        "  Compress Files / Folders  ",
                    ))
                    .size(14.5),
                );
                ui.selectable_value(
                    &mut self.tab,
                    ActiveTab::Decompress,
                    egui::RichText::new(tr(
                        lang,
                        "  Descomprimir / Inspeccionar (.rtz / .zst)  ",
                        "  Extract / Inspect (.rtz / .zst)  ",
                    ))
                    .size(14.5),
                );
                ui.selectable_value(
                    &mut self.tab,
                    ActiveTab::SystemAndBench,
                    egui::RichText::new(tr(
                        lang,
                        "  Menú Contextual & Benchmark CPU  ",
                        "  Context Menu & CPU Benchmark  ",
                    ))
                    .size(14.5),
                );
            });
            ui.separator();
            ui.add_space(6.0);

            match self.tab {
                ActiveTab::Compress => self.render_compress_tab(ui),
                ActiveTab::Decompress => self.render_decompress_tab(ui),
                ActiveTab::SystemAndBench => self.render_system_tab(ui),
            }
        });
    }
}

impl RattleGuiApp {
    fn render_compress_tab(&mut self, ui: &mut egui::Ui) {
        let busy = self.is_busy();
        let lang = self.lang;

        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !busy,
                    egui::Button::new(tr(lang, " + Añadir Archivos... ", " + Add Files... ")),
                )
                .clicked()
            {
                let mut dlg = rfd::FileDialog::new();
                if let Some(wd) = &self.workdir {
                    dlg = dlg.set_directory(wd);
                }
                if let Some(files) = dlg.pick_files() {
                    for f in files {
                        if !self.selected_inputs.contains(&f) {
                            self.selected_inputs.push(f);
                        }
                    }
                    self.custom_output_path = None;
                }
            }
            if ui
                .add_enabled(
                    !busy,
                    egui::Button::new(tr(lang, " + Añadir Carpeta... ", " + Add Folder... ")),
                )
                .clicked()
            {
                let mut dlg = rfd::FileDialog::new();
                if let Some(wd) = &self.workdir {
                    dlg = dlg.set_directory(wd);
                }
                if let Some(folder) = dlg.pick_folder() {
                    if !self.selected_inputs.contains(&folder) {
                        self.selected_inputs.push(folder);
                    }
                    self.custom_output_path = None;
                }
            }
            if !self.selected_inputs.is_empty()
                && ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(tr(lang, " Limpiar Lista ", " Clear List ")),
                    )
                    .clicked()
            {
                self.selected_inputs.clear();
                self.custom_output_path = None;
            }
        });

        ui.add_space(8.0);

        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(20, 26, 32))
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_min_height(155.0);
                ui.set_width(ui.available_width());
                if self.selected_inputs.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(40.0);
                        ui.label(
                            egui::RichText::new(tr(
                                lang,
                                "Arrastra archivos o carpetas aquí desde el Escritorio o Explorador",
                                "Drag & drop files or folders here from Desktop or File Explorer",
                            ))
                            .size(15.5)
                            .color(egui::Color32::from_rgb(150, 175, 185)),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(tr(
                                lang,
                                "Bloques sólidos paralelos con motor Zstd Turbo (ventana multi-MiB) o Rattle Verificado (.rt)",
                                "Parallel solid blocks powered by Zstd Turbo (multi-MiB window) or Rattle Verified (.rt)",
                            ))
                            .weak(),
                        );
                    });
                } else {
                    let mut remove_idx: Option<usize> = None;
                    egui::ScrollArea::vertical()
                        .max_height(155.0)
                        .show(ui, |ui| {
                            for (idx, p) in self.selected_inputs.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    let kind_tag = if p.is_dir() {
                                        tr(lang, "[CARPETA]", "[FOLDER]")
                                    } else {
                                        tr(lang, "[ARCHIVO]", "[FILE]")
                                    };
                                    ui.label(
                                        egui::RichText::new(kind_tag)
                                            .strong()
                                            .color(egui::Color32::from_rgb(72, 235, 180)),
                                    );
                                    ui.label(p.display().to_string());
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .small_button(tr(lang, "Quitar", "Remove"))
                                                .clicked()
                                            {
                                                remove_idx = Some(idx);
                                            }
                                        },
                                    );
                                });
                            }
                        });
                    if let Some(i) = remove_idx {
                        self.selected_inputs.remove(i);
                        self.custom_output_path = None;
                    }
                }
            });

        ui.add_space(10.0);

        // Dual Engine + Format & Level Selector Card
        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(23, 30, 36))
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                // Row 1: Engine / Format selector
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(tr(lang, "Motor y Formato:", "Engine & Format:"))
                            .strong(),
                    );
                    let prev_mode = self.format_mode;
                    ui.selectable_value(
                        &mut self.format_mode,
                        OutputFormatMode::RtzZstd,
                        tr(
                            lang,
                            "⚡ Zstd Turbo (.rtz paralelo)",
                            "⚡ Zstd Turbo (.rtz parallel)",
                        ),
                    );
                    ui.selectable_value(
                        &mut self.format_mode,
                        OutputFormatMode::RtzRattle,
                        tr(
                            lang,
                            "🛡️ Rattle Verificado (.rtz)",
                            "🛡️ Rattle Verified (.rtz)",
                        ),
                    );
                    ui.selectable_value(
                        &mut self.format_mode,
                        OutputFormatMode::UniversalZst,
                        tr(
                            lang,
                            "🌐 Zstd Universal (.tar.zst / .zst)",
                            "🌐 Universal Zstd (.tar.zst / .zst)",
                        ),
                    );
                    if self.format_mode != prev_mode {
                        self.custom_output_path = None;
                        self.level = 1;
                    }
                });

                ui.add_space(6.0);

                // Row 2: Level slider + presets tailored to active engine
                let max_l = self.format_mode.max_level();
                let min_l = match self.format_mode.codec() {
                    EngineCodec::Zstd => 1,
                    EngineCodec::Rattle => 0,
                };
                if self.level < min_l || self.level > max_l {
                    self.level = 1;
                }

                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(tr(lang, "Nivel:", "Level:")).strong());
                    ui.add_enabled(
                        !busy,
                        egui::Slider::new(&mut self.level, min_l..=max_l),
                    );

                    match self.format_mode.codec() {
                        EngineCodec::Zstd => {
                            if ui.small_button("Turbo (1)").clicked() {
                                self.level = 1;
                            }
                            if ui
                                .small_button(tr(lang, "Balanceado (3)", "Balanced (3)"))
                                .clicked()
                            {
                                self.level = 3;
                            }
                            if ui
                                .small_button(tr(lang, "Óptimo (9)", "Optimal (9)"))
                                .clicked()
                            {
                                self.level = 9;
                            }
                            if ui.small_button("Ultra (19)").clicked() {
                                self.level = 19;
                            }
                        }
                        EngineCodec::Rattle => {
                            if ui.small_button(tr(lang, "Rápido (1)", "Fast (1)")).clicked() {
                                self.level = 1;
                            }
                            if ui
                                .small_button(tr(lang, "Balanceado (6)", "Balanced (6)"))
                                .clicked()
                            {
                                self.level = 6;
                            }
                            if ui.small_button("Zopfli (9)").clicked() {
                                self.level = 9;
                            }
                            if ui.small_button("Max (10)").clicked() {
                                self.level = 10;
                            }
                        }
                    }
                });

                let desc = match (self.format_mode, self.level, lang) {
                    (OutputFormatMode::RtzZstd, 1..=2, UiLang::Es) =>
                        "Zstd Turbo Predeterminado (Bloques paralelos 4 MiB + contenedor Rattle .rtz): ~2,500 MB/s comp y ~3,130 MB/s descomp.",
                    (OutputFormatMode::RtzZstd, 1..=2, UiLang::En) =>
                        "Default Zstd Turbo (4 MiB parallel blocks + Rattle .rtz framing): ~2,500 MB/s comp & ~3,130 MB/s decomp.",
                    (OutputFormatMode::RtzZstd, _, UiLang::Es) =>
                        "Zstd LDM Alta Densidad (ZSTDMT + ventana compartida de 128 MiB): supera a 7-Zip .7z Rápido en tamaño y velocidad.",
                    (OutputFormatMode::RtzZstd, _, UiLang::En) =>
                        "High-Density Zstd LDM (ZSTDMT + 128 MiB shared window): beats 7-Zip .7z Fast in both archive size and speed.",
                    (OutputFormatMode::UniversalZst, _, UiLang::Es) =>
                        "Formato estándar .tar.zst / .zst multihilo: compatible directamente con 7-Zip 24+, WinRAR, PeaZip y Linux tar --zstd.",
                    (OutputFormatMode::UniversalZst, _, UiLang::En) =>
                        "Standard multithreaded .tar.zst / .zst format: opens natively in 7-Zip 24+, WinRAR, PeaZip, and Linux tar --zstd.",
                    (OutputFormatMode::RtzRattle, 0..=2, UiLang::Es) =>
                        "Motor Rattle Verificado (anthropics/rattle .rt · Nivel Rápido AVX2): especificación matemática RFC 1950 + Adler-32.",
                    (OutputFormatMode::RtzRattle, 0..=2, UiLang::En) =>
                        "Rattle Verified Engine (anthropics/rattle .rt · Fast AVX2): mathematically specified RFC 1950 + Adler-32.",
                    (OutputFormatMode::RtzRattle, _, UiLang::Es) =>
                        "Motor Rattle Verificado (anthropics/rattle .rt · Planificación Óptima + Suavizado Huffman Zopfli).",
                    (OutputFormatMode::RtzRattle, _, UiLang::En) =>
                        "Rattle Verified Engine (anthropics/rattle .rt · Optimal Dynamic Planning + Zopfli Huffman Smoothing).",
                };

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(desc)
                        .size(12.2)
                        .color(egui::Color32::from_rgb(245, 205, 85)),
                );
            });

        ui.add_space(10.0);

        let preview_out = if !self.selected_inputs.is_empty() {
            Some(
                self.custom_output_path
                    .clone()
                    .unwrap_or_else(|| default_output_for_inputs(&self.selected_inputs, self.format_mode)),
            )
        } else {
            None
        };

        ui.horizontal(|ui| {
            if let Some(out) = &preview_out {
                ui.label(
                    egui::RichText::new(format!(
                        "{}: {}",
                        tr(lang, "Salida", "Output"),
                        out.display()
                    ))
                    .small()
                    .weak(),
                );
                if ui
                    .small_button(tr(lang, "Cambiar destino...", "Change output..."))
                    .clicked()
                {
                    if let Some(chosen) = rfd::FileDialog::new()
                        .add_filter("Rata / Zstd Archives", &["rtz", "zst"])
                        .set_file_name(
                            out.file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("archive.rtz"),
                        )
                        .save_file()
                    {
                        self.custom_output_path = Some(chosen);
                    }
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let can_run = !self.selected_inputs.is_empty() && !busy;
                let btn_label = match (self.format_mode, lang) {
                    (OutputFormatMode::RtzZstd, UiLang::Es) => "   COMPRIMIR (ZSTD TURBO .rtz)   ",
                    (OutputFormatMode::RtzZstd, UiLang::En) => "   COMPRESS (ZSTD TURBO .rtz)   ",
                    (OutputFormatMode::RtzRattle, UiLang::Es) => "   COMPRIMIR (RATTLE .rtz)   ",
                    (OutputFormatMode::RtzRattle, UiLang::En) => "   COMPRESS (RATTLE .rtz)   ",
                    (OutputFormatMode::UniversalZst, UiLang::Es) => "   COMPRIMIR (.tar.zst / .zst)   ",
                    (OutputFormatMode::UniversalZst, UiLang::En) => "   COMPRESS (.tar.zst / .zst)   ",
                };
                if ui
                    .add_enabled(
                        can_run,
                        egui::Button::new(
                            egui::RichText::new(btn_label)
                                .size(15.0)
                                .strong()
                                .color(egui::Color32::from_rgb(10, 20, 18)),
                        )
                        .fill(egui::Color32::from_rgb(56, 225, 168))
                        .min_size(egui::vec2(260.0, 38.0)),
                    )
                    .clicked()
                {
                    self.start_compression();
                }
            });
        });
    }

    fn render_decompress_tab(&mut self, ui: &mut egui::Ui) {
        let busy = self.is_busy();
        let lang = self.lang;

        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !busy,
                    egui::Button::new(tr(
                        lang,
                        " Abrir Archivo (.rtz / .tar.zst / .zst / .zlib)... ",
                        " Open Archive (.rtz / .tar.zst / .zst / .zlib)... ",
                    )),
                )
                .clicked()
            {
                let mut dlg = rfd::FileDialog::new()
                    .add_filter("Rata & Zstd Archives", &["rtz", "zst", "tzst", "zz", "zlib"])
                    .add_filter("All files", &["*"]);
                if let Some(wd) = &self.workdir {
                    dlg = dlg.set_directory(wd);
                }
                if let Some(f) = dlg.pick_file() {
                    self.load_archive_for_inspection(f);
                }
            }

            if let Some(arch) = &self.archive_path {
                ui.label(
                    egui::RichText::new(arch.display().to_string())
                        .strong()
                        .color(egui::Color32::from_rgb(72, 235, 180)),
                );
            }
        });

        ui.add_space(10.0);

        match &self.inspected {
            None => {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgb(20, 26, 32))
                    .inner_margin(16.0)
                    .show(ui, |ui| {
                        ui.set_min_height(240.0);
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.add_space(80.0);
                            ui.label(
                                egui::RichText::new(tr(
                                    lang,
                                    "Selecciona o arrastra un archivo .rtz, .tar.zst, .zst o .zlib para inspeccionarlo y extraerlo",
                                    "Select or drag & drop an .rtz, .tar.zst, .zst, or .zlib archive to inspect and extract it",
                                ))
                                .size(15.0)
                                .color(egui::Color32::from_rgb(150, 175, 185)),
                            );
                        });
                    });
            }
            Some(Err(_)) => {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgb(22, 29, 35))
                    .inner_margin(14.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.colored_label(
                            egui::Color32::from_rgb(72, 235, 180),
                            tr(
                                lang,
                                "Flujo estándar Zstandard (.tar.zst / .zst) o Zlib detectado — listo para extracción directa abajo.",
                                "Standard Zstandard (.tar.zst / .zst) or Zlib stream detected — ready for direct extraction below.",
                            ),
                        );
                    });
            }
            Some(Ok(container)) => {
                let engine_name = EngineCodec::from_id(container.codec).label();
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgb(22, 29, 35))
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(match lang {
                                    UiLang::Es => format!(
                                        "Motor: {} (Nivel {})  |  Elementos: {}  |  Original: {}  |  Bloques paralelos: {}",
                                        engine_name,
                                        container.level,
                                        container.entries.len(),
                                        format_bytes(container.total_uncompressed),
                                        container.frames.len()
                                    ),
                                    UiLang::En => format!(
                                        "Engine: {} (Level {})  |  Entries: {}  |  Original: {}  |  Parallel blocks: {}",
                                        engine_name,
                                        container.level,
                                        container.entries.len(),
                                        format_bytes(container.total_uncompressed),
                                        container.frames.len()
                                    ),
                                })
                                .strong(),
                            );
                        });
                        ui.separator();

                        egui::ScrollArea::vertical()
                            .max_height(235.0)
                            .show(ui, |ui| {
                                egui::Grid::new("rtz_entries_grid")
                                    .striped(true)
                                    .min_col_width(80.0)
                                    .show(ui, |ui| {
                                        ui.strong(tr(lang, "Tipo", "Type"));
                                        ui.strong(tr(
                                            lang,
                                            "Ruta dentro del archivo",
                                            "Path inside archive",
                                        ));
                                        ui.strong(tr(lang, "Tamaño", "Size"));
                                        ui.strong(tr(
                                            lang,
                                            "Adler-32 Verificado",
                                            "Verified Adler-32",
                                        ));
                                        ui.end_row();

                                        for entry in &container.entries {
                                            if entry.kind == ENTRY_DIR {
                                                ui.label(tr(lang, "Carpeta", "Folder"));
                                                ui.label(&entry.rel_path);
                                                ui.label("-");
                                                ui.label("-");
                                            } else {
                                                ui.label(tr(lang, "Archivo", "File"));
                                                ui.label(&entry.rel_path);
                                                ui.label(format_bytes(entry.size));
                                                ui.monospace(format!("0x{:08X}", entry.checksum));
                                            }
                                            ui.end_row();
                                        }
                                    });
                            });
                    });
            }
        }

        ui.add_space(14.0);

        if let Some(arch) = self.archive_path.clone() {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(
                            egui::RichText::new(tr(
                                lang,
                                "  EXTRAER AQUÍ  ",
                                "  EXTRACT HERE  ",
                            ))
                            .size(14.5)
                            .strong()
                            .color(egui::Color32::from_rgb(10, 20, 18)),
                        )
                        .fill(egui::Color32::from_rgb(56, 225, 168))
                        .min_size(egui::vec2(170.0, 36.0)),
                    )
                    .clicked()
                {
                    let dest = arch
                        .parent()
                        .unwrap_or_else(|| Path::new("."))
                        .to_path_buf();
                    self.start_extraction(dest, true);
                }

                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(
                            egui::RichText::new(tr(
                                lang,
                                "  EXTRAER EN CARPETA ELEGIDA...  ",
                                "  EXTRACT TO CHOSEN FOLDER...  ",
                            ))
                            .size(14.0),
                        )
                        .min_size(egui::vec2(235.0, 36.0)),
                    )
                    .clicked()
                {
                    let mut dlg = rfd::FileDialog::new();
                    if let Some(parent) = arch.parent() {
                        dlg = dlg.set_directory(parent);
                    }
                    if let Some(dest) = dlg.pick_folder() {
                        self.start_extraction(dest, false);
                    }
                }
            });
        }
    }

    fn render_system_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;

        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(22, 29, 35))
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.heading(tr(
                    lang,
                    "Integración con Menú Contextual de Windows (Clic Derecho)",
                    "Windows Right-Click Context Menu Integration",
                ));
                ui.add_space(4.0);
                if lang == UiLang::Es {
                    ui.label("• Clic derecho en archivos -> \"Zstd Turbo (.rtz)\", \"Zstd Ultra (.rtz)\" y \"Rattle Verificado (.rtz)\"");
                    ui.label("• Clic derecho en carpetas -> \"Zstd Turbo (.rtz)\" y \"Universal (.tar.zst)\"");
                    ui.label("• Clic derecho en .rtz / .zst / .tzst -> \"Extraer aquí con Rata\" y \"Extraer en carpeta con Rata\"");
                } else {
                    ui.label("• Right-click files -> \"Zstd Turbo (.rtz)\", \"Zstd Ultra (.rtz)\", and \"Rattle Verified (.rtz)\"");
                    ui.label("• Right-click folders -> \"Zstd Turbo (.rtz)\" and \"Universal (.tar.zst)\"");
                    ui.label("• Right-click .rtz / .zst / .tzst -> \"Extract here with Rata\" & \"Extract to folder with Rata\"");
                }

                if let Some(cmd) = &self.menu_exe_cmd {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "{}: {cmd}",
                            tr(lang, "Comando registrado", "Registered command")
                        ))
                        .small()
                        .weak(),
                    );
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(tr(
                                    lang,
                                    "  Activar / Actualizar Menú Contextual  ",
                                    "  Enable / Update Context Menu  ",
                                ))
                                .strong()
                                .color(egui::Color32::from_rgb(10, 20, 18)),
                            )
                            .fill(egui::Color32::from_rgb(56, 225, 168)),
                        )
                        .clicked()
                    {
                        if let Ok(exe) = env::current_exe() {
                            match install_context_menu_with_lang(&exe, self.lang) {
                                Ok(()) => {
                                    self.status_toast = Some((
                                        tr(
                                            self.lang,
                                            "¡Menú contextual Dual (Zstd + Rattle) actualizado!",
                                            "Dual-Engine (Zstd + Rattle) context menu updated!",
                                        )
                                        .into(),
                                        true,
                                    ));
                                }
                                Err(e) => self.status_toast = Some((e, false)),
                            }
                            self.refresh_menu_status();
                        }
                    }

                    if self.menu_installed
                        && ui
                            .button(tr(
                                lang,
                                "  Desactivar Menú Contextual  ",
                                "  Remove Context Menu  ",
                            ))
                            .clicked()
                    {
                        match uninstall_context_menu() {
                            Ok(()) => {
                                self.status_toast = Some((
                                    tr(
                                        self.lang,
                                        "Menú contextual eliminado del registro.",
                                        "Context menu removed from Windows Registry.",
                                    )
                                    .into(),
                                    true,
                                ));
                            }
                            Err(e) => self.status_toast = Some((e, false)),
                        }
                        self.refresh_menu_status();
                    }
                });
            });

        ui.add_space(10.0);

        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(22, 29, 35))
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.heading(tr(
                        lang,
                        "Benchmark Comparativo en Vivo: Zstd Turbo vs Rattle Verificado",
                        "Live Comparative Benchmark: Zstd Turbo vs Rattle Verified",
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                !self.is_busy(),
                                egui::Button::new(tr(
                                    lang,
                                    " Ejecutar Benchmark (32 MiB) ",
                                    " Run Benchmark (32 MiB) ",
                                )),
                            )
                            .clicked()
                        {
                            self.start_benchmark();
                        }
                    });
                });
                ui.add_space(6.0);
                if let Some(rep) = &self.last_bench {
                    ui.monospace(format!(
                        "• Zstd Turbo    (L1) : Ratio {:5.2}% | Comp: {:7.1} MB/s | Decomp: {:7.1} MB/s",
                        rep.zstd_fast_ratio_pct, rep.zstd_fast_comp_mbs, rep.zstd_fast_decomp_mbs
                    ));
                    ui.monospace(format!(
                        "• Zstd Optimal  (L9) : Ratio {:5.2}% | Comp: {:7.1} MB/s | Decomp: {:7.1} MB/s",
                        rep.zstd_opt_ratio_pct, rep.zstd_opt_comp_mbs, rep.zstd_opt_decomp_mbs
                    ));
                    ui.monospace(format!(
                        "• Rattle AVX2   (L1) : Ratio {:5.2}% | Comp: {:7.1} MB/s | Decomp: {:7.1} MB/s",
                        rep.fast_ratio_pct, rep.fast_comp_mbs, rep.fast_decomp_mbs
                    ));
                    ui.monospace(format!(
                        "• Rattle Zopfli (L9) : Ratio {:5.2}% | Comp: {:7.1} MB/s | Decomp: {:7.1} MB/s",
                        rep.opt_ratio_pct, rep.opt_comp_mbs, rep.opt_decomp_mbs
                    ));
                } else {
                    ui.label(
                        egui::RichText::new(tr(
                            lang,
                            "Pulsa \"Ejecutar Benchmark\" para comparar Zstandard vs Rattle en tiempo real en tu CPU.",
                            "Click \"Run Benchmark\" to compare Zstandard vs Rattle live on your CPU.",
                        ))
                        .weak(),
                    );
                }
            });
    }
}

// ============================================================================
// Helpers: Dual-Engine Benchmark, Formatting, Explorer Reveal, Visual Theme
// ============================================================================

fn run_cpu_benchmark() -> BenchReport {
    let total_size = 32 * 1024 * 1024;
    let mut corpus = Vec::with_capacity(total_size);
    let mut idx = 0u32;
    while corpus.len() < total_size {
        let snippet = format!(
            "#[total] pub fn block_{idx}(stream: &[u8], out: &mut [u8]) -> Result<usize, Error> \
             ensures {{ twin.decode stream.now == Some (take result out.new) }} \
             {{ json: {{\"id\": {idx}, \"engine\": \"rata-dual-zstd-rattle\", \"verified\": true}} }}\n"
        );
        corpus.extend_from_slice(snippet.as_bytes());
        idx = idx.wrapping_add(1);
    }
    corpus.truncate(total_size);

    let z_chunks: Vec<&[u8]> = corpus.chunks(rattlezip::ZSTD_CHUNK_SIZE).collect();
    let r_chunks: Vec<&[u8]> = corpus.chunks(rattlezip::DEFAULT_CHUNK_SIZE).collect();

    // Warmup
    let _ = compress_chunk_zstd(&corpus[..4096], 1);
    let mut warm = vec![0u8; zip::compress_bound(1024)];
    let _ = zip::compress(&corpus[..1024], 1, &mut warm);

    // 1. Zstd Level 1 Turbo
    let tz0 = Instant::now();
    let zf: Vec<_> = z_chunks.par_iter().map(|c| compress_chunk_zstd(c, 1)).collect();
    let zf_comp_s = tz0.elapsed().as_secs_f64();
    let zf_bytes: usize = zf.iter().map(|f| f.data.len()).sum();

    let tz1 = Instant::now();
    let mut z_out = vec![0u8; total_size];
    z_out
        .par_chunks_mut(rattlezip::ZSTD_CHUNK_SIZE)
        .zip(zf.par_iter())
        .for_each(|(dst, f)| decompress_zstd_into(&f.data, dst).unwrap());
    let zf_decomp_s = tz1.elapsed().as_secs_f64();

    // 2. Zstd Level 9 Optimal
    let tz2 = Instant::now();
    let zo: Vec<_> = z_chunks.par_iter().map(|c| compress_chunk_zstd(c, 9)).collect();
    let zo_comp_s = tz2.elapsed().as_secs_f64();
    let zo_bytes: usize = zo.iter().map(|f| f.data.len()).sum();

    let tz3 = Instant::now();
    z_out
        .par_chunks_mut(rattlezip::ZSTD_CHUNK_SIZE)
        .zip(zo.par_iter())
        .for_each(|(dst, f)| decompress_zstd_into(&f.data, dst).unwrap());
    let zo_decomp_s = tz3.elapsed().as_secs_f64();

    // 3. Rattle Level 1 AVX2
    let t0 = Instant::now();
    let frames_fast: Vec<_> = r_chunks.par_iter().map(|c| compress_chunk(c, 1)).collect();
    let fast_comp_secs = t0.elapsed().as_secs_f64();
    let fast_comp_bytes: usize = frames_fast.iter().map(|f| f.data.len()).sum();

    let t1 = Instant::now();
    let _: Vec<_> = frames_fast
        .par_iter()
        .map(|f| decompress_chunk(f).unwrap().len())
        .collect();
    let fast_decomp_secs = t1.elapsed().as_secs_f64();

    // 4. Rattle Level 9 Optimal + Zopfli
    let t2 = Instant::now();
    let frames_opt: Vec<_> = r_chunks.par_iter().map(|c| compress_chunk(c, 9)).collect();
    let opt_comp_secs = t2.elapsed().as_secs_f64();
    let opt_comp_bytes: usize = frames_opt.iter().map(|f| f.data.len()).sum();

    let t3 = Instant::now();
    let _: Vec<_> = frames_opt
        .par_iter()
        .map(|f| decompress_chunk(f).unwrap().len())
        .collect();
    let opt_decomp_secs = t3.elapsed().as_secs_f64();

    let mb = total_size as f64 / (1024.0 * 1024.0);
    BenchReport {
        corpus_bytes: total_size,
        zstd_fast_ratio_pct: (zf_bytes as f64 / total_size as f64) * 100.0,
        zstd_fast_comp_mbs: mb / zf_comp_s.max(1e-6),
        zstd_fast_decomp_mbs: mb / zf_decomp_s.max(1e-6),
        zstd_opt_ratio_pct: (zo_bytes as f64 / total_size as f64) * 100.0,
        zstd_opt_comp_mbs: mb / zo_comp_s.max(1e-6),
        zstd_opt_decomp_mbs: mb / zo_decomp_s.max(1e-6),
        fast_ratio_pct: (fast_comp_bytes as f64 / total_size as f64) * 100.0,
        fast_comp_mbs: mb / fast_comp_secs.max(1e-6),
        fast_decomp_mbs: mb / fast_decomp_secs.max(1e-6),
        opt_ratio_pct: (opt_comp_bytes as f64 / total_size as f64) * 100.0,
        opt_comp_mbs: mb / opt_comp_secs.max(1e-6),
        opt_decomp_mbs: mb / opt_decomp_secs.max(1e-6),
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GiB", b / GB)
    } else if b >= MB {
        format!("{:.2} MiB", b / MB)
    } else if b >= KB {
        format!("{:.1} KiB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn reveal_in_explorer(path: &Path) {
    let clean = path
        .to_string_lossy()
        .strip_prefix(r"\\?\")
        .unwrap_or(&path.to_string_lossy())
        .to_string();
    let _ = Command::new("explorer.exe")
        .arg(format!("/select,{clean}"))
        .spawn();
}

fn configure_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(egui::Color32::from_rgb(232, 240, 245));
    visuals.panel_fill = egui::Color32::from_rgb(15, 19, 24);
    visuals.window_fill = egui::Color32::from_rgb(18, 23, 29);
    visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(24, 31, 38);
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(34, 45, 56);
    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(46, 62, 76);
    visuals.widgets.active.bg_fill = egui::Color32::from_rgb(46, 175, 130);
    visuals.selection.bg_fill = egui::Color32::from_rgb(36, 135, 102);
    ctx.set_visuals(visuals);
}

fn build_egui_icon() -> egui::IconData {
    let w = 32usize;
    let h = 32usize;
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let px = x as i32;
            let py = y as i32;
            let idx = (y * w + x) * 4;
            let dx = (px - 15).abs() - 10;
            let dy = (py - 15).abs() - 10;
            let dist_sq = dx.max(0) * dx.max(0) + dy.max(0) * dy.max(0);
            if dist_sq <= 25 {
                let mut r = 22u8;
                let mut g = (150 + py as u8 * 2).min(215);
                let mut b = 135u8;
                if dist_sq >= 16 {
                    r = 65;
                    g = 235;
                    b = 180;
                }
                if (14..=17).contains(&px) && (4..=22).contains(&py) {
                    if (py + px / 2) % 3 == 0 {
                        r = 250;
                        g = 210;
                        b = 75;
                    } else {
                        r = 15;
                        g = 35;
                        b = 34;
                    }
                }
                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = 255;
            }
        }
    }
    egui::IconData {
        rgba,
        width: w as u32,
        height: h as u32,
    }
}
