# Third-party notices

This repository includes third-party code and assets. Each entry records the
upstream source, its license, and the commit or version it was taken from.

| Source                                            | License    | Taken from                         | Included as                                                                                                                                                       |
| ------------------------------------------------- | ---------- | ---------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Open Design (via ZCode `design-plugin`)           | Apache-2.0 | `design-resources/craft/*` (0.8.0) | `docs/design/craft/*` — design craft rules, unmodified                                                                                                            |
| Open Design (via ZCode `design-plugin`)           | Apache-2.0 | `skills/design/scripts/*` (0.8.0)  | `scripts/design-lint/*` — token lint tooling, importer split into modules                                                                                         |
| Oh My Pi (`omp-rpc`)                              | MIT        | `sdk/rust/omp-rpc` @ `f8e5b80a`    | `crates/vendor/omp-rpc/` — official Rust RPC client                                                                                                               |
| alphamerics `liquid-glass`                        | MIT        | GitHub @ `50ee08e5`                | Cargo git dependency (Windows-only) — native D3D11 glass surface                                                                                                  |
| guanmo-ai `ui-moments`                            | MIT        | GitHub `main` (2026-12-10)         | 按钮 pill、标签切换、开关墨水扩散、纸飞机发送、长按确认、下载环、呼吸球、水波进度动效配方改写（未复制源码文件）                                                   |
| Jakub Antalik `thinking-orbs`（Schoolees 改编版） | MIT        | GitHub @ `c5f4c35`                 | `apps/desktop/src/features/expression/ui/engine/core-shape.ts` 的 Fibonacci 球面方向与 yaw/tilt 投影、`frame-loop.ts` 的可见性/DPR/清理纪律改写（未复制源码文件） |
| Alexis Munoz `voiceorbs`                          | MIT        | GitHub @ `8b27999`                 | 状态切换权重混合与 ref 驱动帧循环的思路改写（`agent-core.tsx`），未复制源码文件                                                                                   |
| Hyph-M `tauri-plugin-snap-layout`                 | MIT        | crates.io 1.0.9                    | Cargo dependency (Windows-only) — Win11 Snap Layout on custom title bar                                                                                           |

Rules (see `CONTRIBUTING.md`):

- Third-party code is included unmodified and lives under `crates/vendor/` or
  equivalent vendor locations; it is never edited in place.
- `crates/vendor/omp-rpc/` is the official OMP Rust RPC client, MIT, taken from
  `can1357/oh-my-pi` commit `f8e5b80a` (`sdk/rust/omp-rpc`). See
  `docs/process/adr/0005-vendor-official-rust-rpc-client.md`.
  `src/` is byte-identical to upstream. The only changes are in `Cargo.toml`:
  the trailing `[workspace]` stanza is removed (it made the crate its own
  workspace root and so refused to join ours), a `[lints]` table keeps our
  `unsafe_code = "forbid"` / `-D warnings` policy from applying to an
  unmodified copy, and the three integration tests that spawn a real `omp` are
  gated behind an `integration` feature (`tests/` do not compile upstream
  either: they reference `libc` without declaring it).
  The upstream MIT licence text is copied verbatim to `crates/vendor/omp-rpc/LICENSE`.
- `alphamerics/liquid-glass` (MIT) is consumed as a Cargo **git dependency pinned
  to an exact commit** (`50ee08e5e80d41a89f87991e538207fa7d277258`) rather than
  vendored: the crate is 13 200 lines of Windows-only Win32/D3D11/HLSL code and
  is still changing. It is declared under
  `[target.'cfg(windows)'.dependencies]`, so it is never compiled on macOS or
  Linux. `crates/glass-broker/` is our own trampoline binary that calls
  `liquid_glass::broker::run()`; it is original code, not a copy of upstream.
  See `docs/process/adr/0011-native-liquid-glass-surface.md`.
- The design craft rules and lint tooling above are vendored under
  `docs/design/` and `scripts/design-lint/`; see `docs/design/attribution.md`.
  OKLCH support is added by our own wrapper `scripts/design-lint-oklch.mjs`,
  which calls the upstream modules. The original Tailwind parser from
  import-design-system.mjs has been moved to tailwind-theme.mjs with
  its Apache-2.0 attribution and a regression test.
- Runtime dependencies (npm / cargo) are not listed here; their licenses are
  covered by their own distribution terms.
- `tauri-plugin-snap-layout` (MIT, crates.io `1.0.9`, Windows-only) is consumed as a
  pinned Cargo dependency, not vendored: it owns the `unsafe` Win32 hit-test
  overlay that keeps the Win11 Snap Layout flyout on a self-drawn maximize
  button (issue #9), so the workspace's own crates stay `unsafe_code = "forbid"`.

## Aider tree-sitter tag queries (repo-map)

- `crates/repo-map/queries/{rust,javascript,python}-tags.scm` are copied from the
  Aider project (https://github.com/Aider-AI/aider), licensed under the Apache
  License 2.0. Copyright: the Aider contributors. The upstream license text is
  kept at `.research/aider/LICENSE.txt` locally; the queries are used by
  `minds-repo-map` to extract symbol definitions and references.
