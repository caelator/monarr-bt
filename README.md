# monarr-bt

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![Rust 1.85+](https://img.shields.io/badge/rust-1.85%2B-orange.svg)](https://www.rust-lang.org)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-brightgreen.svg)](#default-security--compliance-guarantees)

**A memory-safe, BEP-27 fail-closed, high-throughput BitTorrent engine written from first principles in 100% Safe Rust (`#![forbid(unsafe_code)]`).**

---

## Table of Contents

1. [What `monarr-bt` Is](#what-monarr-bt-is)
2. [What It Is For](#what-it-is-for)
3. [Why It Is Superior](#why-it-is-superior)
4. [What It Is NOT](#what-it-is-not)
5. [Default Security & Compliance Guarantees (Software-Locked)](#default-security--compliance-guarantees)
6. [How to Use It (CLI & Rust Library)](#how-to-use-it)
7. [Private Tracker Whitelist Pitch Summary](#private-tracker-whitelist-pitch-summary)
8. [Verification & Audit Commands](#verification--audit-commands)
9. [License](#license)

---

## What `monarr-bt` Is

`monarr-bt` is a standalone, single-binary Rust BitTorrent engine and async library (`monarr_bt`) engineered for private-tracker compliance, predictable multi-gigabit NAS/seedbox throughput, and ultra-low memory overhead. It originated as the native BitTorrent core of the Monarr media automation suite and has been extracted as an independent, self-contained crate with zero external C/C++ BitTorrent runtime dependencies (no `libtorrent-rasterbar`, no OpenSSL, no unsafe FFI).

Key protocol capabilities:
- **Wire & Transport:** TCP + pure-Rust **uTP (BEP-29)** with **LEDBAT** congestion control and bounded 8 MiB buffer budgets, plus **MSE/PE encryption** (Diffie-Hellman U768 + RC4 drop-1024).
- **Metainfo & Integrity:** **BitTorrent v1 (SHA-1)**, **BitTorrent v2 / hybrid (BEP-52 SHA-256 Merkle piece layers & block proofs)**, **BEP-9 (`ut_metadata`)**, **BEP-10 extension protocol**, sequential & first/last-piece prioritization, and per-file priorities (`DoNotDownload` / `Normal` / `High` / `Maximum`) with boundary-piece partfile spillover (`0o600`/`0o700`) and zero unrequested file preallocation.
- **Public Swarm Discovery (Compile-Time Removable):** BEP-5 DHT, BEP-11 PEX, and BEP-14 LSD gated behind both runtime BEP-27 checks **and** a Cargo feature (`bt-public-discovery`) that can be compiled out completely for strict private-only builds.
- **Tracker Protocol & Queuing:** HTTP(S) (`rustls` + `webpki-roots`) and UDP (BEP-15) tracker announces with persistent session keys, exact verified-byte accounting, queue limits, categories, tags, and share-ratio/seed-time evaluation.
- **Zero-Content Storage & Admission Control:** Embedded SQLite (`WAL` + `PRAGMA locking_mode = EXCLUSIVE`, preventing `.db-shm` multi-process corruption), container RSS awareness, and bounded concurrency permits for disk verification.

---

## What It Is For

- **Private-tracker seeding and high-reliability Linux/NAS automation** where a single DHT/PEX/LSD leak, premature `completed` announce, or bloated byte counter can cost a user's account.
- **Memory-constrained containers and NAS hardware** (runs comfortably well below a strict 256 MiB container memory ceiling, with bounded disk/uTP/piece buffers and lock-free atomic telemetry).
- **Embedders building Rust infrastructure** who want a modern `TransferBackend` / `NativeBtEngine` trait implementation without wrapping C++ `libtorrent` across `unsafe` FFI boundaries.
- **Tracker staff & protocol auditors** who want to inspect every line of announce, BEP-27, identity, and piece-accounting logic—and verify invariants offline via deterministic integration tests (`tests/swarm_conformance.rs`).

---

## Why It Is Superior

1. **Structural Memory Safety (`#![forbid(unsafe_code)]`)**: Legacy C++ engines handle untrusted peer wire frames, bencode dictionaries, and DHT packets inside native pointers. `monarr-bt` compiles with `unsafe_code = "forbid"` at the crate and lint level—eliminating buffer overflows, use-after-free, and peer-triggered heap corruption across the entire BitTorrent parser and wire stack (using `rustls` rather than OpenSSL).
2. **Protocol Compliance Is Enforced by Code, Not Checkboxes**: Most clients treat DHT/PEX/LSD, tracker `key=`, `min_interval`, and `User-Agent`/`Peer-ID` as soft preferences that third-party scripts or toggles can bypass. `monarr-bt` hard-locks those invariants inside constructors, protocol state machines, and swarm policy resolvers.
3. **Closed-Loop Performance Optimization**: Built-in **EFT straggler preemption**, pipeline depth clamping, slow-peer turnover eviction, and bounded disk write workers prevent a single stalled peer from bottlenecking piece completion on heterogeneous arrays—while keeping memory bounded under container cgroup limits.
4. **First-Class BEP-52 (BitTorrent v2) & Safe Partial File Selection**: Native SHA-256 Merkle block proofs plus boundary partfile storage mean marking files `DoNotDownload` never preallocates unwanted sibling files and never corrupts shared boundary pieces.
5. **13-Check Live Self-Audit (`BtComplianceAuditReport`)**: Every engine snapshot evaluates 13 real-time compliance invariants (identity immutability, BEP-27 isolation, DHT socket closure under strict mode, verified-only download bytes, at-most-once `completed`, `0o600` resume/partfile permissions, zero uTP/DHT crosstalk) and logs violations to `0o600` rotated security logs.

---

## What It Is NOT

To avoid any ambiguity for operators or tracker staff:

- **Not a ratio-spoofing, fake-upload, or tracker-bypass tool.** There are no ghost-leech modes, no fake `uploaded` multipliers, and no `Peer-ID` / `User-Agent` spoofing options.
- **Not a general-purpose desktop GUI app.** `monarr-bt` is a headless daemon, Rust library, and CLI (`init-config`, `inspect`, `audit`, `serve`).
- **Not automatically whitelisted on strict private trackers.** New client engines must earn staff review and approval on private trackers. Because `monarr-bt` includes configurable fail-closed `strict_whitelist_domains` enforcement, operators cannot accidentally announce to restricted private trackers until explicitly configured/approved.
- **Not a media organizer, indexer scraper, or RSS racer.** Those responsibilities live cleanly outside the BitTorrent protocol engine.

---

## Default Security & Compliance Guarantees

In `monarr-bt`, compliance bugs and tracker rule violations are prevented by architecture—either **the offending functionality does not exist**, **forbidden protocol handlers drop frames unconditionally**, or **overrides are software-locked in Rust code** so they cannot be misused without modifying and recompiling source:

| Threat / Tracker Rule Violation | How `monarr-bt` Prevents It in Code | Code Citation |
| :--- | :--- | :--- |
| **Client Spoofing (`-qB...` / `-TR...`)** | Peer-ID generator rejects everything except `-MN[0-9]{4}-`; HTTP `User-Agent` validator rejects everything except `Monarr/<major>.<minor>.<patch>`. | [`src/policy.rs`](src/policy.rs) (`generate_honest_peer_id`, `validate_honest_user_agent`) |
| **DHT / PEX / LSD Leak on `private=1` Torrents** | `allow_private_override` is a logged **no-op**. When `meta.is_private == true`, `SwarmPolicy` hard-locks `dht=false`, `pex=false`, `lsd=false`, `bep10=false`, `metadata_exchange=false`, `webseed=false`, and `allow_fallback_trackers=false`. | [`src/policy.rs`](src/policy.rs) (`SwarmPolicy::derive_with_strict`) |
| **Wire-Level BEP-9 / BEP-10 Bypass Attempts** | Incoming/outbound BEP-10 extended handshakes and BEP-9 `ut_metadata` frames are dropped unconditionally when disabled or private (`bep10_private_drops`, `bep9_private_drops`). | [`src/swarm.rs`](src/swarm.rs), [`src/telemetry.rs`](src/telemetry.rs) |
| **Eliminating DHT at Compile Time** | Compiling with `--no-default-features` strips `src/dht.rs` and every DHT socket/KRPC code path from the binary completely. | [`Cargo.toml`](Cargo.toml), [`src/lib.rs`](src/lib.rs) |
| **uTP / DHT UDP Socket Crosstalk** | Under `AlwaysStrict` private mode, the DHT UDP socket stays closed and non-uTP KRPC datagrams on uTP sockets are dropped (`utp_dht_crosstalk_blocked`). | [`src/utp.rs`](src/utp.rs), [`src/dht.rs`](src/dht.rs) |
| **Inflated or Unverified `downloaded=` Announce Stats** | Announce `downloaded` counts strictly **hash-verified** bytes (never raw wire RX/duplicates); `uploaded` counts strictly flushed socket TX bytes. | [`src/tracker.rs`](src/tracker.rs), [`src/swarm.rs`](src/swarm.rs) |
| **Duplicate `completed` or Missing `stopped` Announces** | `completed` transitions cleanly under atomic state guard at most once per transfer lifetime; graceful shutdown enforces bounded `event=stopped` announces to all active trackers. | [`src/tracker.rs`](src/tracker.rs), [`src/lib.rs`](src/lib.rs) |
| **Strict `min_interval` & Session Key Stability** | Per-torrent 32-bit hex `key=` persists across restarts in compact fastresume; minimum announce intervals and exponential backoff are enforced (only `started`/`completed`/`stopped` bypass wait gates). | [`src/tracker.rs`](src/tracker.rs), [`src/resume.rs`](src/resume.rs) |
| **Partial-Pack & Multi-Torrent Abuse (`10%–99%` Stalling Guard)** | Enforces strict boundary checks & fail-closed interlocks against misconfigured private-tracker operations. | [`src/lib.rs`](src/lib.rs), [`src/policy.rs`](src/policy.rs) |
| **Passkey / Secret Leaks in Logs & Telemetry** | All tracker URLs pass through `redact_url_secrets()` masking passkeys, authkeys, tokens, and userinfo before logging or event emission; resume/state/telemetry files enforce `0o700`/`0o600` Unix permissions. | [`src/core_types.rs`](src/core_types.rs), [`src/telemetry.rs`](src/telemetry.rs) |
| **Path Traversal & Inode Corruption (`nlink > 1`)** | `.torrent` file paths reject `..`, root prefixes, NUL bytes, and Windows separators; `DeletePolicy::SafeHardlink` refuses unlinking shared hardlinks. | [`src/metainfo.rs`](src/metainfo.rs), [`src/storage.rs`](src/storage.rs) |
| **Memory-Safety Exploits via Peer/Bencode Parsing** | Workspace-enforced `#![forbid(unsafe_code)]`; TLS uses pure-Rust `rustls`; bounded decode limits on bencode, piece bitfields, and uTP queues. | [`src/lib.rs`](src/lib.rs), [`src/bencode.rs`](src/bencode.rs) |

---

## How to Use It

### Build from Source

```bash
# Default build (public discovery support gated behind BEP-27 private=1 checks)
cargo build --release

# Private-tracker hardened build (strips DHT module & UDP KRPC completely at compile time)
cargo build --release --no-default-features
```

### CLI Usage

```bash
# 1. Generate a safe-by-default configuration (private_tracker_mode = "always_strict")
monarr-bt init-config --output monarr-bt.toml

# 2. Inspect a .torrent file (shows infohash, BEP-27 private=1 flag, files, and derived SwarmPolicy)
monarr-bt inspect /path/to/release.torrent

# 3. Run the 13-check self-audit and verify client identity (-MN0100- / Monarr/0.1.0)
monarr-bt audit --config monarr-bt.toml

# 4. Run the standalone daemon (Ctrl-C dispatches bounded event=stopped announces)
monarr-bt serve --config monarr-bt.toml
```

### Rust Library Usage

```rust,no_run
use monarr_bt::core_types::{BtNativeConfig, EventBus, PrivateTrackerMode};
use monarr_bt::db::Database;
use monarr_bt::storage::StorageEngine;
use monarr_bt::NativeBtEngine;
use std::path::Path;

#[tokio::main]
async fn main() -> monarr_bt::core_types::Result<()> {
    let mut cfg = BtNativeConfig::default();
    cfg.private_tracker_mode = PrivateTrackerMode::AlwaysStrict;
    cfg.listen_addr = "0.0.0.0:6881".to_string();

    let db = Database::open(Path::new("./bt-data/monarr-bt.db"))?;
    let storage = StorageEngine::new(db.clone());
    let events = EventBus::new();

    let engine = NativeBtEngine::new(cfg, db, storage, events)?;
    let audit = engine.compliance_audit().await;
    assert!(audit.overall_compliant);
    Ok(())
}
```

---

## Private Tracker Whitelist Pitch Summary

For tracker administrators evaluating `Monarr/0.1.0` (`-MN0100-`), see the dedicated technical review packet in **[`TRACKER_WHITELIST_PITCH.md`](TRACKER_WHITELIST_PITCH.md)**.

Highlights for staff review:
- **Deterministic Identity:** Azureus-style Peer-ID `-MN0100-<12 random base62>` (`^-MN\d{4}-`) and HTTP `User-Agent: Monarr/0.1.0` (`^Monarr/\d+\.\d+\.\d+$`), impossible to spoof without recompiling.
- **Zero-Trust Protocol Isolation:** BEP-27 `private=1` and `--no-default-features` guarantee no DHT/PEX/LSD/BEP-9/BEP-10 leakage—not even via misconfigured flags (`allow_private_override` is ignored with a warning).
- **Exact Tracker Accounting:** Verified-piece-only `downloaded`, flushed-byte `uploaded`, at-most-once `completed`, persistent `key=`, and guaranteed shutdown `stopped`.
- **Reproducible Proof:** Run `cargo test --test swarm_conformance` to test every tracker/swarm invariant against a live loopback HTTP+wire harness.

---

## Verification & Audit Commands

```bash
# Compile with all public discovery code compiled in
cargo check --all-targets

# Compile private-only hardened build (zero DHT code compiled)
cargo check --no-default-features --all-targets

# Run full unit + live loopback tracker/swarm conformance test suite
cargo test -- --test-threads=4

# Confirm zero unsafe Rust code anywhere in source or tests
! grep -rnE 'unsafe\s*(\{|fn\b|impl\b|trait\b)' src/ tests/
```

---

## License

Licensed under either of:

- Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE))
- MIT License ([`LICENSE-MIT`](LICENSE-MIT))

at your option.
