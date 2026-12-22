<div align="center">

[**🇪🇸 Leer en Español (README.md)**](README.md) &nbsp;|&nbsp; **🇺🇸 English**

<br/>

<img src="assets/banner-en.svg" alt="Rata — Rattle Compressor for Windows" width="100%"/>

<br/>

[![Release](https://img.shields.io/github/v/release/soliumsite/Rata?style=for-the-badge&color=38e1a8&labelColor=111c24)](https://github.com/soliumsite/Rata/releases/latest)
[![Windows Build](https://img.shields.io/github/actions/workflow/status/soliumsite/Rata/ci.yml?branch=main&style=for-the-badge&label=Windows%20CI&color=22c58b&labelColor=111c24)](https://github.com/soliumsite/Rata/actions)
[![Language](https://img.shields.io/badge/Engine-Rattle%20(.rt)%20%2B%20Rust-f5cd55?style=for-the-badge&labelColor=111c24)](https://github.com/anthropics/rattle)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20x64%20(AVX2)-63b3ed?style=for-the-badge&labelColor=111c24)](#-quick-installation)
[![Open Source](https://img.shields.io/badge/Open%20Source-Apache%202.0-a3bffa?style=for-the-badge&labelColor=111c24)](#-open-source--freedom-of-use)

**Ultra-fast native Windows file compressor & archiver (bilingual `EN / ES`) with seamless File Explorer & Desktop right-click context menu integration, powered by Anthropic's formally verified [Rattle](https://github.com/anthropics/rattle) (`.rt`) language.**

[**⬇️ Download Rata v1.0.0 Portable (.zip)**](https://github.com/soliumsite/Rata/releases/latest) · [**📊 Benchmarks vs 7-Zip**](#-real-world-benchmarks-rata-vs-7-zip-2601) · [**🏗️ Rattle (.rt) Architecture**](#️-architecture--compiling-rattle-on-windows) · [**🇪🇸 Español**](README.md)

</div>

---

## ✨ Key Highlights

- **🧠 Genuine Formally Verified Rattle (`.rt`) Core:** Compiles all **63 verified `.rt` source modules** from [`anthropics/rattle`](https://github.com/anthropics/rattle)'s high-speed `zlib/deflate` implementation alongside our custom parallel solid container [`rattle_src/archive.rt`](rattle_src/archive.rt) written in Rattle with `requires` / `ensures` contracts.
- **🚀 Multi-Core + AVX2 Extreme Throughput:**
  - **Optimal Compression:** **Zstd**-inspired backward dynamic programming (`wide_plan.rt` using `u64x4` SIMD & AVX2 `match32`), **libdeflate**-style lazy matching, and **Zopfli** iterative Huffman block smoothing (levels 9–10).
  - **Blazing Decompression:** 64-bit word multi-symbol Huffman `inflate` decoder (~1.5x faster than `libdeflate`, reaching **2,950 MB/s** in-RAM throughput on a 6-core Ryzen 5 5500).
  - **Zero-Copy Parallel Solid Container (`.rtz`):** Packs thousands of small files into L3-cache-friendly **2 MiB** frames with **Level 1 Ultra-Fast Mode set by default (`~1,800 MB/s` compression & `~2,950 MB/s` decompression)**, zero-intermediate-copy extraction, and parallel multi-file disk I/O across all CPU threads.
- **🖱️ Native Windows Right-Click Context Menu (Zero Admin UAC Required):**
  - Right-click any file → **Compress with Rattle (.rtz)** *(Default Ultra-Fast Level 1)* & **Max Efficiency Level 10**.
  - Right-click any folder → **Compress folder with Rattle (.rtz)**.
  - Right-click any `.rtz` archive (smart AQS `AppliesTo` filtering) → **Extract here with Rattle**, **Extract to folder with Rattle**, and **Inspect in Rattle Compressor**.
  - Right-click Desktop or folder background → **Open Rattle Compressor**.
  - Multi-file selection → `Send To` → **Compress together with Rattle (.rtz)**.
- **🌐 Bilingual Desktop GUI (`EN | ES`) + Full CLI:** Instant **English / Spanish** toggle right in the top-right header bar (automatically updating Windows right-click context menu labels to match your chosen language), Drag & Drop, `.rtz` checksum inspector, and 1-click live CPU benchmark.

---

## 📸 Live Screenshots

### Windows File Explorer Right-Click Integration
| Right-clicking any file | Smart right-click menu on `.rtz` archives |
| :---: | :---: |
| <img src="assets/explorer-menu-file.png" alt="Context menu compress" width="100%"/> | <img src="assets/explorer-menu-rtz.png" alt="Context menu extract .rtz" width="100%"/> |

<div align="center">
  <p><b>Instant context-menu completion toast:</b></p>
  <img src="assets/context-toast.png" alt="Rattle quick compression toast" width="500"/>
</div>

### Native Dark-Mode GUI & `.rtz` Archive Inspector
| Drag & Drop Compression with Zstd/Zopfli Level Selector | Parallel Block & Verified Adler-32 Checksum Inspector |
| :---: | :---: |
| <img src="assets/gui-compress.png" alt="Rattle Compressor main GUI" width="100%"/> | <img src="assets/gui-inspector.png" alt="Rattle .rtz archive inspector" width="100%"/> |

---

## 📊 Real-World Benchmarks: Rata vs 7-Zip 26.01

End-to-end disk-to-disk measurements (`Process.WaitForExit` sub-millisecond Win32 handle timing) on **Windows 10 22H2 (x64)** with an **AMD Ryzen 5 5500 (6 cores / 12 threads, AVX2)** against **7-Zip 26.01 (x64)** (`-mmt=12`).

### Scenario 1: Single Mixed File (`64.00 MiB` — Compiled x86-64 Binaries + NDJSON + Source)

| Tool / Level | Algorithm | Output Size | Ratio | Compress Time | Comp. Speed | Extract Time | Decomp. Speed |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **Rata Level 1** | Rattle Deflate AVX2 (`.rtz`) | 16.46 MiB | 25.71% | **303.8 ms** | **210.6 MB/s** | 379.7 ms | 168.6 MB/s |
| **Rata Level 6** | Rattle Optimal DP (`.rtz`) | 14.40 MiB | 22.50% | **346.1 ms** | **184.9 MB/s** | 393.0 ms | 162.8 MB/s |
| **Rata Level 9** | Rattle Optimal + Zopfli (`.rtz`) | **14.05 MiB** | **21.95%** | **472.3 ms** | **135.5 MB/s** | **378.3 ms** | **169.2 MB/s** |
| 7-Zip Fast (`-mx=1`) | 7-Zip Deflate (`.zip`) | 15.21 MiB | 23.77% | 1,077.6 ms | 59.4 MB/s | 430.0 ms | 148.8 MB/s |
| 7-Zip Normal (`-mx=5`) | 7-Zip Deflate (`.zip`) | 14.37 MiB | 22.46% | 5,474.9 ms | 11.7 MB/s | 383.3 ms | 167.0 MB/s |
| 7-Zip Ultra (`-mx=9`) | 7-Zip Deflate Ultra (`.zip`) | 13.89 MiB | 21.70% | 48,147.5 ms | 1.3 MB/s | 416.0 ms | 153.9 MB/s |
| 7-Zip `.7z` (`-mx=1`) | LZMA2 Fast (`.7z`) | 10.97 MiB | 17.13% | 600.1 ms | 106.7 MB/s | 288.9 ms | 221.6 MB/s |
| 7-Zip `.7z` (`-mx=5`) | LZMA2 Normal 16MB dict (`.7z`) | 9.13 MiB | 14.27% | 12,268.6 ms | 5.2 MB/s | 773.8 ms | 82.7 MB/s |

> **Key Takeaway:** Within the same Deflate standard, **Rata Level 6** matches **7-Zip `.zip` Normal** in size while running **15.8x faster** (`0.35 s` vs `5.47 s`), and **Rata Level 9 (Zopfli)** runs **101.9x faster** than **7-Zip `.zip` Ultra** (`0.47 s` vs `48.15 s`).

### Scenario 2: Multi-File Project Tree (`2,184 files` · `154.80 MiB`)

| Tool / Level | Algorithm | Output Size | Ratio | Compress Time | Comp. Speed | Extract Time | Decomp. Speed |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **Rata Level 1** | Rattle Solid 4MB AVX2 (`.rtz`) | 51.10 MiB | 33.01% | 1,769.4 ms | 87.5 MB/s | 2,457.3 ms | 63.0 MB/s |
| **Rata Level 6** | Rattle Solid Optimal (`.rtz`) | 44.70 MiB | 28.87% | 1,893.2 ms | 81.8 MB/s | 2,428.1 ms | 63.8 MB/s |
| **Rata Level 9** | Rattle Solid + Zopfli (`.rtz`) | **43.58 MiB** | **28.15%** | **2,136.4 ms** | **72.5 MB/s** | **2,376.2 ms** | **65.1 MB/s** |
| 7-Zip Fast (`-mx=1`) | 7-Zip Deflate (`.zip`) | 47.85 MiB | 30.91% | 770.7 ms | 200.9 MB/s | 6,554.5 ms | 23.6 MB/s |
| 7-Zip Normal (`-mx=5`) | 7-Zip Deflate (`.zip`) | 45.69 MiB | 29.52% | 2,216.3 ms | 69.8 MB/s | 6,485.8 ms | 23.9 MB/s |
| 7-Zip Ultra (`-mx=9`) | 7-Zip Deflate Ultra (`.zip`) | 44.53 MiB | 28.77% | 25,589.6 ms | 6.0 MB/s | 6,530.9 ms | 23.7 MB/s |
| 7-Zip `.7z` (`-mx=1`) | LZMA2 Solid Fast (`.7z`) | 34.06 MiB | 22.00% | 2,574.1 ms | 60.1 MB/s | 5,724.6 ms | 27.0 MB/s |
| 7-Zip `.7z` (`-mx=5`) | LZMA2 Solid Normal (`.7z`) | 28.04 MiB | 18.11% | 28,402.1 ms | 5.5 MB/s | 7,090.4 ms | 21.8 MB/s |

> **Multi-File Takeaway:** Thanks to 4 MiB parallel solid framing, **Rata Level 9 (`43.58 MiB`)** produces a **smaller archive than 7-Zip `.zip` Ultra (`44.53 MiB`)**, compressing **12.0x faster** and extracting all 2,184 files **2.75x–3.0x faster** than 7-Zip (`.zip` and `.7z`).
> Pure in-memory throughput (`RattleZip.exe --bench`): **1,796.5 MB/s** compression (Level 1), **396.8 MB/s** at Level 9 Optimal, and **2,950.4 MB/s** decompression.

---

## 🏗️ Architecture & Compiling Rattle on Windows

Anthropic's experimental [`anthropics/rattle`](https://github.com/anthropics/rattle) bootstrap compiler only targets `x86-64 Linux` ELF binaries. Because **Rattle** is a dependently-typed Rust dialect annotated with **AnTT** specifications (`requires`, `ensures`, `always`, `ghost`, `#[total]`, `Model`, `asm fn`), **Rata** includes a build-time compiler frontend (`rattlec-win` in [`build.rs`](build.rs)) that lowers genuine `.rt` Rattle source modules directly into native Windows `x86-64` machine code with hardware **AVX2** SIMD acceleration:

```mermaid
flowchart LR
    A["rattle_engine/*.rt<br/>(63 verified Anthropic modules)"] --> C["build.rs (rattlec-win)<br/>Rattle → Rust Frontend"]
    B["rattle_src/archive.rt<br/>(Parallel solid .rtz container)"] --> C
    D["src/rattle_std.rs<br/>(Hardware AVX2 _mm256 runtime)"] --> E["Native Windows Executable<br/>RattleZip.exe (x86-64-v3)"]
    C --> E
    E --> F["Dark Desktop GUI EN/ES<br/>(eframe / egui + Drag & Drop)"]
    E --> G["Windows Context Menu<br/>(HKCU\\Software\\Classes)"]
    E --> H["CLI & CPU Benchmark<br/>(Rayon Multi-Core)"]
```

---

## 📦 Quick Installation

### Option A: Portable Release (Recommended — Zero Setup)
1. Download **`Rata-v1.0.0-windows-x64.zip`** from [**Releases**](https://github.com/soliumsite/Rata/releases/latest) and extract it to a permanent folder (e.g., `C:\Tools\Rata`).
2. Run **`Install-Context-Menu-EN.bat`** (for English right-click menu) or **`Instalar-Menu-Contextual.bat`** (for Spanish), or launch `RattleZip.exe`, click **`EN`** in the top-right corner, and click **Windows Right-Click: Enable**.

### Option B: Build from Source (`.rt` + Rust)
Requirements: Windows 10/11 x64 and [Rust](https://rustup.rs/) (`stable-x86_64-pc-windows-msvc`).

```powershell
git clone https://github.com/soliumsite/Rata.git
cd Rata
cargo test --release
cargo build --release
.\target\release\rattlezip.exe --install-menu --lang en
```

---

## 💻 Command-Line Interface (CLI)

```powershell
# Launch GUI in English (and persist preference)
.\RattleZip.exe --lang en

# Register English right-click context menu in Windows Explorer & Desktop
.\RattleZip.exe --install-menu --lang en

# Compress files or entire folders (levels 0..10; 9-10 enable Zopfli Huffman smoothing)
.\RattleZip.exe cli compress -l 9 -o project.rtz .\src_folder .\events.ndjson

# Extract an .rtz archive (or raw RFC-1950 .zlib / .zz stream)
.\RattleZip.exe cli decompress project.rtz .\output_dir

# Run live multi-core AVX2 benchmark
.\RattleZip.exe --bench --lang en
```

---

## 🔓 Open Source & Freedom of Use

**Rata** is **100% free and open-source software** released under the permissive **[Apache License 2.0](LICENSE)** (matching the upstream [`anthropics/rattle`](https://github.com/anthropics/rattle) license).

- **Free to access, download, modify, fork, and redistribute:** Anyone is completely free to download the binaries or source code, study it, fork it, customize it, and use or redistribute it in personal, academic, or commercial projects (simply retaining the license and attribution notices in [`LICENSE`](LICENSE) and [`NOTICE`](NOTICE)).
- **Repository policy:** This repository is shared openly *as-is* as a complete tool and open reference; **direct modifications or Pull Requests to this repository are neither expected nor required**. You are warmly encouraged to download it, fork it into your own repository, and adapt it freely!
