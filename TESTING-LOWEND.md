# Testing Krita-Rewrite on a low-end laptop

## 1. Get the build

GitHub Actions run (branch `lowend-optimizations`, workflow
"Build Windows (Krita-Rewrite)") → Artifacts →
`krita-windows-lowend-optimizations-<sha>` → download zip → extract
anywhere → run `krita.exe` from the extracted folder. The artifact also
contains `lowend-verification.txt` proving the zip was built from the
patched low-end source (commit SHA + setting checks all `True`).

## 2. Make sure the low-end defaults actually apply

Patched defaults are ignored if your old `%APPDATA%\krita\kritarc`
already stores stock values. Pick one:

- **Clean test (recommended):** quit Krita, rename
  `%APPDATA%\krita\kritarc` to `kritarc.bak`, launch Krita-Rewrite.
  Fresh config = patched defaults (12% memory, 30 undo, 2 threads,
  bilinear GL, no mipmaps, animation bg-cache off).
- **Keep settings:** merge the keys from
  `lowend-preset/kritarc-lowend-keys.txt` into the top of your kritarc.

## 3. Test script (Task Manager open, Details tab, sort by Memory)

1. New document 2480×3508 (default) — note Krita RAM at idle
   (expect a few hundred MB, **not** ~1-4 GB).
2. Paint hard for 2 minutes: big round brush, scrub back and forth,
   zoom in/out. Note peak RAM and whether strokes stay responsive.
3. Add 3-4 layers, paint on each. Stock Krita climbs toward its
   50%-of-RAM (4 GB) tile cap; Krita-Rewrite is capped at
   12% (~1 GB on 8 GB machines) and swaps undo tiles to disk instead.
4. Leave it idle 30 s with a still image open: CPU should sit at
   **~0%**. (Open an animation document: background cache rendering is
   off by default, so it should also stay ~0% idle.)
5. Undo a bunch of strokes: history stops at 30 steps by design.

## 4. Report back

Canvas size + layers + colour depth, peak RAM (Task Manager), idle CPU %,
and whether painting felt smooth. That tells us if the <1 GB / <5% idle
targets hold on real hardware — CI only proves it compiles.
