# Security Policy

## Reporting a Vulnerability

Please report security issues—including BEP-27 isolation bypasses, announce accounting bugs, path traversal, passkey/URL redaction leaks, or denial-of-service vectors in wire/bencode/uTP parsing—via a private GitHub Security Advisory on `caelator/monarr-bt` before public disclosure.

## Built-In Security Boundaries

- `#![forbid(unsafe_code)]` at crate root (`src/lib.rs`, `src/main.rs`) and `[lints.rust] unsafe_code = "forbid"` in `Cargo.toml`.
- Fail-closed BEP-27 `private=1` protocol isolation (`src/policy.rs`, `src/swarm.rs`).
- Compile-time DHT removal via `--no-default-features`.
- Strict path-traversal validation in `.torrent` metainfo parsing (`src/metainfo.rs`) and hardlink-safe deletion (`src/storage.rs`).
- Automatic secret redaction for announce URLs (`src/core_types.rs`) and `0o700`/`0o600` Unix permissions on state/partfiles/security logs.
