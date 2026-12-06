# Third-party notices

This repository includes third-party code and assets. Each entry records the
upstream source, its license, and the commit or version it was taken from.

| Source     | License | Taken from | Included as |
| ---------- | ------- | ---------- | ----------- |
| (none yet) | —       | —          | —           |

Rules (see `CONTRIBUTING.md`):

- Third-party code is included unmodified and lives under `crates/vendor/` or
  equivalent vendor locations; it is never edited in place.
- The first vendor entry is expected in Phase 1: the official OMP Rust RPC
  client (`sdk/rust/omp-rpc`, MIT) — see `docs/process/adr/0005-vendor-official-rust-rpc-client.md`.
- Runtime dependencies (npm / cargo) are not listed here; their licenses are
  covered by their own distribution terms.
