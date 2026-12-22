#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Copyright 2026
// Rata (Rattle Compressor) — Bilingual (ES / EN) Native Windows GUI, Context-Menu Handler & CLI
// Powered by Anthropic's Rattle (.rt) verified high-efficiency compression engine.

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
    CompressionStats, DecompressionStats, ENTRY_DIR, ParsedContainer, compress_chunk,
    compress_paths_to_rtz, decompress_archive_to_dir, decompress_chunk, inspect_rtz_file,
    unique_destination_path, zip,
};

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

/// Extracts optional `--lang es|en` from args and returns `(UiLang, cleaned_args)`.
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
                let level: u8 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
                let paths: Vec<PathBuf> = args.iter().skip(2).map(PathBuf::from).collect();
                if !paths.is_empty() {
                    run_context_popup(ContextTask::Compress { paths, level }, lang);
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
        "Rattle Compressor — Motor Verificado de Alta Eficiencia",
        "Rattle Compressor — Verified High-Efficiency Engine",
    );

    let viewport = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size([880.0, 630.0])
        .with_min_inner_size([740.0, 520.0])
        .with_icon(build_egui_icon());

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let _ = eframe::run_native(
        "Rattle Compressor",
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
    matches!(
        p.extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("rtz" | "zz" | "zlib")
    )
}

fn default_output_rtz_for_inputs(inputs: &[PathBuf]) -> PathBuf {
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
            .unwrap_or("Rattle_Archive")
            .to_string()
    };
    let candidate = parent.join(format!("{base_name}.rtz"));
    unique_destination_path(&candidate, true)
}

// ============================================================================
// Headless CLI Mode (Bilingual ES / EN)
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
                                "[OK] Menú contextual registrado (ES) para: {}",
                                exe.display()
                            ),
                            UiLang::En => format!(
                                "[OK] Right-click context menu registered (EN) for: {}",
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
            println!("=== Rattle Engine Benchmark (anthropics/rattle .rt -> Windows AVX2) ===");
            println!(
                "{} : {:.1} MiB ({} {})",
                tr(lang, "Corpus en memoria", "In-memory corpus"),
                res.corpus_bytes as f64 / (1024.0 * 1024.0),
                rayon::current_num_threads(),
                tr(lang, "hilos lógicos", "logical threads")
            );
            println!(
                "Level 1 (Fast)    : Ratio {:5.1}% | Comp: {:7.1} MB/s | Decomp: {:7.1} MB/s",
                res.fast_ratio_pct, res.fast_comp_mbs, res.fast_decomp_mbs
            );
            println!(
                "Level 9 (Optimal) : Ratio {:5.1}% | Comp: {:7.1} MB/s | Decomp: {:7.1} MB/s",
                res.opt_ratio_pct, res.opt_comp_mbs, res.opt_decomp_mbs
            );
            0
        }
        Some("compress") => {
            let mut level = 1u8;
            let mut output: Option<PathBuf> = None;
            let mut inputs: Vec<PathBuf> = Vec::new();
            let mut i = 1;
            while i < sub.len() {
                match sub[i].as_str() {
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
                        "Uso: RattleZip cli compress [-l 0..10] [-o salida.rtz] <archivos/carpetas...>",
                        "Usage: RattleZip cli compress [-l 0..10] [-o out.rtz] <files/folders...>"
                    )
                );
                return 1;
            }
            let out = output.unwrap_or_else(|| default_output_rtz_for_inputs(&inputs));
            match compress_paths_to_rtz(&inputs, &out, level, None) {
                Ok(st) => {
                    println!(
                        "[OK] {}\n     {} -> {} (-{:.1}%, ratio {:.1}%) | {:.1} ms ({:.1} MB/s)",
                        st.output_path.display(),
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
                        "Uso: RattleZip cli decompress <archivo.rtz> [carpeta_destino]",
                        "Usage: RattleZip cli decompress <archive.rtz> [dest_folder]"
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
                        "[OK] {}\n     {} {} ({}) | {:.1} ms ({:.1} MB/s)",
                        st.output_root.display(),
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
                "Rata (Rattle Compressor) v1.0.0 — anthropics/rattle (.rt) Verified Engine\n\
                 Options (--lang es | --lang en):\n  \
                   RattleZip [--lang en]                                  Open Desktop GUI\n  \
                   RattleZip --install-menu [--lang es|en]                Register Windows right-click menu\n  \
                   RattleZip --uninstall-menu                             Remove Windows right-click menu\n  \
                   RattleZip --bench                                      Run AVX2 multi-core benchmark\n  \
                   RattleZip cli compress [-l 0..10] [-o a.rtz] <paths>   Compress files or folders\n  \
                   RattleZip cli decompress <archive.rtz> [dest]          Extract .rtz or .zlib archive"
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
        (ContextTask::Compress { level, .. }, UiLang::Es) => {
            format!("Rattle — Comprimiendo (Nivel {level})...")
        }
        (ContextTask::Compress { level, .. }, UiLang::En) => {
            format!("Rattle — Compressing (Level {level})...")
        }
        (ContextTask::Extract { .. }, UiLang::Es) => "Rattle — Descomprimiendo...".to_string(),
        (ContextTask::Extract { .. }, UiLang::En) => "Rattle — Extracting...".to_string(),
    };

    let progress_bg = Arc::clone(&progress);
    let outcome_bg = Arc::clone(&outcome);

    thread::spawn(move || match task {
        ContextTask::Compress { paths, level } => {
            let out = default_output_rtz_for_inputs(&paths);
            match compress_paths_to_rtz(&paths, &out, level, Some(progress_bg)) {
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
                let stem = archive
                    .file_stem()
                    .and_then(|s| s.to_str())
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
        .with_inner_size([475.0, 195.0])
        .with_resizable(false)
        .with_always_on_top()
        .with_icon(build_egui_icon());

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let _ = eframe::run_native(
        "Rattle Quick Task",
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
                            "Procesando con motor Rattle AVX2...",
                            "Processing with Rattle AVX2 engine...",
                        ))
                        .color(egui::Color32::from_rgb(72, 235, 180)),
                    );
                    ui.add_space(12.0);
                    ui.add(egui::ProgressBar::new(pct).show_percentage().animate(true));
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(match lang {
                            UiLang::Es => format!(
                                "Ejecutando bloques verificados en paralelo ({} hilos CPU)",
                                rayon::current_num_threads()
                            ),
                            UiLang::En => format!(
                                "Running verified blocks in parallel ({} CPU threads)",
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
                        egui::RichText::new(tr(
                            lang,
                            "¡Compresión Rattle completada!",
                            "Rattle compression complete!",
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
                        egui::RichText::new(tr(
                            lang,
                            "¡Descompresión Rattle verificada!",
                            "Verified Rattle extraction complete!",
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
                            "Error en operación Rattle",
                            "Rattle operation failed",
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
// Full Native Windows Desktop GUI Application (Bilingual ES / EN)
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
            // If context menu is already installed, update its labels to match the newly chosen language!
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
        let out_path = self
            .custom_output_path
            .clone()
            .unwrap_or_else(|| default_output_rtz_for_inputs(&inputs));
        let level = self.level;

        self.progress.store(0, Ordering::Relaxed);
        let msg = match self.lang {
            UiLang::Es => format!("Comprimiendo a {} (Nivel {level})...", out_path.display()),
            UiLang::En => format!("Compressing to {} (Level {level})...", out_path.display()),
        };
        *self.worker_state.lock().unwrap() = WorkerResult::Running(msg);

        let prog = Arc::clone(&self.progress);
        let state = Arc::clone(&self.worker_state);
        thread::spawn(move || match compress_paths_to_rtz(&inputs, &out_path, level, Some(prog)) {
            Ok(st) => *state.lock().unwrap() = WorkerResult::Compressed(st),
            Err(e) => *state.lock().unwrap() = WorkerResult::Error(e),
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
            UiLang::Es => format!("Descomprimiendo {} con motor Rattle...", archive.display()),
            UiLang::En => format!("Extracting {} with Rattle engine...", archive.display()),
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
                "Ejecutando benchmark multinúcleo de Rattle en memoria...",
                "Running multi-core in-memory Rattle benchmark...",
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

        // Top Header Bar with Language Switcher [ES | EN] and Context Menu Badge
        egui::TopBottomPanel::top("header_panel")
            .exact_height(74.0)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("RATTLE COMPRESSOR")
                                    .size(21.0)
                                    .strong()
                                    .color(egui::Color32::from_rgb(72, 235, 180)),
                            );
                            ui.label(
                                egui::RichText::new("v1.0 · anthropics/rattle (.rt)")
                                    .size(12.0)
                                    .color(egui::Color32::from_rgb(245, 205, 85)),
                            );
                        });
                        ui.label(
                            egui::RichText::new(match lang {
                                UiLang::Es => format!(
                                    "Compresión óptima Zstd/Zopfli + Descompresión verificada 1.5x libdeflate · {} hilos AVX2",
                                    rayon::current_num_threads()
                                ),
                                UiLang::En => format!(
                                    "Optimal Zstd/Zopfli Compression + Verified 1.5x libdeflate Decompression · {} AVX2 threads",
                                    rayon::current_num_threads()
                                ),
                            })
                            .size(12.0)
                            .weak(),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // [ES | EN] Language Switcher
                        if ui
                            .selectable_label(lang == UiLang::En, egui::RichText::new("EN").strong())
                            .on_hover_text("Switch interface & context menu to English")
                            .clicked()
                        {
                            self.set_language(UiLang::En);
                        }
                        if ui
                            .selectable_label(lang == UiLang::Es, egui::RichText::new("ES").strong())
                            .on_hover_text("Cambiar interfaz y menú contextual a Español")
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
                                    "Consejo: Puedes arrastrar y soltar archivos, carpetas o archivos .rtz directamente sobre esta ventana.",
                                    "Tip: Drag & drop files, folders, or .rtz archives directly onto this window.",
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
                                        "{} {} -> {}  ({} {:.1}% · {:.1} MB/s · {:.0} ms)",
                                        tr(lang, "¡Archivo creado!", "Archive created!"),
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
                                        "{} {} {} ({}) · {:.0} ms ({:.1} MB/s)",
                                        tr(lang, "¡Descompresión verificada!", "Verified extraction!"),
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
                        "  Descomprimir / Inspeccionar (.rtz)  ",
                        "  Extract / Inspect (.rtz)  ",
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
                ui.set_min_height(175.0);
                ui.set_width(ui.available_width());
                if self.selected_inputs.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(45.0);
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
                                "Se empaquetarán en bloques sólidos paralelos de 4 MiB comprimidos con Rattle (.rtz)",
                                "Packed into 4 MiB parallel solid blocks compressed with Rattle (.rtz)",
                            ))
                            .weak(),
                        );
                    });
                } else {
                    let mut remove_idx: Option<usize> = None;
                    egui::ScrollArea::vertical()
                        .max_height(175.0)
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

        ui.add_space(12.0);

        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(23, 30, 36))
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(tr(
                            lang,
                            "Nivel de Eficiencia Rattle:",
                            "Rattle Efficiency Level:",
                        ))
                        .strong(),
                    );
                    ui.add_enabled(
                        !busy,
                        egui::Slider::new(&mut self.level, 0..=10)
                            .text(tr(lang, "Nivel", "Level")),
                    );
                    if ui.small_button(tr(lang, "Rápido (1)", "Fast (1)")).clicked() {
                        self.level = 1;
                    }
                    if ui
                        .small_button(tr(lang, "Balanceado (6)", "Balanced (6)"))
                        .clicked()
                    {
                        self.level = 6;
                    }
                    if ui
                        .small_button(tr(lang, "Óptimo (9)", "Optimal (9)"))
                        .clicked()
                    {
                        self.level = 9;
                    }
                    if ui.small_button(tr(lang, "Máximo (10)", "Max (10)")).clicked() {
                        self.level = 10;
                    }
                });

                let algo_desc = match (self.level, lang) {
                    (0, UiLang::Es) => "Nivel 0 — Bloques almacenados sin compresión (blocks::store.rt) + verificación Adler-32.",
                    (0, UiLang::En) => "Level 0 — Uncompressed stored blocks (blocks::store.rt) + Adler-32 verification.",
                    (1..=2, UiLang::Es) => "Niveles 1-2 (Modo Más Rápido Predeterminado) — Rattle One-Table Pass Search + AVX2 match32 (~1,800 MB/s comp / ~2,950 MB/s descomp).",
                    (1..=2, UiLang::En) => "Levels 1-2 (Default Fastest Mode) — Rattle One-Table Pass Search + AVX2 match32 (~1,800 MB/s comp / ~2,950 MB/s decomp).",
                    (3, UiLang::Es) => "Nivel 3 — Rattle Two-Tables Hash Search (deflate/two_tables.rt): excelente equilibrio velocidad/tamaño.",
                    (3, UiLang::En) => "Level 3 — Rattle Two-Tables Hash Search (deflate/two_tables.rt): great speed/ratio balance.",
                    (4..=5, UiLang::Es) => "Niveles 4-5 — Rattle Lazy Matching (libdeflate/lazy.rt): búsqueda diferida de coincidencias largas.",
                    (4..=5, UiLang::En) => "Levels 4-5 — Rattle Lazy Matching (libdeflate/lazy.rt): deferred long-match search.",
                    (6..=8, UiLang::Es) => "Niveles 6-8 — Rattle Optimal Backward Dynamic Planning (zstd/planned.rt + wide_plan.rt SIMD u64x4).",
                    (6..=8, UiLang::En) => "Levels 6-8 — Rattle Optimal Backward Dynamic Planning (zstd/planned.rt + wide_plan.rt SIMD u64x4).",
                    (_, UiLang::Es) => "Niveles 9-10 (Máxima Eficiencia) — Rattle Optimal Dynamic Planning + Zopfli Iterative Block & Huffman Smoothing (zopfli/smooth.rt).",
                    (_, UiLang::En) => "Levels 9-10 (Maximum Efficiency) — Rattle Optimal Dynamic Planning + Zopfli Iterative Block & Huffman Smoothing (zopfli/smooth.rt).",
                };
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(algo_desc)
                        .size(12.5)
                        .color(egui::Color32::from_rgb(245, 205, 85)),
                );
            });

        ui.add_space(12.0);

        let preview_out = if !self.selected_inputs.is_empty() {
            Some(
                self.custom_output_path
                    .clone()
                    .unwrap_or_else(|| default_output_rtz_for_inputs(&self.selected_inputs)),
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
                        .add_filter("Rattle Archive (.rtz)", &["rtz"])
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
                if ui
                    .add_enabled(
                        can_run,
                        egui::Button::new(
                            egui::RichText::new(tr(
                                lang,
                                "   COMPRIMIR CON RATTLE (.rtz)   ",
                                "   COMPRESS WITH RATTLE (.rtz)   ",
                            ))
                            .size(15.0)
                            .strong()
                            .color(egui::Color32::from_rgb(10, 20, 18)),
                        )
                        .fill(egui::Color32::from_rgb(56, 225, 168))
                        .min_size(egui::vec2(250.0, 38.0)),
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
                        " Abrir Archivo .rtz / .zlib... ",
                        " Open .rtz / .zlib Archive... ",
                    )),
                )
                .clicked()
            {
                let mut dlg = rfd::FileDialog::new()
                    .add_filter("Rattle & Zlib Archives", &["rtz", "zz", "zlib"])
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
                                    "Selecciona o arrastra un archivo .rtz (o .zlib) para inspeccionarlo y descomprimirlo",
                                    "Select or drag & drop an .rtz (or .zlib) archive to inspect and extract it",
                                ))
                                .size(15.0)
                                .color(egui::Color32::from_rgb(150, 175, 185)),
                            );
                        });
                    });
            }
            Some(Err(e)) => {
                ui.colored_label(
                    egui::Color32::from_rgb(245, 190, 90),
                    format!(
                        "{}: {e}",
                        tr(
                            lang,
                            "Nota del inspector .rtz (puedes extraer flujos .zlib abajo)",
                            ".rtz inspector note (raw .zlib streams can still be extracted below)"
                        )
                    ),
                );
            }
            Some(Ok(container)) => {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgb(22, 29, 35))
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(match lang {
                                    UiLang::Es => format!(
                                        "Elementos: {}   |   Tamaño original: {}   |   Bloques paralelos Rattle: {}   |   Nivel usado: {}",
                                        container.entries.len(),
                                        format_bytes(container.total_uncompressed),
                                        container.frames.len(),
                                        container.level
                                    ),
                                    UiLang::En => format!(
                                        "Entries: {}   |   Original size: {}   |   Parallel Rattle blocks: {}   |   Level used: {}",
                                        container.entries.len(),
                                        format_bytes(container.total_uncompressed),
                                        container.frames.len(),
                                        container.level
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
                ui.label(tr(
                    lang,
                    "Agrega las opciones de compresión y descompresión directa al hacer clic derecho sobre archivos, carpetas y el Escritorio de Windows (sin requerir permisos de Administrador).",
                    "Adds direct compression & extraction actions when right-clicking files, folders, and the Windows Desktop (no Administrator privileges required).",
                ));
                ui.add_space(6.0);
                if lang == UiLang::Es {
                    ui.label("• Clic derecho en archivos -> \"Comprimir con Rattle (.rtz)\" y \"Máxima eficiencia Nivel 10\"");
                    ui.label("• Clic derecho en carpetas -> \"Comprimir carpeta con Rattle (.rtz)\"");
                    ui.label("• Clic derecho en .rtz -> \"Extraer aquí con Rattle\" y \"Extraer en carpeta con Rattle\"");
                    ui.label("• Clic derecho en Escritorio -> \"Abrir Rattle Compressor\"");
                    ui.label("• Varios archivos -> Enviar a -> \"Comprimir juntos con Rattle (.rtz)\"");
                } else {
                    ui.label("• Right-click any file -> \"Compress with Rattle (.rtz)\" & \"Max Efficiency Level 10\"");
                    ui.label("• Right-click any folder -> \"Compress folder with Rattle (.rtz)\"");
                    ui.label("• Right-click any .rtz -> \"Extract here with Rattle\" & \"Extract to folder with Rattle\"");
                    ui.label("• Right-click Desktop background -> \"Open Rattle Compressor\"");
                    ui.label("• Multi-file selection -> Send To -> \"Compress together with Rattle (.rtz)\"");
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

                ui.add_space(10.0);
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
                                            "¡Menú contextual activado y Explorador de Windows actualizado!",
                                            "Context menu enabled and Windows Explorer refreshed!",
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
                                        "Menú contextual de Rattle eliminado del registro.",
                                        "Rattle context menu removed from Windows Registry.",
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

        ui.add_space(12.0);

        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(22, 29, 35))
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.heading(tr(
                        lang,
                        "Benchmark en Vivo del Motor Rattle (AVX2 Multinúcleo)",
                        "Live Rattle Engine Benchmark (Multi-Core AVX2)",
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
                    ui.label(format!(
                        "{}: {:.0} MiB ({} {}):",
                        tr(
                            lang,
                            "Corpus en RAM dividido en bloques paralelos de 4 MiB",
                            "In-RAM corpus split into 4 MiB parallel blocks"
                        ),
                        rep.corpus_bytes as f64 / (1024.0 * 1024.0),
                        rayon::current_num_threads(),
                        tr(lang, "hilos", "threads")
                    ));
                    ui.add_space(4.0);
                    ui.monospace(format!(
                        "• Level 1 (One-Table AVX2)     : Ratio {:5.1}% | Comp: {:7.1} MB/s | Decomp: {:7.1} MB/s",
                        rep.fast_ratio_pct, rep.fast_comp_mbs, rep.fast_decomp_mbs
                    ));
                    ui.monospace(format!(
                        "• Level 9 (Optimal Zstd/Zopfli): Ratio {:5.1}% | Comp: {:7.1} MB/s | Decomp: {:7.1} MB/s",
                        rep.opt_ratio_pct, rep.opt_comp_mbs, rep.opt_decomp_mbs
                    ));
                } else {
                    ui.label(
                        egui::RichText::new(tr(
                            lang,
                            "Pulsa \"Ejecutar Benchmark\" para medir la velocidad real de compresión y descompresión de Rattle en tu procesador.",
                            "Click \"Run Benchmark\" to measure real Rattle compression & decompression throughput on your CPU.",
                        ))
                        .weak(),
                    );
                }
            });
    }
}

// ============================================================================
// Helpers: Benchmark, Formatting, Explorer Reveal, Visual Theme
// ============================================================================

fn run_cpu_benchmark() -> BenchReport {
    let total_size = 32 * 1024 * 1024;
    let mut corpus = Vec::with_capacity(total_size);
    let mut idx = 0u32;
    while corpus.len() < total_size {
        let snippet = format!(
            "#[total] pub fn block_{idx}(stream: &[u8], out: &mut [u8]) -> Result<usize, Error> \
             ensures {{ twin.decode stream.now == Some (take result out.new) }} \
             {{ json: {{\"id\": {idx}, \"engine\": \"anthropics/rattle\", \"verified\": true}} }}\n"
        );
        corpus.extend_from_slice(snippet.as_bytes());
        idx = idx.wrapping_add(1);
    }
    corpus.truncate(total_size);

    let chunks: Vec<&[u8]> = corpus.chunks(rattlezip::DEFAULT_CHUNK_SIZE).collect();

    let mut warm = vec![0u8; zip::compress_bound(1024)];
    let _ = zip::compress(&corpus[..1024], 1, &mut warm);

    let t0 = Instant::now();
    let frames_fast: Vec<_> = chunks.par_iter().map(|c| compress_chunk(c, 1)).collect();
    let fast_comp_secs = t0.elapsed().as_secs_f64();
    let fast_comp_bytes: usize = frames_fast.iter().map(|f| f.data.len()).sum();

    let t1 = Instant::now();
    let _: Vec<_> = frames_fast
        .par_iter()
        .map(|f| decompress_chunk(f).unwrap().len())
        .collect();
    let fast_decomp_secs = t1.elapsed().as_secs_f64();

    let t2 = Instant::now();
    let frames_opt: Vec<_> = chunks.par_iter().map(|c| compress_chunk(c, 9)).collect();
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
