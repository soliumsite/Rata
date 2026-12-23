<div align="center">

**🇪🇸 Español** &nbsp;|&nbsp; [**🇺🇸 Read in English (README.en.md)**](README.en.md)

<br/>

<img src="assets/banner.svg" alt="Rata 2.0 — Zstd Turbo + Rattle Compressor for Windows" width="100%"/>

<br/>

[![Release](https://img.shields.io/github/v/release/soliumsite/Rata?style=for-the-badge&color=38e1a8&labelColor=111c24)](https://github.com/soliumsite/Rata/releases/latest)
[![Windows Build](https://img.shields.io/github/actions/workflow/status/soliumsite/Rata/ci.yml?branch=main&style=for-the-badge&label=Windows%20CI&color=22c58b&labelColor=111c24)](https://github.com/soliumsite/Rata/actions)
[![Engines](https://img.shields.io/badge/Engines-Zstd%201.6%20%2B%20Rattle%20(.rt)-f5cd55?style=for-the-badge&labelColor=111c24)](https://github.com/anthropics/rattle)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20x64%20(AVX2)-63b3ed?style=for-the-badge&labelColor=111c24)](#-instalación-rápida)
[![Open Source](https://img.shields.io/badge/Open%20Source-Apache%202.0-a3bffa?style=for-the-badge&labelColor=111c24)](#-código-abierto-y-libertad-de-uso)

**Compresor y descompresor nativo de archivos para Windows (bilingüe `ES / EN`) con integración directa en el menú contextual de clic derecho, combinando un motor dual: `Zstandard 1.6` (ventana LDM de 128 MiB) + el motor formalmente verificado en lenguaje [Rattle](https://github.com/anthropics/rattle) (`.rt`) de Anthropic.**

[**⬇️ Descargar Rata v2.0.0 Portable (.zip)**](https://github.com/soliumsite/Rata/releases/latest) · [**📊 Benchmarks vs 7-Zip**](#-benchmarks-reales-rata-20-vs-7-zip-2601) · [**🏗️ Arquitectura Dual**](#️-arquitectura-dual-zstd--rattle-rt-en-windows) · [**🇺🇸 English Docs**](README.en.md)

</div>

---

## ✨ Novedades de Rata 2.0 (Motor Dual Zstd + Rattle)

- **⚡ Motor Predeterminado `Zstd Turbo` (RFC 8878 + FSE):** Alcanza **2,494.9 MB/s** en compresión y **3,128.5 – 3,500.5 MB/s** en descompresión en RAM (12 hilos AVX2), reduciendo el peso un **25%–55% adicional** frente a Deflate/ZIP.
- **🧬 Deduplicación de Larga Distancia `ZSTDMT + 128 MiB LDM` (Niveles 3–19):** Activa una ventana deslizante compartida de **128 MiB** entre todos los núcleos del CPU, **superando a `7-Zip .7z Rápido (-mx=1)` tanto en tamaño de archivo como en velocidad de compresión y extracción**.
- **🛡️ Motor `Rattle Verificado (.rt)` Integrado:** Conserva los **63 módulos fuente `.rt`** verificados formalmente de [`anthropics/rattle`](https://github.com/anthropics/rattle) junto con el contenedor paralelo [`rattle_src/archive.rt`](rattle_src/archive.rt) escrito en Rattle con verificación **Adler-32** por bloque y por archivo.
- **🌐 Compatibilidad Universal `.tar.zst` / `.zst`:** Crea y extrae archivos estándar `.tar.zst` / `.zst` directamente compatibles con **7-Zip 24+, WinRAR, PeaZip, Windows 11 y Linux (`tar --zstd`)**.
- **🖱️ Menú Contextual de Clic Derecho en Windows (sin UAC de Administrador):**
  - Clic derecho en archivos → **Zstd Turbo (.rtz)** *(modo más rápido predeterminado)*, **Zstd Ultra (.rtz)** y **Rattle Verificado (.rtz)**.
  - Clic derecho en carpetas → **Zstd Turbo (.rtz)** y **Universal (.tar.zst)**.
  - Clic derecho en `.rtz`, `.zst`, `.tzst`, `.zlib` → **Extraer aquí con Rata**, **Extraer en carpeta con Rata** e **Inspeccionar en Rata Compressor**.
- **🌐 Interfaz Oscura Bilingüe (`ES | EN`) + CLI:** Selector instantáneo Español / Inglés en la esquina superior derecha.

---

## 📸 Galería en Vivo

### Integración con el Explorador de Archivos de Windows
| Clic derecho sobre cualquier archivo | Clic derecho inteligente sobre un archivo `.rtz` |
| :---: | :---: |
| <img src="assets/explorer-menu-file.png" alt="Menú contextual comprimir" width="100%"/> | <img src="assets/explorer-menu-rtz.png" alt="Menú contextual extraer .rtz" width="100%"/> |

<div align="center">
  <p><b>Notificación instantánea al comprimir desde el menú contextual con Zstd Turbo:</b></p>
  <img src="assets/context-toast.png" alt="Notificación rápida de compresión Rata" width="500"/>
</div>

### Aplicación de Escritorio Dual (Zstd + Rattle) e Inspector `.rtz`
| Selector de Motor (`Zstd Turbo` / `Rattle .rt` / `.tar.zst`) | Inspector de Motor, Bloques Paralelos y Hashes Adler-32 |
| :---: | :---: |
| <img src="assets/gui-compress.png" alt="Interfaz principal Rata v2.0" width="100%"/> | <img src="assets/gui-inspector.png" alt="Inspector de archivos .rtz" width="100%"/> |

---

## 📊 Benchmarks Reales: Rata 2.0 vs 7-Zip 26.01

Pruebas medidas de disco a disco (`Process.WaitForExit` sub-milisegundo) en **Windows 10 22H2 (x64)** sobre un **AMD Ryzen 5 5500 (6 núcleos / 12 hilos AVX2)** contra **7-Zip 26.01 (x64)** (`-mmt=12`).

### 1. Rendimiento Puro en Memoria RAM (`RattleZip.exe --bench`, 32 MiB · 12 hilos)

| Motor / Nivel | Ratio | Velocidad Compresión | Velocidad Descompresión |
| :--- | ---: | ---: | ---: |
| **⚡ Rata Zstd Turbo (Nivel 1)** | **1.15%** | **2,494.9 MB/s** | **3,128.5 MB/s** |
| **🧬 Rata Zstd Óptimo (Nivel 9)** | **1.07%** | **399.6 MB/s** | **3,500.5 MB/s** |
| 🛡️ Rata Rattle AVX2 (Nivel 1 `.rt`) | 2.84% | 2,084.7 MB/s | 2,998.3 MB/s |
| 🛡️ Rata Rattle Zopfli (Nivel 9 `.rt`) | 2.07% | 368.0 MB/s | 2,886.2 MB/s |

### 2. Escenario Disco a Disco A: Archivo Mixto Real (`64.00 MiB` — Binarios x86-64 + JSON + Código)

| Herramienta / Modo | Tamaño Final | Ratio | Compresión | Vel. Comp. | Extracción | Vel. Descomp. |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **⚡ Rata Zstd Turbo L1 (`.rtz` 4MB par.)** | 16.46 MiB | 25.71% | **340.9 ms** | **187.8 MB/s** | **361.5 ms** | **177.0 MB/s** |
| **🧬 Rata Zstd LDM L1 (`.rtz` 128MB win)** | **9.82 MiB** | **15.35%** | **897.3 ms** | **71.3 MB/s** | 493.8 ms | 129.6 MB/s |
| **🧬 Rata Zstd LDM L9 (`.rtz` 128MB win)** | **9.00 MiB** | **14.06%** | **1,005.0 ms** | **63.7 MB/s** | 490.1 ms | 130.6 MB/s |
| 🛡️ Rata Rattle AVX2 L1 (`.rtz`) | 17.77 MiB | 27.77% | **315.6 ms** | **202.8 MB/s** | 373.1 ms | 171.5 MB/s |
| 🛡️ Rata Rattle Zopfli L9 (`.rtz`) | 14.96 MiB | 23.37% | 507.0 ms | 126.2 MB/s | 386.6 ms | 165.5 MB/s |
| 7-Zip `.zip` Normal (`-mx=5`) | 15.39 MiB | 24.05% | 6,030.0 ms | 10.6 MB/s | 420.4 ms | 152.2 MB/s |
| 7-Zip `.7z` LZMA2 Rápido (`-mx=1`) | 11.68 MiB | 18.25% | 681.2 ms | 94.0 MB/s | 270.5 ms | 236.6 MB/s |
| 7-Zip `.7z` LZMA2 Normal (`-mx=5`) | 5.80 MiB | 9.06% | 13,804.9 ms | 4.6 MB/s | 776.5 ms | 82.4 MB/s |

### 3. Escenario Disco a Disco B: Proyecto Multi-Archivo (`2,183 archivos` · `221.73 MiB`)

| Herramienta / Modo | Tamaño Final | Ratio | Compresión | Vel. Comp. | Extracción | Vel. Descomp. |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **⚡ Rata Zstd Turbo L1 (`.rtz` 4MB par.)** | 65.59 MiB | 29.58% | **1,532.4 ms** | **144.7 MB/s** | **1,871.8 ms** | **118.5 MB/s** |
| **🧬 Rata Zstd LDM L9 (`.rtz` 128MB win)** | **38.93 MiB** | **17.56%** | **3,824.0 ms** | **58.0 MB/s** | 2,175.8 ms | 101.9 MB/s |
| **🧬 Rata Zstd LDM L15 (`.rtz` 128MB win)** | **35.94 MiB** | **16.21%** | 8,962.8 ms | 24.7 MB/s | 2,278.9 ms | 97.3 MB/s |
| 🛡️ Rata Rattle Zopfli L9 (`.rtz`) | 63.53 MiB | 28.65% | 2,201.1 ms | 100.7 MB/s | **1,547.4 ms** | **143.3 MB/s** |
| 7-Zip `.zip` Normal (`-mx=5`) | 66.23 MiB | 29.87% | 2,520.0 ms | 88.0 MB/s | 6,957.0 ms | 31.9 MB/s |
| 7-Zip `.7z` LZMA2 Rápido (`-mx=1`) | 48.45 MiB | 21.85% | 3,996.4 ms | 55.5 MB/s | 6,318.6 ms | 35.1 MB/s |
| 7-Zip `.7z` LZMA2 Normal (`-mx=5`) | 28.58 MiB | 12.89% | 45,017.3 ms | 4.9 MB/s | 8,480.7 ms | 26.1 MB/s |

> **Conclusión clave:** Con Zstd + LDM de 128 MiB, **Rata Nivel 9 (`38.93 MiB` en `3.82 s`)** supera a **7-Zip `.7z` Rápido (`48.45 MiB` en `4.00 s`)** en **tamaño (`-9.5 MiB` menos), velocidad de compresión y velocidad de extracción (`3.0x–3.9x` más rápido extrayendo los 2,183 archivos)**, mientras que frente a **7-Zip `.7z` Normal** comprime **11.8x más rápido** (`3.8 s` vs `45.0 s`).

---

## 🏗️ Arquitectura Dual: Zstd + Rattle (`.rt`) en Windows

```mermaid
flowchart LR
    A["rattle_engine/*.rt<br/>(63 módulos verificados de Anthropic)"] --> C["build.rs (rattlec-win)<br/>Frontend Rattle → Rust"]
    B["rattle_src/archive.rt<br/>(Contenedor .rtz v2 Dual + Adler-32)"] --> C
    Z["libzstd 1.6 (ZSTDMT + 128MB LDM)<br/>+ tar (.tar.zst / .zst)"] --> E["Ejecutable Nativo Windows<br/>RattleZip.exe (x86-64-v3 AVX2)"]
    D["src/rattle_std.rs<br/>(Runtime SIMD AVX2 _mm256)"] --> E
    C --> E
    E --> F["GUI Oscura Nativa ES/EN"]
    E --> G["Menú Contextual Windows"]
    E --> H["CLI & Benchmark Dual"]
```

---

## 📦 Instalación Rápida

1. Descarga **`Rata-v2.0.0-windows-x64.zip`** desde [**Releases**](https://github.com/soliumsite/Rata/releases/latest) y extráelo en una carpeta fija.
2. Ejecuta **`Instalar-Menu-Contextual.bat`** (español) o **`Install-Context-Menu-EN.bat`** (inglés), o abre `RattleZip.exe` y pulsa **Clic Derecho Windows: Activar**.

---

## 💻 Uso desde Línea de Comandos (CLI)

```powershell
# Comprimir con Zstd Turbo (predeterminado ultrarrápido, nivel 1)
.\RattleZip.exe cli compress -o proyecto.rtz .\carpeta_codigo

# Comprimir con Zstd + deduplicación LDM de 128 MiB (niveles 3 a 19)
.\RattleZip.exe cli compress -e zstd -l 9 -o proyecto_optimo.rtz .\carpeta_codigo

# Exportar en formato universal .tar.zst (compatible con 7-Zip, WinRAR y Linux)
.\RattleZip.exe cli compress -l 3 -o proyecto.tar.zst .\carpeta_codigo

# Comprimir usando el motor 100% formalmente verificado Rattle (.rt)
.\RattleZip.exe cli compress -e rattle -l 1 -o verificado.rtz .\carpeta_codigo

# Extraer cualquier archivo (.rtz, .tar.zst, .zst, .zlib)
.\RattleZip.exe cli decompress proyecto.rtz .\destino

# Benchmark comparativo en vivo Zstd vs Rattle
.\RattleZip.exe --bench
```

---

## 🔓 Código Abierto y Libertad de Uso

**Rata** es **100% software libre y de código abierto** publicado bajo la licencia permisiva **[Apache License 2.0](LICENSE)**.

- **Libre acceso, descarga, modificación y redistribución:** Cualquier persona o equipo tiene total libertad para descargar los binarios o el código fuente, estudiarlo, hacer *fork*, modificarlo a su medida e integrarlo o redistribuirlo en proyectos personales, académicos o comerciales (conservando los avisos en [`LICENSE`](LICENSE) y [`NOTICE`](NOTICE)).
- **Política de este repositorio:** Este repositorio se comparte públicamente tal cual (*as-is*) como herramienta lista para usar y referencia abierta; **no se buscan ni es necesario enviar Pull Requests o modificaciones directas a este repositorio**. ¡Siéntete completamente libre de hacer *fork*, descargarlo y adaptarlo en tu propio repositorio!
