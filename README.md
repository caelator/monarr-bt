# `monarr-bt` (Deprecated / Archived)

[![Status: Deprecated & Archived](https://img.shields.io/badge/status-deprecated%20%26%20archived-red.svg)](#)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg)](https://www.rust-lang.org)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-brightgreen.svg)](#security--compliance-guarantees)

> [!CAUTION]
> **This project is deprecated and archived.** All development on `monarr-bt` has stopped.
>
> Major private trackers declined to whitelist new standalone BitTorrent clients, so `monarr-bt` has been removed from Monarr and superseded by direct integration with official, unmodified **qBittorrent (`v5.3.1+`)**. This repository is preserved read-only for historical reference only — no further updates, bug fixes, or security patches will be published.

**A memory-safe, BEP-27 fail-closed, pure-Rust standalone BitTorrent engine, daemon, MCP server, and qBittorrent WebAPI v2 compatibility shim (`#![forbid(unsafe_code)]`, `v0.2.0` GA).**

---

## What `monarr-bt` Is

`monarr-bt` is an independent, single-binary Rust BitTorrent engine and daemon (`Monarr/0.2.0` / `-MN0200-`) engineered from first principles for private-tracker protocol discipline, predictable multi-gigabit NAS/seedbox throughput, and tight container memory bounds (`< 256 MiB` RSS). It contains zero C/C++ BitTorrent runtime dependencies (no `libtorrent-rasterbar`, no OpenSSL, no `unsafe` Rust, no Node.js).

Key capabilities:
- **Wire & Transport:** TCP + pure-Rust **uTP (BEP-29)** with **LEDBAT** congestion control and bounded buffer budgets, **MSE/PE encryption** (Diffie-Hellman U768 offloaded onto bounded concurrency + RC4 drop-1024), optional SOCKS5 tunneling (`socks5h://`), VPN interface kill-switch binding (`SO_BINDTODEVICE`/`IP_BOUND_IF` with cached `ifindex` resolution), and opt-in UPnP IGD / NAT-PMP port mapping.
- **Metainfo & Integrity:** **BitTorrent v1 (SHA-1)**, **BitTorrent v2 / hybrid (BEP-52 SHA-256 Merkle piece layers & block proofs)**, sequential & first/last-piece prioritization, and per-file priorities (`DoNotDownload` / `Normal` / `High` / `Maximal`) with `0o600`/`0o700` boundary-piece partfile spillover and zero unrequested file preallocation.
- **Compile-Time Private-Only Posture (`default = []`):** All public swarm discovery (`crates/monarr-bt/src/public_discovery/`: BEP-5/32/42 DHT, BEP-11 PEX, BEP-14 LSD, BEP-9 `ut_metadata`, BEP-19 WebSeeds) is **compiled out by default** (`monarr_bt::PUBLIC_DISCOVERY_COMPILED == false`).
- **Embedded MCP Control Plane (`stdio` & HTTP `POST /mcp`):** Least-privilege `["core", "bt", "transfers"]` toolsets (33 tools, 7 resources, 4 prompts) with untrusted-data fencing, two-phase `confirm_token` previews, and persistent SQLite audit logging.
- **Optional qBittorrent WebAPI v2 Compatibility (`[qbit]`):** Drop-in `/api/v2/*` endpoint (disabled by default) for Sonarr, Radarr, cross-seed, and automation tooling.
- **Optional Remote-Only CAPMail v0.1 (`[capmail]`):** Scoped `cap1.` capability tokens, `0o600` Ed25519 key custody, EventBus operational alerting, and out-of-band HITL approval for remote seedboxes (hard-disabled on `deployment_mode = "local"`).
- **Safe Storage & Exclusive SQLite:** `PRAGMA locking_mode = EXCLUSIVE` + `WAL` + `synchronous = FULL` (no `-shm`), plus TOCTOU-safe FD-relative `openat(O_NOFOLLOW)`/`unlinkat` hardlink-preserving file deletion.

## What It Is NOT

- **Not a ratio cheat or client spoofer:** Wire identity (`Monarr/0.2.0`, `-MN0200-`) is compile-time locked to `CARGO_PKG_VERSION`; third-party prefixes (`-qB`, `-TR`, `-UT`) fail closed at startup.
- **Not a media organizer or `*arr` suite:** `monarr-bt` is a standalone BitTorrent engine/daemon with zero media, Plex, LiveTV, or indexer dependencies.

---

## Security & Compliance Guarantees

- **`#![forbid(unsafe_code)]`** enforced workspace-wide via `[workspace.lints.rust] unsafe_code = "forbid"`.
- **BEP-27 `private=1` Fail-Closed Isolation:** `allow_private_override` is a software-locked no-op; public discovery is absent from default release binaries (`PUBLIC_DISCOVERY_COMPILED == false`).
- **Strict-Whitelist Interlock:** Strict-whitelist tracker domains are blocked by default unless explicitly approved by staff; BTN domains (`broadcasthe.net`, `landof.tv`) are immutably blocked at all layers.
- **Verified-Only Byte Accounting:** `downloaded=` increments strictly on SHA-1/SHA-256 verified pieces; `uploaded=` counts flushed wire bytes; at-most-once `event=completed`; graceful `event=stopped` with `numwant=0` on shutdown.

---

## Operator Quickstart

```bash
# 1. Initialize 0700 state directory + 0600 monarr-bt.toml with random 64-hex [mcp].auth_token
monarr-bt init --dir ./monarr-bt-data

# Optional: initialize for a remote seedbox (required to enable [capmail]) or with [qbit] enabled
monarr-bt init --dir ./monarr-bt-data --qbit --remote

# 2. Validate configuration & security boundaries
monarr-bt verify-config --config ./monarr-bt-data/monarr-bt.toml

# 3. Offline compliance audit & .torrent inspection (no running daemon required)
monarr-bt audit
monarr-bt inspect ./example.torrent

# 4. Run daemon (HTTP status/metrics/doctor + Streamable HTTP /mcp + optional [qbit])
monarr-bt serve --config ./monarr-bt-data/monarr-bt.toml

# 5. Query live daemon health or bridge stdio MCP to a running daemon
monarr-bt status --config ./monarr-bt-data/monarr-bt.toml
monarr-bt doctor --config ./monarr-bt-data/monarr-bt.toml
monarr-bt mcp --config ./monarr-bt-data/monarr-bt.toml --connect http://127.0.0.1:8790
```

### Docker & systemd Deployment
- Hardened static musl container (`alpine:3.21`, non-root `1000:1000`, `read_only: true`, `cap_drop: [ALL]`, `256m` memory cap): [`deploy/Dockerfile`](deploy/Dockerfile) & [`deploy/docker-compose.yml`](deploy/docker-compose.yml)
- Hardened systemd unit: [`deploy/monarr-bt.service`](deploy/monarr-bt.service)
- Full annotated configuration reference: [`deploy/monarr-bt.example.toml`](deploy/monarr-bt.example.toml)

---

## Workspace Architecture

| Crate | Purpose |
| :--- | :--- |
| [`crates/monarr-bt-core`](crates/monarr-bt-core) | Pure types, error model, config (`BtNativeConfig`, `McpConfig`), `EventBus`, SSRF `net` guards, tracker `policy`, and secret redaction |
| [`crates/monarr-bt-runtime`](crates/monarr-bt-runtime) | Exclusive-WAL SQLite actor (`Database`), TOCTOU-safe hardlink-aware `StorageEngine`, cgroup `ContainerMemoryBudget`, `SharedAdmissionController`, `ModuleRegistry`, and `ControlPlane` |
| [`crates/monarr-metainfo`](crates/monarr-metainfo) | BitTorrent v1/v2/hybrid bencode, BEP-52 Merkle tree, and path-safe metainfo parser |
| [`crates/monarr-bt`](crates/monarr-bt) | Core pure-Rust BitTorrent engine (`default = []`; opt-in `bt-public-discovery`, `bt-chaos-hooks`) |
| [`crates/monarr-qbit-compat`](crates/monarr-qbit-compat) | Optional qBittorrent WebAPI v2 compatibility server |
| [`crates/monarr-capmail`](crates/monarr-capmail) | Optional remote-only CAPMail v0.1 capability auth & out-of-band HITL approval protocol |
| [`crates/monarr-bt-mcp`](crates/monarr-bt-mcp) | Trimmed MCP JSON-RPC 2.0 server (`core`, `bt`, `transfers` toolsets) |
| [`bin/monarr-bt`](bin/monarr-bt) | Standalone `monarr-bt` binary (`monarr-bt-cli`) |

---

## Verification & Audit Commands

```bash
# Formatting & lints (default private-only + all-features quarantine)
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked -p monarr-bt --all-features --all-targets -- -D warnings

# Full test suite + private-tracker release gate
cargo test --locked --workspace
cargo test --locked -p monarr-bt --test private_tracker_release_gate

# Live isolated 3-way Docker interop lab (qBittorrent <-> monarr-bt <-> Transmission + PCAP oracle)
bash scripts/bt_interop_lab/run_interop.sh
```

## Documentation

- [`docs/README.md`](docs/README.md) — Detailed operator & MCP manual
- [`docs/TRACKER_COMPLIANCE.md`](docs/TRACKER_COMPLIANCE.md) — Private-tracker staff compliance dossier (`Monarr/0.2.0` / `-MN0200-`)
- [`docs/WHITELIST_AUDIT.md`](docs/WHITELIST_AUDIT.md) — Whitelist audit specification
- [`TRACKER_WHITELIST_PITCH.md`](TRACKER_WHITELIST_PITCH.md) — Concise tracker staff whitelisting summary
- [`docs/MCP_AGENT_GUIDE.md`](docs/MCP_AGENT_GUIDE.md) — MCP agent security & workflow handbook
- [`SECURITY.md`](SECURITY.md) — Vulnerability disclosure & security boundaries

## License

Dual-licensed under either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
