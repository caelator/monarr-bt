# Private Tracker Whitelisting Technical Dossier — `monarr-bt` (`Monarr/0.1.0`)

This document provides private tracker staff, developers, and protocol auditors with exact client fingerprints, protocol guarantees, source citations, and reproducible test commands to evaluate **`monarr-bt`** for client whitelisting.

---

## 1. Exact Client Identification Fingerprints

Every build of `monarr-bt` enforces immutable client identifiers at construction time; spoofed Peer-IDs or User-Agents fail startup (`MonarrError::Policy`) and cannot announce:

| Attribute | Value / Format | Validation Pattern | Enforced In |
| :--- | :--- | :--- | :--- |
| **HTTP `User-Agent`** | `Monarr/<major>.<minor>.<patch>` (e.g. `Monarr/0.1.0`) | `^Monarr/\d+\.\d+\.\d+$` | [`src/policy.rs`](src/policy.rs) (`validate_honest_user_agent`) |
| **Peer-ID (20 bytes)** | `-MN0100-` + 12 `[0-9A-Za-z]` bytes | `^-MN[0-9]{4}-[0-9A-Za-z]{12}$` | [`src/policy.rs`](src/policy.rs) (`generate_honest_peer_id`) |
| **Announce URL Encoding** | Unreserved ASCII chars left raw per Ocelot/Gazelle query expectations | Exact literal `-MN0100-...` | [`src/tracker.rs`](src/tracker.rs) (`RFC3986_UNRESERVED`) |
| **HTTP TLS Stack** | Pure-Rust `rustls` + `webpki-roots` | No proxy / system SSL env tampering | [`src/tracker.rs`](src/tracker.rs) |

---

## 2. Guarantees Required by Private Trackers (And How the Code Enforces Them)

### A. BEP-27 `private=1` Isolation Is Non-Negotiable
- **Software Lock:** `allow_private_override` is explicitly a **no-op** in [`src/policy.rs`](src/policy.rs) (`SwarmPolicy::derive_with_strict`). Even if an operator puts `allow_private_override = true` in a config file, `monarr-bt` logs a warning and sets:
  - `dht_enabled = false`
  - `pex_enabled = false`
  - `lsd_enabled = false`
  - `bep10_enabled = false`
  - `metadata_exchange_enabled = false` (BEP-9)
  - `webseed_enabled = false`
  - `allow_fallback_trackers = false`
- **Frame-Level Enforcement:** Any extended handshake or `ut_metadata` frame received on a private torrent is dropped immediately and counted in telemetry (`bep10_private_drops`, `bep9_private_drops`).
- **Compile-Time Stripping (`--no-default-features`):** Building without `bt-public-discovery` removes the entire DHT implementation (`src/dht.rs`) at compile time—no DHT socket or UDP KRPC parser exists in the resulting binary.
- **uTP / DHT Socket Separation:** On BEP-29 uTP UDP sockets (`src/utp.rs`), non-uTP KRPC DHT datagrams are rejected and counted (`utp_dht_crosstalk_blocked`).

### B. Exact, Un-Spoofable Announce Byte Accounting
- **Zero-Spoof `downloaded=` (`src/tracker.rs`, `src/swarm.rs`):** `session_downloaded` increments **only after full piece SHA-1 / BEP-52 SHA-256 verification succeeds**. Raw wire bytes, rejected blocks, failed hashes, and duplicate endgame blocks are excluded and tracked separately (`total_duplicate_block_bytes`, `total_corrupt_bytes`).
- **Accurate `uploaded=`:** Tracks only flushed bytes transmitted on established peer sockets (`total_flushed_uploaded_bytes`).
- **Exact `left=` (`bytes` remaining):** Derived directly from verified pieces vs requested piece lengths; returns `0` when all requested pieces are verified.
- **At-Most-Once `completed`:** The `event=completed` transition happens cleanly once when a torrent completes verification; resumed/already-complete seeds start with `event=started` (`left=0`) and **never** re-emit `completed`.
- **Guaranteed `event=stopped`:** Graceful daemon shutdown sends `event=stopped` with final `uploaded`/`downloaded`/`left` within bounded timeouts (`shutdown_announce_timeout_secs`) before exiting.
- **No Unapproved Cheat Logic:** There is zero code in the repository to modify reported upload ratios, suppress download reporting, fake freeleech flags, or rotate `peer_id` mid-session to evade snatch tracking.

### C. Respectful Tracker Protocol Hygiene
- **Persistent Session `key=`:** A random 8-hex-character `key=` is generated once per torrent, stored in `0o600` compact resume metadata (`src/resume.rs`), and reused across restarts/IP updates.
- **Strict `min_interval` Compliance:** Periodic announces cannot fire earlier than `max(interval, min_interval)`. Transient HTTP `5xx` or network timeouts trigger bounded exponential backoff (`announces_retried_backoff`) rather than tracker hammering.
- **Fail-Closed Strict-Whitelist Interlock (`src/policy.rs`):** Trackers explicitly added to `strict_whitelist_domains` are refused at add/announce time unless explicitly listed in `approved_private_trackers`, protecting users from accidental announces during development or testing.

### D. Privacy, Memory Safety & Storage Hygiene
- **`#![forbid(unsafe_code)]`:** Zero `unsafe` Rust blocks in the crate, protecting trackers and seeders alike from memory corruption triggered by malformed `.torrent` files or hostile peer frames.
- **0o600 Secret Hygiene:** Fastresume metadata, partfiles, and security logs lock directory/file permissions to `0o700`/`0o600`, and every URL logged or emitted passes through `redact_url_secrets()`.
- **Bounded Resource Footprint:** Runs cleanly inside tight memory limits (`< 64 MiB` idle, < 256 MiB under load) without unbounded peer/piece buffers.

---

## 3. Reproducible Independent Verification

Auditors can clone this repo, verify zero `unsafe`, build with DHT stripped, and run the complete conformance suite against an isolated loopback HTTP tracker & peer wire harness:

```bash
# 1. Verify no unsafe blocks exist anywhere in crate or tests
! grep -rnE 'unsafe\s*(\{|fn\b|impl\b|trait\b)' src/ tests/

# 2. Verify private-only build compiles cleanly with zero DHT code
cargo check --no-default-features --all-targets

# 3. Run unit tests + swarm_conformance integration suite
cargo test -- --test-threads=4

# 4. Run just the live loopback tracker/swarm compliance tests with output
cargo test --test swarm_conformance -- --nocapture
```

Relevant conformance test cases in [`tests/swarm_conformance.rs`](tests/swarm_conformance.rs) verify:
- End-to-end download & seed handshake + piece exchange using `-MN0100-` and `Monarr/0.1.0`
- Multi-announce lifecycle (`started` → periodic → at-most-once `completed` → `stopped`) and session `key=` persistence
- Verified-only `downloaded=` accounting in the presence of corrupt & duplicate blocks
- BEP-27 `private=1` blocking of DHT, PEX, LSD, BEP-9, and BEP-10 frames
- Strict `min_interval` enforcement & `strict_whitelist_domains` fail-closed interlock
- Per-file `DoNotDownload` zero-preallocation and boundary partfile isolation
- `0o600`/`0o700` file permission verification on fastresume & partfiles
- Compliance audit (`BtComplianceAuditReport`) reporting `overall_compliant == true` across all 13 checks.
