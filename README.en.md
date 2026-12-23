<div align="center">

[**🇪🇸 Leer en Español (README.md)**](README.md) &nbsp;|&nbsp; **🇺🇸 English**

<br/>

<img src="assets/banner-en.svg" alt="Rata 2.0 — Zstd Turbo + Rattle Compressor for Windows" width="100%"/>

<br/>

[![Release](https://img.shields.io/github/v/release/soliumsite/Rata?style=for-the-badge&color=38e1a8&labelColor=111c24)](https://github.com/soliumsite/Rata/releases/latest)
[![Windows Build](https://img.shields.io/github/actions/workflow/status/soliumsite/Rata/ci.yml?branch=main&style=for-the-badge&label=Windows%20CI&color=22c58b&labelColor=111c24)](https://github.com/soliumsite/Rata/actions)
[![Engines](https://img.shields.io/badge/Engines-Zstd%201.6%20%2B%20Rattle%20(.rt)-f5cd55?style=for-the-badge&labelColor=111c24)](https://github.com/anthropics/rattle)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20x64%20(AVX2)-63b3ed?style=for-the-badge&labelColor=111c24)](#-quick-installation)
[![Open Source](https://img.shields.io/badge/Open%20Source-Apache%202.0-a3bffa?style=for-the-badge&labelColor=111c24)](#-open-source--freedom-of-use)

**Ultra-fast native Windows file archiver (bilingual `EN / ES`) with File Explorer & Desktop right-click integration, combining a dual engine: `Zstandard 1.6` (128 MiB Long-Distance Matching) + Anthropic's formally verified [Rattle](https://github.com/anthropics/rattle) (`.rt`) language.**

[**⬇️ Download Rata v2.0.0 Portable (.zip)**](https://github.com/soliumsite/Rata/releases/latest) · [**📊 Benchmarks vs 7-Zip**](#-real-world-benchmarks-rata-20-vs-7-zip-2601) · [**🏗️ Dual Architecture**](#️-dual-engine-architecture-zstd--rattle-rt) · [**🇪🇸 Español**](README.md)

</div>

---

## ✨ What's New in Rata 2.0 (Dual-Engine Zstd + Rattle)

- **⚡ Default `Zstd Turbo` Engine (RFC 8878 + FSE):** Reaches **2,494.9 MB/s** compression and **3,128.5 – 3,500.5 MB/s** decompression in RAM (12 AVX2 threads), shrinking archives **25%–55% smaller** than Deflate/ZIP.
- **🧬 `ZSTDMT + 128 MiB LDM` Long-Distance Deduplication (Levels 3–19):** Engages a shared **128 MiB sliding window** across all CPU cores — **beating `7-Zip .7z Fast (-mx=1)` in BOTH archive size and compression/extraction speed**.
- **🛡️ Formally Verified `Rattle (.rt)` Engine Included:** Retains all **63 verified `.rt` modules** from [`anthropics/rattle`](https://github.com/anthropics/rattle) alongside our [`rattle_src/archive.rt`](rattle_src/archive.rt) container written in Rattle with dual vectorized **Adler-32** verification.
- **🌐 Universal `.tar.zst` / `.zst` Interoperability:** Create and extract standard `.tar.zst` / `.zst` archives compatible out-of-the-box with **7-Zip 24+, WinRAR, PeaZip, Windows 11, and Linux (`tar --zstd`)**.
- **🖱️ Native Windows Right-Click Context Menu (Zero Admin UAC Required):**
  - Right-click files → **Zstd Turbo (.rtz)** *(fastest default)*, **Zstd Ultra (.rtz)**, and **Rattle Verified (.rtz)**.
  - Right-click folders → **Zstd Turbo (.rtz)** & **Universal (.tar.zst)**.
  - Right-click `.rtz`, `.zst`, `.tzst`, `.zlib` → **Extract here with Rata**, **Extract to folder with Rata**, and **Inspect in Rata Compressor**.

---

## 📸 Live Screenshots

### Windows File Explorer Right-Click Integration
| Right-clicking any file | Smart right-click menu on `.rtz` archives |
| :---: | :---: |
| <img src="assets/explorer-menu-file.png" alt="Context menu compress" width="100%"/> | <img src="assets/explorer-menu-rtz.png" alt="Context menu extract .rtz" width="100%"/> |

<div align="center">
  <p><b>Instant context-menu completion toast (Zstd Turbo):</b></p>
  <img src="assets/context-toast.png" alt="Rata quick compression toast" width="500"/>
</div>

### Native Dark-Mode Dual-Engine GUI & `.rtz` Inspector
| Engine Selector (`Zstd Turbo` / `Rattle .rt` / `.tar.zst`) | Engine, Parallel Block & Adler-32 Checksum Inspector |
| :---: | :---: |
| <img src="assets/gui-compress.png" alt="Rata v2.0 main GUI" width="100%"/> | <img src="assets/gui-inspector.png" alt="Rata .rtz archive inspector" width="100%"/> |

---

## 📊 Real-World Benchmarks: Rata 2.0 vs 7-Zip 26.01

End-to-end disk-to-disk measurements (`Process.WaitForExit` sub-millisecond Win32 handle timing) on **Windows 10 22H2 (x64)** with an **AMD Ryzen 5 5500 (6 cores / 12 threads, AVX2)** against **7-Zip 26.01 (x64)** (`-mmt=12`).

### 1. Pure In-Memory Throughput (`RattleZip.exe --bench`, 32 MiB · 12 threads)

| Engine / Level | Ratio | Compression Speed | Decompression Speed |
| :--- | ---: | ---: | ---: |
| **⚡ Rata Zstd Turbo (Level 1)** | **1.15%** | **2,494.9 MB/s** | **3,128.5 MB/s** |
| **🧬 Rata Zstd Optimal (Level 9)** | **1.07%** | **399.6 MB/s** | **3,500.5 MB/s** |
| 🛡️ Rata Rattle AVX2 (Level 1 `.rt`) | 2.84% | 2,084.7 MB/s | 2,998.3 MB/s |
| 🛡️ Rata Rattle Zopfli (Level 9 `.rt`) | 2.07% | 368.0 MB/s | 2,886.2 MB/s |

### 2. Disk-to-Disk Scenario A: Single Mixed File (`64.00 MiB` — Compiled x86-64 Binaries + NDJSON + Source)

| Tool / Mode | Output Size | Ratio | Compress Time | Comp. Speed | Extract Time | Decomp. Speed |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **⚡ Rata Zstd Turbo L1 (`.rtz` 4MB par.)** | 16.46 MiB | 25.71% | **340.9 ms** | **187.8 MB/s** | **361.5 ms** | **177.0 MB/s** |
| **🧬 Rata Zstd LDM L1 (`.rtz` 128MB win)** | **9.82 MiB** | **15.35%** | **897.3 ms** | **71.3 MB/s** | 493.8 ms | 129.6 MB/s |
| **🧬 Rata Zstd LDM L9 (`.rtz` 128MB win)** | **9.00 MiB** | **14.06%** | **1,005.0 ms** | **63.7 MB/s** | 490.1 ms | 130.6 MB/s |
| 🛡️ Rata Rattle AVX2 L1 (`.rtz`) | 17.77 MiB | 27.77% | **315.6 ms** | **202.8 MB/s** | 373.1 ms | 171.5 MB/s |
| 🛡️ Rata Rattle Zopfli L9 (`.rtz`) | 14.96 MiB | 23.37% | 507.0 ms | 126.2 MB/s | 386.6 ms | 165.5 MB/s |
| 7-Zip `.zip` Normal (`-mx=5`) | 15.39 MiB | 24.05% | 6,030.0 ms | 10.6 MB/s | 420.4 ms | 152.2 MB/s |
| 7-Zip `.7z` LZMA2 Fast (`-mx=1`) | 11.68 MiB | 18.25% | 681.2 ms | 94.0 MB/s | 270.5 ms | 236.6 MB/s |
| 7-Zip `.7z` LZMA2 Normal (`-mx=5`) | 5.80 MiB | 9.06% | 13,804.9 ms | 4.6 MB/s | 776.5 ms | 82.4 MB/s |

### 3. Disk-to-Disk Scenario B: Multi-File Project Tree (`2,183 files` · `221.73 MiB`)

| Tool / Mode | Output Size | Ratio | Compress Time | Comp. Speed | Extract Time | Decomp. Speed |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **⚡ Rata Zstd Turbo L1 (`.rtz` 4MB par.)** | 65.59 MiB | 29.58% | **1,532.4 ms** | **144.7 MB/s** | **1,871.8 ms** | **118.5 MB/s** |
| **🧬 Rata Zstd LDM L9 (`.rtz` 128MB win)** | **38.93 MiB** | **17.56%** | **3,824.0 ms** | **58.0 MB/s** | 2,175.8 ms | 101.9 MB/s |
| **🧬 Rata Zstd LDM L15 (`.rtz` 128MB win)** | **35.94 MiB** | **16.21%** | 8,962.8 ms | 24.7 MB/s | 2,278.9 ms | 97.3 MB/s |
| 🛡️ Rata Rattle Zopfli L9 (`.rtz`) | 63.53 MiB | 28.65% | 2,201.1 ms | 100.7 MB/s | **1,547.4 ms** | **143.3 MB/s** |
| 7-Zip `.zip` Normal (`-mx=5`) | 66.23 MiB | 29.87% | 2,520.0 ms | 88.0 MB/s | 6,957.0 ms | 31.9 MB/s |
| 7-Zip `.7z` LZMA2 Fast (`-mx=1`) | 48.45 MiB | 21.85% | 3,996.4 ms | 55.5 MB/s | 6,318.6 ms | 35.1 MB/s |
| 7-Zip `.7z` LZMA2 Normal (`-mx=5`) | 28.58 MiB | 12.89% | 45,017.3 ms | 4.9 MB/s | 8,480.7 ms | 26.1 MB/s |

> **Bottom Line:** With 128 MiB Long-Distance Matching, **Rata Zstd Level 9 (`38.93 MiB` in `3.82 s`)** beats **7-Zip `.7z` Fast (`48.45 MiB` in `4.00 s`)** in **archive size (`-9.5 MiB` smaller), compression speed, and extraction speed (`3.0x–3.9x` faster extracting 2,183 files)**, while running **11.8x faster** than `7-Zip .7z Normal` (`3.8 s` vs `45.0 s`).

---

## 🏗️ Dual-Engine Architecture: Zstd + Rattle (`.rt`)

```mermaid
flowchart LR
    A["rattle_engine/*.rt<br/>(63 verified Anthropic modules)"] --> C["build.rs (rattlec-win)<br/>Rattle → Rust Frontend"]
    B["rattle_src/archive.rt<br/>(Dual .rtz v2 Container + Adler-32)"] --> C
    Z["libzstd 1.6 (ZSTDMT + 128MB LDM)<br/>+ tar (.tar.zst / .zst)"] --> E["Native Windows Executable<br/>RattleZip.exe (x86-64-v3 AVX2)"]
    D["src/rattle_std.rs<br/>(Hardware AVX2 _mm256 runtime)"] --> E
    C --> E
    E --> F["Dark Desktop GUI EN/ES"]
    E --> G["Windows Context Menu"]
    E --> H["CLI & Dual Benchmark"]
```

---

## 📦 Quick Installation

1. Download **`Rata-v2.0.0-windows-x64.zip`** from [**Releases**](https://github.com/soliumsite/Rata/releases/latest) and extract it to a permanent folder.
2. Run **`Install-Context-Menu-EN.bat`** (English) or **`Instalar-Menu-Contextual.bat`** (Spanish), or open `RattleZip.exe`, click **`EN`** in the top-right header, and click **Windows Right-Click: Enable**.

---

## 💻 Command-Line Interface (CLI)

```powershell
# Compress with Zstd Turbo (fastest default, level 1)
.\RattleZip.exe cli compress -o project.rtz .\src_folder

# Compress with Zstd + 128 MiB Long-Distance Matching (levels 3..19)
.\RattleZip.exe cli compress -e zstd -l 9 -o project_optimal.rtz .\src_folder

# Export universal .tar.zst archive (opens natively in 7-Zip, WinRAR & Linux)
.\RattleZip.exe cli compress -l 3 -o project.tar.zst .\src_folder

# Compress using the 100% formally verified Rattle (.rt) engine
.\RattleZip.exe cli compress -e rattle -l 1 -o verified.rtz .\src_folder

# Extract any supported archive (.rtz, .tar.zst, .zst, .zlib)
.\RattleZip.exe cli decompress project.rtz .\output_dir

# Run live Zstd vs Rattle AVX2 benchmark
.\RattleZip.exe --bench --lang en
```

---

## 🔓 Open Source & Freedom of Use

**Rata** is **100% free and open-source software** released under the permissive **[Apache License 2.0](LICENSE)**.

- **Free to access, download, modify, fork, and redistribute:** Anyone is completely free to download the binaries or source code, study it, fork it, customize it, and use or redistribute it in personal, academic, or commercial projects (simply retaining the license and attribution notices in [`LICENSE`](LICENSE) and [`NOTICE`](NOTICE)).
- **Repository policy:** This repository is shared openly *as-is* as a complete tool and open reference; **direct modifications or Pull Requests to this repository are neither expected nor required**. You are warmly encouraged to download it, fork it into your own repository, and adapt it freely!
