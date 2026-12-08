# Private Tracker Whitelisting Technical Dossier — `monarr-bt` (`Monarr/0.2.0`)

This document provides private tracker staff, developers, and protocol auditors with exact client fingerprints, compile-time and runtime protocol guarantees, source citations, and reproducible test commands to evaluate **`monarr-bt` (`v0.2.0` GA)** for client whitelisting.

For the full BEP matrix, announce state machine diagram, and Docker interop PCAP evidence, see [`docs/TRACKER_COMPLIANCE.md`](docs/TRACKER_COMPLIANCE.md) and [`docs/WHITELIST_AUDIT.md`](docs/WHITELIST_AUDIT.md).

---

## 1. Exact Client Identification Fingerprints

Every build of `monarr-bt` derives its wire identity at **compile time** from `CARGO_PKG_VERSION` (`crates/monarr-bt/Cargo.toml`). Spoofed Peer-IDs or User-Agents fail startup (`MonarrError::Policy`) and cannot announce:

| Attribute | Value / Format | Validation Pattern | Enforced In |
| :--- | :--- | :--- | :--- |
| **HTTP `User-Agent`** | `Monarr/<M>.<m>.<p>` (`v0.2.0` GA: `Monarr/0.2.0`) | `^Monarr/\d+\.\d+\.\d+$` | [`crates/monarr-bt/src/policy.rs`](crates/monarr-bt/src/policy.rs) (`compiled_wire_user_agent`, `validate_honest_user_agent`) |
| **Peer-ID (20 bytes)** | `-MN<M><m><pp>-` + 12 `[0-9A-Za-z]` bytes (`v0.2.0` GA: `-MN0200-`) | `^-MN[0-9]{4}-[0-9A-Za-z]{12}$` | [`crates/monarr-bt/src/policy.rs`](crates/monarr-bt/src/policy.rs) (`compiled_peer_id_prefix`, `generate_honest_peer_id`) |
| **Announce URL Encoding** | RFC-3986 unreserved ASCII left unencoded per Ocelot/Gazelle query expectations | Exact literal `peer_id=-MN0200-...` | [`crates/monarr-bt/src/tracker.rs`](crates/monarr-bt/src/tracker.rs) (`RFC3986_UNRESERVED`) |
| **HTTP TLS Stack** | Pure-Rust `rustls` + `webpki-roots` (zero OpenSSL) | Strict SSRF & DNS-pinning guard | [`crates/monarr-bt/src/tracker.rs`](crates/monarr-bt/src/tracker.rs), [`crates/monarr-bt/src/net_guard.rs`](crates/monarr-bt/src/net_guard.rs) |

---

## 2. Guarantees Required by Private Trackers (And How the Code Enforces Them)

### A. BEP-27 `private=1` Isolation & Compile-Time Public-Discovery Removal
- **Compiled Out by Default (`default = []`):** `crates/monarr-bt/Cargo.toml` disables `bt-public-discovery` by default (`monarr_bt::PUBLIC_DISCOVERY_COMPILED == false`). Release binaries contain **zero** DHT (BEP-5/32/42), PEX (BEP-11), LSD (BEP-14), `ut_metadata` (BEP-9), or WebSeed (BEP-19) code — see [`crates/monarr-bt/src/public_discovery/README.md`](crates/monarr-bt/src/public_discovery/README.md).
- **Software-Locked `private=1` Policy:** `allow_private_override` is explicitly a **no-op** in [`crates/monarr-bt/src/policy.rs`](crates/monarr-bt/src/policy.rs). Even in optional benchmark builds (`--features bt-public-discovery`), private torrents and strict-whitelist domains are mutually quarantined from public discovery.
- **Frame-Level Enforcement:** Any unexpected BEP-10/BEP-9/BEP-11 extension frame on a private torrent is dropped and counted (`bep10_private_drops`, `bep9_private_drops`); uTP sockets reject KRPC DHT crosstalk (`utp_dht_crosstalk_blocked`).

### B. Exact, Un-Spoofable Announce Byte Accounting
- **Verified-Only `downloaded=` (`crates/monarr-bt/src/tracker.rs`, `swarm.rs`):** `session_downloaded` increments **strictly after full piece SHA-1 / BEP-52 SHA-256 verification succeeds**. Corrupt pieces and duplicate endgame blocks are excluded and tracked separately (`total_duplicate_block_bytes`, `total_corrupt_bytes`).
- **Accurate `uploaded=`:** Tracks only flushed bytes transmitted on established peer sockets (`total_flushed_uploaded_bytes`).
- **Exact `left=`:** Derived directly from verified pieces vs requested piece lengths; returns `0` when all requested pieces are verified.
- **At-Most-Once `completed`:** `event=completed` fires once when a torrent completes verification; resumed/already-complete seeds start with `event=started` (`left=0`) and **never** re-emit `completed`.
- **Guaranteed `event=stopped` (`numwant=0`):** Graceful daemon shutdown flushes `event=stopped` with final `uploaded`/`downloaded`/`left` within `shutdown_announce_timeout_secs` before exiting.
- **Zero Cheat / Ratio Manipulation Code:** There is no code to alter upload ratios, suppress download reporting, spoof client IDs, or rotate `peer_id` mid-session.

### C. Respectful Tracker Protocol Hygiene
- **Persistent Session `key=`:** A random 8-hex-character `key=` is generated once per torrent, stored in `0o600` compact resume metadata (`crates/monarr-bt/src/resume.rs`), and reused across restarts/IP updates.
- **Strict `min_interval` Compliance:** Periodic announces obey `max(interval, min_interval)`. Transient HTTP `5xx` / timeouts apply bounded exponential backoff (`announces_retried_backoff`) instead of tracker hammering.
- **Fail-Closed Strict-Whitelist Interlock (`crates/monarr-bt/src/policy.rs`, `crates/monarr-bt-core/src/policy.rs`):** Strict-whitelist trackers are refused at admission and announce time unless explicitly approved; BTN domains (`broadcasthe.net`, `landof.tv`) are immutably blocked in all configurations.

### D. Privacy, Memory Safety & Storage Hygiene
- **`#![forbid(unsafe_code)]`:** Zero `unsafe` Rust blocks workspace-wide (`[workspace.lints.rust] unsafe_code = "forbid"`).
- **0o600/0o700 Custody & Secret Redaction:** Fastresume metadata, SQLite state, partfiles, config, and CAPMail keys enforce `0o700`/`0o600` Unix permissions, and every logged or emitted URL passes through `redact_url_secrets()`.
- **Bounded Resource Footprint:** Runs cleanly inside a strict `256 MiB` container memory limit (`< 64 MiB` idle) with cgroup-aware buffer ceilings (`ContainerMemoryBudget`).

---

## 3. Reproducible Independent Verification

Auditors can clone this repo, verify zero `unsafe`, confirm zero public-discovery compilation, and run the full private-tracker release gate and live loopback swarm conformance suite:

```bash
# 1. Verify no unsafe blocks exist anywhere in crates or binaries
! grep -rnE '(^|[^A-Za-z0-9_])unsafe\s*\{' crates/ bin/

# 2. Verify private-only default build compiles cleanly with zero public discovery & zero OpenSSL
cargo clippy --locked --workspace --all-targets -- -D warnings
! cargo tree --locked -p monarr-bt-cli -e features | grep -E 'bt-public-discovery|openssl-sys'

# 3. Run the dedicated private-tracker release gate & full workspace test suite
cargo test --locked -p monarr-bt --test private_tracker_release_gate -- --nocapture
cargo test --locked --workspace

# 4. Run offline compliance self-audit via the compiled CLI
cargo run --locked -p monarr-bt-cli -- audit

# 5. Optional: run the live 3-way Docker interop lab (qBit <-> monarr-bt <-> Transmission + PCAP oracle)
bash scripts/bt_interop_lab/run_interop.sh
```
