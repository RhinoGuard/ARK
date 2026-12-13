# ARK KDF Fuzzing Harness

**Status:** API-connected targets, bounded CI smoke runs, and a 30-minute-per-target sustained fuzz campaign ([Run #45792917582](https://github.com/RhinoGuard/ARK/actions/runs/45792917582)) are validated on the staged candidate. Sustained fuzzing demonstrates panic-free/memory-safe boundary behavior on exercised inputs only; it is not cryptographic proof or exhaustive assurance.

This package invokes the actual public `ark-crypto` KDF APIs. It does not simulate the validation logic locally.

## Targets

- `fuzz_argon2id` calls `Argon2idConfig::new` with arbitrary `u32` bounds (without allocating memory), then exercises `Argon2Salt::from_slice`, `derive_kek`, and `derive_kek_with_salt` across `0..=80` byte salts and `0..=1050` byte passwords under bounded valid profiles (`MIN_MEMORY_KIB` = 16 MiB, `1..=2` iterations, `DEFAULT_LANES`).
- `fuzz_hkdf` calls `HkdfContext::parse` (`0..=257` bytes), `HkdfIkm::from_slice` (`0..=1024` bytes), and `derive_purpose_subkey` across all six registered `HkdfKeyPurpose` variants with both `salt = None` and `salt = Some(0..=127 B)`.

The fuzz targets are robustness tests for the current public API. They do not prove entropy or provenance of IKM, cryptographic correctness, absence of vulnerabilities, or correctness of future key hierarchy behavior. The committed smoke corpus includes one valid-shaped Argon2id password/salt input and one 32-byte HKDF IKM seed so the fuzzer can reach the valid derivation paths early.

## Prerequisites

Install a nightly Rust toolchain and `cargo-fuzz`. Run from the repository root:

```bash
cargo +nightly fuzz run fuzz_argon2id -- -max_total_time=20 -max_len=1152 -rss_limit_mb=1024 -timeout=10
cargo +nightly fuzz run fuzz_hkdf -- -max_total_time=20 -max_len=1152 -rss_limit_mb=1024 -timeout=10
```

The Argon2id target uses the current minimum production memory cost (16 MiB) and one fixed low-cost profile. This is intentionally resource-bounded, but each successful input still performs real Argon2id work; choose a bounded duration appropriate to the machine.

## CI smoke workflow

`.github/workflows/kdf-fuzz-smoke.yml` installs nightly Rust and `cargo-fuzz`, checks the standalone package, compiles both targets, then runs each with a 20-second bounded smoke budget, a 1 GiB RSS limit, and a 10-second per-input timeout. It uploads any generated corpus/artifacts. This is a smoke test, not a sustained fuzz campaign.

## Evidence discipline

The dedicated workflow has executed successfully on the latest PR #26 head. The latest run and exact toolchain/corpus evidence are recorded below. This establishes only bounded smoke execution; before security acceptance, perform a longer owner-reviewed fuzz session and record exact commit SHA, Rust/nightly version, cargo-fuzz version, command, duration, corpus, coverage, crash count, and triage outcome. Convert every discovered crash into a minimized regression test before acceptance.


## Recorded smoke evidence

Three clean bounded smoke runs are now recorded. The latest and canonical repeat is [KDF fuzz smoke #10](https://github.com/RhinoGuard/ARK/actions/runs/44624894126) on current candidate head `076c84082a6259b9c1c724327bdc32ba614581b8`; earlier successful runs #4 and #7 are retained as repeat samples.

- Environment: GitHub-hosted Ubuntu runner.
- Toolchain: `rustc 1.102.0-nightly (65ce8611f 2026-11-18)`; `cargo 1.102.0-nightly (f93c676e3 2026-11-15)`; `cargo-fuzz 0.13.2`.
- Both target formatting and compilation passed; both targets exited successfully; no crash was reported; artifact upload succeeded.

| Target | Bounded duration | Executions | Final libFuzzer counters | Peak RSS |
|---|---:|---:|---:|---:|
| `fuzz_argon2id` | 21 s | 428 | `cov: 338`, `ft: 348`, corpus 9 / 137 B | 330 MiB |
| `fuzz_hkdf` | 21 s | 2,718,772 | `cov: 101`, `ft: 115`, corpus 25 / 1,919 B | 466 MiB |

Commands used `-max_total_time=20`, `-rss_limit_mb=1024`, a 10-second per-input timeout, and target-specific maximum input lengths (1,040 bytes for Argon2id; 1,024 bytes for HKDF on the earlier PR #26 harness; updated to 1,152 bytes in PR #39 for the expanded harnesses). The observed wall-time is 21 seconds per target due to libFuzzer's stop/report boundary.

The uploaded artifact is [`kdf-fuzz-smoke-d8fe9afbb3f9d2299cafde0cbb390f5c0b4f4188`](https://github.com/RhinoGuard/ARK/actions/runs/44624894126/artifacts/14579133051), SHA-256 `2d80c6fa8c221d41b1705dffd5bcbc032a604d7127fc8ef0e3d80ac910dff210`.

These are three 20-second smoke samples, not a sustained campaign, cross-platform fuzz results, cryptographic proof, or assurance that no latent crash exists. Retain the original run logs and artifact as the reproducibility record.

## Recorded sustained fuzz evidence (`.github/workflows/kdf-fuzz-sustained.yml`)

A 30-minute-per-target sustained campaign was executed in [KDF sustained fuzz validation — Run #45792917582](https://github.com/RhinoGuard/ARK/actions/runs/45792917582) on commit `1b935a7226ec96d2a6e28f834d8e5d01af0edc94` (`ubuntu-latest` Linux x86_64, `rustc 1.102.0-nightly`, `cargo-fuzz 0.13.2`, `-max_total_time=1800 -rss_limit_mb=1024 -max_len=1152 -timeout=10`):

| Target | Wall-Clock Duration | Executions | Final libFuzzer counters | Peak RSS | Crashes |
|---|---:|---:|---|---:|---:|
| `fuzz_argon2id` | 1,801 s | 94,543 | `cov: 388`, `ft: 435`, corpus 47 / 3,110 B | 333 MiB | 0 |
| `fuzz_hkdf` | 1,801 s | 254,841,152 | `cov: 106`, `ft: 123`, corpus 28 / 2,556 B | 531 MiB | 0 |

See `docs/reviews/A07_SECURITY_VALIDATION_REPORT.md` for retained artifact links, SHA-256 hashes, and explicit scope limitations.
