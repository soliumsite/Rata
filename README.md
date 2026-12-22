<div align="center">

**🇪🇸 Español** &nbsp;|&nbsp; [**🇺🇸 Read in English (README.en.md)**](README.en.md)

<br/>

<img src="assets/banner.svg" alt="Rata — Rattle Compressor for Windows" width="100%"/>

<br/>

[![Release](https://img.shields.io/github/v/release/soliumsite/Rata?style=for-the-badge&color=38e1a8&labelColor=111c24)](https://github.com/soliumsite/Rata/releases/latest)
[![Windows Build](https://img.shields.io/github/actions/workflow/status/soliumsite/Rata/ci.yml?branch=main&style=for-the-badge&label=Windows%20CI&color=22c58b&labelColor=111c24)](https://github.com/soliumsite/Rata/actions)
[![Language](https://img.shields.io/badge/Engine-Rattle%20(.rt)%20%2B%20Rust-f5cd55?style=for-the-badge&labelColor=111c24)](https://github.com/anthropics/rattle)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20x64%20(AVX2)-63b3ed?style=for-the-badge&labelColor=111c24)](#instalación-rápida)
[![Open Source](https://img.shields.io/badge/Open%20Source-Apache%202.0-a3bffa?style=for-the-badge&labelColor=111c24)](#-código-abierto-y-libertad-de-uso)

**Compresor y descompresor nativo de archivos para Windows (bilingüe `ES / EN`) con integración directa en el menú contextual de clic derecho, construido sobre el motor formalmente verificado en lenguaje [Rattle](https://github.com/anthropics/rattle) de Anthropic.**

[**⬇️ Descargar Rata v1.0.0 Portable (.zip)**](https://github.com/soliumsite/Rata/releases/latest) · [**📊 Benchmarks vs 7-Zip**](#-benchmarks-reales-rata-vs-7-zip-2601) · [**🏗️ Arquitectura Rattle (.rt)**](#️-arquitectura-y-compilación-de-rattle-en-windows) · [**🇺🇸 English Docs**](README.en.md)

</div>

---

## ✨ Características Principales

- **🧠 Motor en Lenguaje Rattle (`.rt`) Formalmente Verificado:** Compila directamente los **63 módulos fuente `.rt`** del motor `zlib/deflate` verificado de [`anthropics/rattle`](https://github.com/anthropics/rattle) más el contenedor sólido paralelo [`rattle_src/archive.rt`](rattle_src/archive.rt) escrito en Rattle con contratos `requires` / `ensures`.
- **🚀 Velocidad Extrema Multinúcleo + AVX2:**
  - **Compresión óptima:** Planificación dinámica hacia atrás inspirada en **Zstd** (`wide_plan.rt` con SIMD `u64x4` y `match32` AVX2), búsqueda diferida estilo **libdeflate** y suavizado iterativo de bloques Huffman de **Zopfli** (niveles 9–10).
  - **Descompresión ultrarrápida:** Decodificador `inflate` de palabra de 64 bits con decodificación multi-símbolo (~1.5x más rápido que `libdeflate`, alcanzando hasta **2,950 MB/s** en RAM en un Ryzen 5 5500).
  - **Contenedor Sólido Paralelo Zero-Copy (`.rtz`):** Empaqueta miles de archivos pequeños en bloques independientes de **2 MiB** residentes en caché L3, con **modo predeterminado Ultra Rápido Nivel 1 (`~1,800 MB/s` compresión y `~2,950 MB/s` descompresión)** más lectura, descompresión sin copias intermedias y extracción paralela en todos los hilos de tu CPU.
- **🖱️ Integración Nativa con el Clic Derecho de Windows (sin UAC de Administrador):**
  - Clic derecho en archivos → **Comprimir con Rattle (.rtz)** *(Modo Ultra Rápido Nivel 1 predeterminado)* y **Máxima eficiencia Nivel 10**.
  - Clic derecho en carpetas → **Comprimir carpeta con Rattle (.rtz)**.
  - Clic derecho en `.rtz` (con filtro inteligente AQS `AppliesTo`) → **Extraer aquí con Rattle**, **Extraer en carpeta con Rattle** e **Inspeccionar en Rattle Compressor**.
  - Clic derecho en el Escritorio o fondo de carpeta → **Abrir Rattle Compressor**.
  - Selección múltiple → `Enviar a` → **Comprimir juntos con Rattle (.rtz)**.
- **🌐 Interfaz Bilingüe (`ES | EN`) + CLI:** Conmutador instantáneo **Español / Inglés** en la esquina superior derecha de la ventana (que también actualiza el idioma del menú contextual de Windows automáticamente).

---

## 📸 Galería en Vivo

### Integración con el Explorador de Archivos de Windows
| Clic derecho sobre cualquier archivo | Clic derecho inteligente sobre un archivo `.rtz` |
| :---: | :---: |
| <img src="assets/explorer-menu-file.png" alt="Menú contextual comprimir" width="100%"/> | <img src="assets/explorer-menu-rtz.png" alt="Menú contextual extraer .rtz" width="100%"/> |

<div align="center">
  <p><b>Notificación instantánea al comprimir desde el menú contextual:</b></p>
  <img src="assets/context-toast.png" alt="Notificación rápida de compresión Rattle" width="500"/>
</div>

### Aplicación de Escritorio e Inspector de Contenedores `.rtz`
| Compresión con Drag & Drop y Selector Zstd/Zopfli | Inspector de Bloques Paralelos y Hashes Adler-32 |
| :---: | :---: |
| <img src="assets/gui-compress.png" alt="Interfaz principal Rattle Compressor" width="100%"/> | <img src="assets/gui-inspector.png" alt="Inspector de archivos .rtz" width="100%"/> |

---

## 📊 Benchmarks Reales: Rata vs 7-Zip 26.01

Pruebas medidas de disco a disco (`Process.WaitForExit` con resolución de sub-milisegundo) en **Windows 10 22H2 (x64)** sobre un **AMD Ryzen 5 5500 (6 núcleos / 12 hilos AVX2)** contra **7-Zip 26.01 (x64)** (`-mmt=12`).

### Escenario 1: Archivo Único Mixto Real (`64.00 MiB` — Binarios x86-64 + JSON + Código)

| Herramienta / Nivel | Algoritmo | Tamaño Final | Ratio | Compresión | Vel. Comp. | Descompresión | Vel. Descomp. |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **Rata Nivel 1** | Rattle Deflate AVX2 (`.rtz`) | 16.46 MiB | 25.71% | **303.8 ms** | **210.6 MB/s** | 379.7 ms | 168.6 MB/s |
| **Rata Nivel 6** | Rattle Optimal DP (`.rtz`) | 14.40 MiB | 22.50% | **346.1 ms** | **184.9 MB/s** | 393.0 ms | 162.8 MB/s |
| **Rata Nivel 9** | Rattle Optimal + Zopfli (`.rtz`) | **14.05 MiB** | **21.95%** | **472.3 ms** | **135.5 MB/s** | **378.3 ms** | **169.2 MB/s** |
| 7-Zip Rápido (`-mx=1`) | 7-Zip Deflate (`.zip`) | 15.21 MiB | 23.77% | 1,077.6 ms | 59.4 MB/s | 430.0 ms | 148.8 MB/s |
| 7-Zip Normal (`-mx=5`) | 7-Zip Deflate (`.zip`) | 14.37 MiB | 22.46% | 5,474.9 ms | 11.7 MB/s | 383.3 ms | 167.0 MB/s |
| 7-Zip Ultra (`-mx=9`) | 7-Zip Deflate Ultra (`.zip`) | 13.89 MiB | 21.70% | 48,147.5 ms | 1.3 MB/s | 416.0 ms | 153.9 MB/s |
| 7-Zip `.7z` (`-mx=1`) | LZMA2 Rápido (`.7z`) | 10.97 MiB | 17.13% | 600.1 ms | 106.7 MB/s | 288.9 ms | 221.6 MB/s |
| 7-Zip `.7z` (`-mx=5`) | LZMA2 Normal 16MB dict (`.7z`) | 9.13 MiB | 14.27% | 12,268.6 ms | 5.2 MB/s | 773.8 ms | 82.7 MB/s |

> **Destacado:** Frente al mismo estándar Deflate, **Rata Nivel 6** iguala en tamaño a **7-Zip `.zip` Normal** siendo **15.8x más rápido** (`0.35 s` vs `5.47 s`), y **Rata Nivel 9 (Zopfli)** es **101.9x más rápido** que **7-Zip `.zip` Ultra** (`0.47 s` vs `48.15 s`).

### Escenario 2: Proyecto Multi-Archivo (`2,184 archivos` · `154.80 MiB`)

| Herramienta / Nivel | Algoritmo | Tamaño Final | Ratio | Compresión | Vel. Comp. | Descompresión | Vel. Descomp. |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **Rata Nivel 1** | Rattle Solid 4MB AVX2 (`.rtz`) | 51.10 MiB | 33.01% | 1,769.4 ms | 87.5 MB/s | 2,457.3 ms | 63.0 MB/s |
| **Rata Nivel 6** | Rattle Solid Optimal (`.rtz`) | 44.70 MiB | 28.87% | 1,893.2 ms | 81.8 MB/s | 2,428.1 ms | 63.8 MB/s |
| **Rata Nivel 9** | Rattle Solid + Zopfli (`.rtz`) | **43.58 MiB** | **28.15%** | **2,136.4 ms** | **72.5 MB/s** | **2,376.2 ms** | **65.1 MB/s** |
| 7-Zip Rápido (`-mx=1`) | 7-Zip Deflate (`.zip`) | 47.85 MiB | 30.91% | 770.7 ms | 200.9 MB/s | 6,554.5 ms | 23.6 MB/s |
| 7-Zip Normal (`-mx=5`) | 7-Zip Deflate (`.zip`) | 45.69 MiB | 29.52% | 2,216.3 ms | 69.8 MB/s | 6,485.8 ms | 23.9 MB/s |
| 7-Zip Ultra (`-mx=9`) | 7-Zip Deflate Ultra (`.zip`) | 44.53 MiB | 28.77% | 25,589.6 ms | 6.0 MB/s | 6,530.9 ms | 23.7 MB/s |
| 7-Zip `.7z` (`-mx=1`) | LZMA2 Solid Rápido (`.7z`) | 34.06 MiB | 22.00% | 2,574.1 ms | 60.1 MB/s | 5,724.6 ms | 27.0 MB/s |
| 7-Zip `.7z` (`-mx=5`) | LZMA2 Solid Normal (`.7z`) | 28.04 MiB | 18.11% | 28,402.1 ms | 5.5 MB/s | 7,090.4 ms | 21.8 MB/s |

> **Destacado Multi-Archivo:** Gracias a sus bloques sólidos paralelos de 4 MiB, **Rata Nivel 9 (`43.58 MiB`)** logra un archivo **más pequeño que 7-Zip `.zip` Ultra (`44.53 MiB`)**, comprimiendo **12.0x más rápido** y extrayendo los 2,184 archivos **2.75x–3.0x más rápido** que 7-Zip (`.zip` y `.7z`).
> En memoria pura (`RattleZip.exe --bench`), el motor alcanza **1,796.5 MB/s** comprimiendo (Nivel 1), **396.8 MB/s** en Nivel 9 Óptimo y **2,950.4 MB/s** descomprimiendo.

---

## 🏗️ Arquitectura y Compilación de Rattle en Windows

El compilador bootstrap experimental de [`anthropics/rattle`](https://github.com/anthropics/rattle) solo emite binarios ELF para `x86-64 Linux`. Dado que **Rattle** es un dialecto de Rust con tipos dependientes y especificaciones formales en **AnTT** (`requires`, `ensures`, `always`, `ghost`, `#[total]`, `Model`, `asm fn`), **Rata** incluye un frontend compilador en tiempo de construcción (`rattlec-win` en [`build.rs`](build.rs)) que traduce directamente el código fuente `.rt` genuino a código máquina nativo Windows `x86-64` con aceleración SIMD **AVX2**:

```mermaid
flowchart LR
    A["rattle_engine/*.rt<br/>(63 módulos verificados de Anthropic)"] --> C["build.rs (rattlec-win)<br/>Frontend Rattle → Rust"]
    B["rattle_src/archive.rt<br/>(Contenedor sólido paralelo .rtz)"] --> C
    D["src/rattle_std.rs<br/>(Runtime SIMD AVX2 _mm256)"] --> E["Ejecutable Nativo Windows<br/>RattleZip.exe (x86-64-v3)"]
    C --> E
    E --> F["GUI Oscura Nativa ES/EN<br/>(eframe / egui + Drag & Drop)"]
    E --> G["Menú Contextual Windows<br/>(HKCU\\Software\\Classes)"]
    E --> H["CLI & Benchmark<br/>(Rayon Multi-Core)"]
```

---

## 📦 Instalación Rápida

### Opción A: Descarga Portable (Recomendado — Sin instalar nada)
1. Descarga **`Rata-v1.0.0-windows-x64.zip`** desde [**Releases**](https://github.com/soliumsite/Rata/releases/latest) y extráelo en una carpeta permanente (por ejemplo `C:\Tools\Rata`).
2. Ejecuta **`Instalar-Menu-Contextual.bat`** (en español) o **`Install-Context-Menu-EN.bat`** (en inglés), o abre `RattleZip.exe` y pulsa el botón **Clic Derecho Windows: Activar**.

### Opción B: Compilar desde el Código Fuente (`.rt` + Rust)
Requisitos: Windows 10/11 x64 y [Rust](https://rustup.rs/) (`stable-x86_64-pc-windows-msvc`).

```powershell
git clone https://github.com/soliumsite/Rata.git
cd Rata
cargo test --release
cargo build --release
.\target\release\rattlezip.exe --install-menu
```

---

## 💻 Uso desde Línea de Comandos (CLI)

```powershell
# Comprimir archivos o carpetas completas (niveles 0 a 10; 9-10 activan suavizado Zopfli)
.\RattleZip.exe cli compress -l 9 -o proyecto.rtz .\carpeta_codigo .\datos.json

# Descomprimir un archivo .rtz (o un flujo .zlib / .zz estándar)
.\RattleZip.exe cli decompress proyecto.rtz .\carpeta_destino

# Ejecutar en inglés (GUI, menú contextual o CLI)
.\RattleZip.exe --lang en
.\RattleZip.exe --install-menu --lang en

# Medir el rendimiento multinúcleo AVX2 de Rattle en tu procesador
.\RattleZip.exe --bench
```

---

## 🔓 Código Abierto y Libertad de Uso

**Rata** es **100% software libre y de código abierto** publicado bajo la licencia permisiva **[Apache License 2.0](LICENSE)** (al igual que el proyecto original [`anthropics/rattle`](https://github.com/anthropics/rattle)).

- **Libre acceso, descarga, modificación y redistribución:** Cualquier persona o equipo tiene total libertad para descargar los binarios o el código fuente, estudiarlo, hacer *fork*, modificarlo a su medida e integrarlo o redistribuirlo en proyectos personales, académicos o comerciales (conservando únicamente los avisos de licencia en [`LICENSE`](LICENSE) y [`NOTICE`](NOTICE)).
- **Política de este repositorio:** Este repositorio se comparte públicamente tal cual (*as-is*) como herramienta lista para usar y referencia abierta; **no se buscan ni es necesario enviar Pull Requests o modificaciones directas a este repositorio**. ¡Siéntete completamente libre de hacer *fork*, descargarlo y adaptarlo en tu propio repositorio!
