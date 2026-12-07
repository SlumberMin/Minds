# Third-party notices

This repository includes third-party code and assets. Each entry records the
upstream source, its license, and the commit or version it was taken from.

| Source                                  | License    | Taken from                         | Included as                                              |
| --------------------------------------- | ---------- | ---------------------------------- | -------------------------------------------------------- |
| Open Design (via ZCode `design-plugin`) | Apache-2.0 | `design-resources/craft/*` (0.8.0) | `docs/design/craft/*` — design craft rules, unmodified   |
| Open Design (via ZCode `design-plugin`) | Apache-2.0 | `skills/design/scripts/*` (0.8.0)  | `scripts/design-lint/*` — token lint tooling, unmodified |

Rules (see `CONTRIBUTING.md`):

- Third-party code is included unmodified and lives under `crates/vendor/` or
  equivalent vendor locations; it is never edited in place.
- The first Rust vendor entry is expected in Phase 1: the official OMP Rust RPC
  client (`sdk/rust/omp-rpc`, MIT) — see `docs/process/adr/0005-vendor-official-rust-rpc-client.md`.
- The design craft rules and lint tooling above are vendored under
  `docs/design/` and `scripts/design-lint/`; see `docs/design/ATTRIBUTION.md`.
  OKLCH support is added by our own wrapper `scripts/design-lint-oklch.mjs`,
  which imports the vendored modules without changing them.
- Runtime dependencies (npm / cargo) are not listed here; their licenses are
  covered by their own distribution terms.
