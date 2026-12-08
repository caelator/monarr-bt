# Changelog

All notable changes to **`monarr-bt`** are documented in this file.

## [0.2.0] - 2026-12-08

### Standalone Repository Extraction & GA Release
- Extracted `monarr-bt` (`Monarr/0.2.0` / `-MN0200-`) into its own fully independent pure-Rust Cargo workspace (`#![forbid(unsafe_code)]`, `rust-version = "1.88"`, zero dependency on the `monarr` monorepo or `*arr`/media crates).
- **Compile-time private-only default (`default = []`):** Public swarm discovery (`public_discovery/`: DHT, PEX, LSD, `ut_metadata`, WebSeeds) is compiled out by default (`PUBLIC_DISCOVERY_COMPILED == false`).
- **Engine & Protocol Hardening:**
  - Outbound MSE/PE Diffie-Hellman handshakes offloaded with bounded concurrency (`OUTBOUND_DH_CONCURRENCY_LIMIT = 32`).
  - Cached interface-index resolution (`IfIndexCache`) for VPN kill-switch binding (`SO_BINDTODEVICE` / `IP_BOUND_IF`).
  - Shared SSRF/IP canonicalization and immutable BTN + strict-whitelist tracker policy (`monarr-bt-core::{net,policy}`).
  - Monotonic `tokio::time::Instant` bandwidth rate limiting and hardened BEP-19/swarm/tracker retry & dormancy handling.
  - TOCTOU-safe root-confined FD-relative hardlink-preserving file deletion (`monarr-bt-runtime::StorageEngine`).
- **Standalone Daemon & CLI (`bin/monarr-bt`, package `monarr-bt-cli`):**
  - Full subcommand surface: `init`, `verify-config`, `serve`, `mcp`, `status`, `doctor`, `add`, `inspect`, `audit`, `capmail`.
  - Trimmed MCP JSON-RPC 2.0 server (`monarr-bt-mcp`: `core`, `bt`, `transfers` toolsets; 33 tools, 7 resources, 4 prompts; zero `monarr-scoring` dependency).
  - Optional qBittorrent WebAPI v2 compatibility server (`monarr-qbit-compat`).
  - Optional remote-only CAPMail v0.1 capability auth & HITL approval layer (`monarr-capmail`, hard-disabled on `deployment_mode = "local"`).
- **Deployment, Interop & Supply Chain:**
  - Hardened static musl `deploy/Dockerfile`, `deploy/docker-compose.yml`, `deploy/monarr-bt.service`, and `deploy/monarr-bt.example.toml`.
  - Isolated 3-way Docker interop lab (`scripts/bt_interop_lab/`) with live PCAP compliance oracle.
  - Multi-arch CI/release workflows (`.github/workflows/{ci,release,privacy-security-guard}.yml`) with CycloneDX SBOMs, Cosign signatures, SLSA provenance, `cargo-deny`, and `cargo-audit`.

## [0.1.0] - 2026-12-04

- Initial standalone preview release (`Monarr/0.1.0` / `-MN0100-`).
