# Krita-Rewrite — low-end optimisation branch

Fork of KDE Krita (`kde/krita`) optimised for low-end laptops
(reference machine: Intel i3-5005U, 2 physical cores, 8 GB RAM, Intel HD 5500,
small disk). The Windows `.exe`/`.zip` is built **only on GitHub Actions**
(`.github/workflows/build-windows.yml`) — never on the developer machine.

Goals: Krita process well under the stock ~4 GB RAM (target <1 GB for typical
2000–4000 px painting), ~0% idle CPU, smooth brush strokes on 2 cores.

## Why stock Krita eats ~4 GB (10-subagent audit summary)

| # | Subsystem | Finding | Fix in this branch |
|---|-----------|---------|--------------------|
| 1 | Tile store | Hard limit = 50% RAM = 4096 MiB on 8 GB; working tiles not swapped until ~3584 MiB (`libs/image/kis_image_config.cpp`, `kis_tile_data_swapper_p.h`) | Hard limit 12% + **hard clamp 1024 MiB** for migrated configs; soft limit 8% (keeps ~80 MiB absolute); swap file 4096→1024 MiB, slab 64→16 MiB |
| 2 | Undo | 200 steps × one 64×64 tile copy per touched tile (30 full-canvas strokes ≈ 1 GiB RGBA8) | 200 → **30 steps** |
| 3 | Brush engine | No dab-rate cap (up to ~1250 dabs/s); small brushes regenerate mask every dab (finest cache precision); per-dab allocations (QImage/QPainter, texture composite op, smudge mixer) | Deferred to v2 (see below); compressed tablet events on (below) cuts event CPU |
| 4 | Blending | F32 = 4× U8 RAM (192 MB vs 48 MB per 12 MP layer); HSL modes convert to `double` per pixel incl. `pow/sqrt/atan2`; ~130 ops registered per colorspace; unbounded LCMS transform cache | Rust F32→U8/U16 kernel wired in; default-tab U8/sRGB enforcement deferred to v2 (would change document defaults) |
| 5 | GPU canvas | All GL tiles allocated up-front, no VRAM budget; RGBA16F+mips ≈ 300 MB on HD5500 (shared RAM); 125%/150% Windows scaling silently disables partial updates | Bilinear filter, 0 mipmaps, no PBO texture buffer by default |
| 6 | Config | `useProjections`, animation bg-cache, onion skins (10), autosave 7 min | Onion skins → 2; animation bg-cache **off**; autosave 15 min; LOD on |
| 7 | Color mgmt | ~120 ICC profiles parsed at startup; OCIO/LUT docker +15–35 MB; Histogram/Overview dockers loaded hidden | Deferred to v2 (lazy profile parse, build without OCIO, low-end workspace) |
| 8 | Threading | 4 logical threads on 2 physical cores + global pool; animation populator saturates a core at idle; pool expiry 30 s | Threads default = physical cores (ideal/2); pool `setExpiryTimeout(2000)`; pooler scan floor 100 ms → 1 s; anim bg-cache off |
| 9 | Rust | Pure per-pixel kernels are the safe rewrite surface | `libs/pigment/rust-kernels/`: F32→U8/U16 (wired), Over RGBA8 + mix-two (tested, wiring pending benchmarks). Zero deps, `panic=abort`, C++ fallback, OFF by default |
| 10 | Build | Krita Windows deps are **llvm-mingw UCRT / Clang 21**, not MSVC/Craft | GHA workflow pins llvm-mingw 20251118 (MD5-checked), downloads KDE's prebuilt Qt6/KF6 packages anonymously from invent.kde.org, caches deps+ccache, packages `krita-x64-*.zip` |

Also: freed-tile buffer cache (`SimpleCache`) was unbounded (RSS stuck at
historical peak) — now capped at 128 retained buffers per pixel-size pool.

## Honest limits

- **<1 GB total RSS** is achievable for typical painting after these caps
  (tile store ≤ ~1 GiB worst case, ~200 MiB typical single-layer U8), but a
  6000×4000 **float32** multi-layer document cannot fit in 1 GB by anyone —
  the document data alone exceeds it. The wins above remove the *cache/policy*
  blow-up, not physics.
- **<5% idle CPU**: stock Krita is already ~0% idle for still images; the
  animation background cache was the exception and is now off by default.
- Brush-engine items in row 3 and the GPU texture-budget/LRU code gate
  (row 5) are documented v2 work: they need call-site changes + benchmarks
  on the target laptop, not just defaults.
- Rust speedups are estimates until benchmarked on an i3-5005U; CI runners
  prove correctness/portability only. Kill criterion: <20% faster than the
  C++ path on target hardware ⇒ drop the kernel (fallback stays).

## Building the .exe (GitHub Actions, no local disk)

1. Push to `lowend-optimizations` → smoke run (`only-deps`): fetches KDE
   prebuilt deps, runs `cargo test` for the Rust kernels, warms caches.
2. Actions → *Build Windows (Krita-Rewrite)* → Run workflow on `master`
   with `mode=full` → downloads `krita-x64-<ver>-<sha>.zip` artifact
   (add `build_installers=true` for the NSIS `setup.exe`).
   Cold full build on GitHub's 4-vCPU runners takes hours (Krita has
   ~2,700 C++ files); warm runs with ccache are much faster. Keep the fork
   **public** (private repos get smaller runners).

The developer machine only ever holds a sparse checkout (~130 MB) of the
dirs being patched; delete it any time — everything is on the fork.
