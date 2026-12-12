# krita-pigment-kernels (Rust, optional)

Zero-dependency Rust kernels for Krita's pigment library, built **only**
when CMake option `KRITA_RUST_KERNELS=ON` (default OFF). If `cargo` is
missing, CMake warns and the build falls back to pure C++ — stock Krita
builds are unaffected.

Status in Krita-Rewrite: the F32->U8/U16 conversion kernel is wired into
`KoScaleColorConversionTransformation` (guarded by `KRITA_HAVE_RUST_KERNELS`);
Over and mix-two kernels are implemented and unit-tested here, ready to be
wired into their C++ call sites once benchmarked on the target machine
(i3-5005U). A kernel that is not at least ~20% faster than the existing
C++ path on that machine gets dropped (the C++ fallback stays regardless).

Build/test standalone (CI does this before the full Krita build):

    cargo test --manifest-path libs/pigment/rust-kernels/Cargo.toml

Windows CI (llvm-mingw / GNU target) builds with
`--target x86_64-pc-windows-gnu`; see `.github/workflows/build-windows.yml`.
