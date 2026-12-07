# Third-party notices

This repository includes third-party code and assets. Each entry records the
upstream source, its license, and the commit or version it was taken from.

| Source                                  | License    | Taken from                         | Included as                                              |
| --------------------------------------- | ---------- | ---------------------------------- | -------------------------------------------------------- |
| Open Design (via ZCode `design-plugin`) | Apache-2.0 | `design-resources/craft/*` (0.8.0) | `docs/design/craft/*` — design craft rules, unmodified   |
| Open Design (via ZCode `design-plugin`) | Apache-2.0 | `skills/design/scripts/*` (0.8.0)  | `scripts/design-lint/*` — token lint tooling, unmodified |
| Oh My Pi (`omp-rpc`)                    | MIT        | `sdk/rust/omp-rpc` @ `ade4d525`    | `crates/vendor/omp-rpc/` — official Rust RPC client      |

Rules (see `CONTRIBUTING.md`):

- Third-party code is included unmodified and lives under `crates/vendor/` or
  equivalent vendor locations; it is never edited in place.
- `crates/vendor/omp-rpc/` is the official OMP Rust RPC client, MIT, taken from
  `can1357/oh-my-pi` commit `ade4d525` (`sdk/rust/omp-rpc`). See
  `docs/process/adr/0005-vendor-official-rust-rpc-client.md`.
  `src/` is byte-identical to upstream. The only changes are in `Cargo.toml`:
  the trailing `[workspace]` stanza is removed (it made the crate its own
  workspace root and so refused to join ours), a `[lints]` table keeps our
  `unsafe_code = "forbid"` / `-D warnings` policy from applying to an
  unmodified copy, and the three integration tests that spawn a real `omp` are
  gated behind an `integration` feature (`tests/` do not compile upstream
  either: they reference `libc` without declaring it).
  The upstream MIT licence text is copied verbatim to `crates/vendor/omp-rpc/LICENSE`.
- The design craft rules and lint tooling above are vendored under
  `docs/design/` and `scripts/design-lint/`; see `docs/design/ATTRIBUTION.md`.
  OKLCH support is added by our own wrapper `scripts/design-lint-oklch.mjs`,
  which imports the vendored modules without changing them.
- Runtime dependencies (npm / cargo) are not listed here; their licenses are
  covered by their own distribution terms.
