# Security Policy

## Supported Versions

| Version | Supported | Wire Identity |
| :--- | :--- | :--- |
| `0.2.x` (`v0.2.0` GA) | Yes | `Monarr/0.2.0` / `-MN0200-` |
| `0.1.x` | No | Superseded by `v0.2.0` GA |

## Reporting a Vulnerability

Please report security issues—including BEP-27 isolation bypasses, announce accounting bugs, SSRF/DNS-rebinding bypasses, path traversal, passkey/URL redaction leaks, MCP/qBit/CAPMail auth issues, or denial-of-service vectors in wire/bencode/uTP/MSE parsing—via a private GitHub Security Advisory on `caelator/monarr-bt` before public disclosure.

## Built-In Security Boundaries

- **`#![forbid(unsafe_code)]`** enforced workspace-wide (`[workspace.lints.rust] unsafe_code = "forbid"`).
- **Compile-time public discovery removal:** `bt-public-discovery` is off by default (`default = []`, `PUBLIC_DISCOVERY_COMPILED == false`).
- **Fail-closed BEP-27 `private=1` & strict-whitelist interlocks** (`crates/monarr-bt/src/policy.rs`, `crates/monarr-bt-core/src/policy.rs`).
- **SSRF & VPN kill-switch network guards:** DNS-pinned tracker resolver, non-public IP rejection, cached interface binding (`SO_BINDTODEVICE`/`IP_BOUND_IF`), and fail-closed SOCKS5 tunneling (`crates/monarr-bt/src/net_guard.rs`).
- **TOCTOU-safe storage deletion:** FD-relative `openat(O_NOFOLLOW)` + `statat(SYMLINK_NOFOLLOW)` + `unlinkat` hardlink-safe delete confined to `save_root` (`crates/monarr-bt-runtime/src/storage.rs`).
- **Remote-only CAPMail v0.1 isolation:** `[capmail]` is hard-disabled on `deployment_mode = "local"` (`404` routes, zero `.capmail.key`).
- **Secret hygiene:** `0o700`/`0o600` Unix permissions on state/config/resume/partfiles/keys, `Zeroizing` key buffers, and automatic URL/passkey/token redaction (`crates/monarr-bt-core/src/secret.rs`).
