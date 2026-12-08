## Summary

<!-- Describe what changed and why. -->

## Affected Areas
- [ ] `crates/monarr-bt` (engine, wire, tracker, swarm, policy, net_guard)
- [ ] `crates/monarr-bt-core` / `crates/monarr-bt-runtime` / `crates/monarr-metainfo`
- [ ] `crates/monarr-qbit-compat` (qBittorrent WebAPI v2 compat)
- [ ] `crates/monarr-capmail` (remote-only CAPMail v0.1)
- [ ] `crates/monarr-bt-mcp` (MCP JSON-RPC 2.0 server)
- [ ] `bin/monarr-bt` (CLI & HTTP daemon)
- [ ] `deploy/` / `scripts/bt_interop_lab/` / `.github/` / `docs/`

## Verification Checklist
- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --locked --workspace --all-targets -- -D warnings`
- [ ] `cargo clippy --locked -p monarr-bt --all-features --all-targets -- -D warnings`
- [ ] `cargo test --locked --workspace`
- [ ] `cargo test --locked -p monarr-bt --test private_tracker_release_gate`
- [ ] `cargo deny --locked check`
- [ ] Confirmed zero `unsafe` blocks, `default = []` (`PUBLIC_DISCOVERY_COMPILED == false`), and no private tracker docs or secrets committed.
