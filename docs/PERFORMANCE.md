# Transfer performance plan and measurement log

**The largest transfer improvement came from fixing a scheduling stall.** A separate change to RustCrypto almost doubled warm recheck speed on the test Mac. No handwritten assembly was added.

## Scope and acceptance

Use the default private-only engine on the target CPU. Test on loopback with synthetic data, a local tracker, temporary storage and disabled public discovery. Keep tracker identity, hash-before-write ordering, verified download and flushed upload accounting, memory caps, cancellation, partfile durability, hardlink protection and the workspace ban on unsafe code. Keep timing thresholds out of CI. A throughput claim needs comparable optimized runs with byte and integrity checks. A correctness fix or a proven reduction in copies, syscalls or synchronization can stand on its own with regression coverage.

## Work plan

1. **Establish a baseline.** Time download into real storage and upload to a validating peer separately. Exclude torrent construction, peer discovery and initial seeding from the steady-state timers. Measure a separate warm-cache recheck through completion. Record payload MiB/s, accounting and queue indicators. Repeat under the same build profile, payload size, storage and concurrency. Use a fixed in-memory piece to separate SHA-1 and v2 Merkle hashing from I/O. Sample the running process separately from timed runs.
2. **Validate both hash backends.** The baseline versions of `sha1` (0.10.7) and `sha2` (0.10.9) use portable code on this ARM64 target. Test RustCrypto 0.11 with its default CPU selection, keeping the project's Rust 1.88 minimum. Verify known digests computed independently, inspect emitted ARM instructions, compare per-piece throughput, then check all direct consumers and protocol fixtures. Preserve the software path for CPUs without the extensions. [SHA-1 dispatch](https://github.com/RustCrypto/hashes/blob/master/sha1/src/compress.rs#L36-L61) and [SHA-256 dispatch](https://docs.rs/sha2/latest/src/sha2/sha256.rs.html#61-86) describe the target choices. [BEP 52](https://www.bittorrent.org/beps/bep_0052.html) defines the 16 KiB leaves and padding.
3. **Reduce copying.** Audit the socket to picker path, upload cache hits and skipped-file reads. Keep queued payloads independently owned, defend the frame length limit and avoid retaining large scratch allocations. Reuse the writer's batch allocation. For skipped slices, validate the slot and range before reading into the caller's buffer. Check truncation, consecutive messages, storage boundaries and cache isolation. [Tokio's reader API](https://docs.rs/tokio/latest/tokio/io/trait.AsyncReadExt.html#method.read_buf) allows bounded reads into owned storage.
4. **Batch only where ordering permits.** Reuse the existing durable partfile batch operation for multiple skipped files in a verified piece. Keep the single-slice path, validate padding before mutation and invalidate cache only after success. Test reopening the partfile index, skipped paths, recheck, cancellation and multi-file reads. Evaluate bounded positional recheck reads to remove per-piece seeks using [FileExt](https://doc.rust-lang.org/std/os/unix/fs/trait.FileExt.html#method.read_exact_at). The upload cache already coalesces aligned reads into windows up to 256 KiB. For downloads, [BEP 3](https://www.bittorrent.org/beps/bep_0003.html) calls for pipelining and [BEP 10](https://www.bittorrent.org/beps/bep_0010.html) defines the peer's outstanding request limit. Bound picker claims by that limit, bandwidth-delay target and available [channel capacity](https://docs.rs/tokio/latest/tokio/sync/mpsc/struct.Sender.html#method.capacity). Test a saturated channel and a small advertised limit.
5. **Decide whether to specialize further.** Inspect CPU samples, available instructions and end-to-end results. Consider a specialized implementation only for a repeatable CPU bottleneck with a measurable gain over maintained dispatch, portable fallback and equivalent output. [Rust inline assembly](https://doc.rust-lang.org/reference/inline-assembly.html) requires unsafe code. Preserve the workspace policy and use safe interfaces to maintained implementations. Reassess after changes on the same workload.

## Measurements on 2026-12-14

The baseline was `75c8a25` with the benchmark fixtures added. The host was an Apple M4 Pro running macOS on ARM64 with Rust 1.88.0. Both versions used the workspace release optimizations, thin LTO and retained symbols. Each run used a temporary directory on the local filesystem and four Tokio workers. The engine, synthetic peer and loopback tracker ran in the same process. Every transfer checked verified and flushed byte totals, validated each uploaded block, completed a fresh disk recheck and reported zero corrupt pieces, protocol errors and disk errors.

### Sustained transfers

The table gives median payload MiB/s. The 1 GiB comparison used five paired runs per build with alternating order. The 2 GiB comparison used three runs per build. Rechecks read files just downloaded and uploaded, so the OS cache was warm.

| Payload | Measurement | Baseline | Updated | Interpretation |
| --- | --- | ---: | ---: | --- |
| 1 GiB | Download through completion | 1,611 | 1,622 | Within run-to-run variation |
| 1 GiB | Upload | 2,196 | 2,328 | 6% higher in paired runs |
| 1 GiB | Warm recheck | 1,184 | 2,336 | 1.97× |
| 2 GiB | Download through completion | 263 | 1,220 | Baseline stalled twice |
| 2 GiB | Upload | 2,171 | 2,218 | Overlapping ranges |
| 2 GiB | Warm recheck | 1,144 | 2,212 | 1.93× |

The 2 GiB download rates were **263, 257 and 1,532** before and **1,124, 1,220 and 1,375** after. In the two slow runs, a single 128 MiB interval took 6,334 and 6,319 ms respectively. The longest interval in each updated run was 65, 86 and 55 ms. The baseline could be faster when the stall did not occur. The median ratio depends on how often the stall happens.

Download time includes the final storage sync, local completion announce and resume save. Sync alone took 780–1,054 ms in the three updated 2 GiB runs. `sender_mib_s` measures the synthetic sender through its last block. `after_last_send_ms` captures the remaining delay. Keep these separate when diagnosing a storage bottleneck. Upload includes the synthetic client's decoding and byte comparison. An earlier unpaired 1 GiB series had much noisier upload medians of 2,201 before and 1,840 after. This prompted the paired runs. There is no reliable universal upload multiplier.

### Isolating the costs

| Local workload | Baseline | Updated | What it measures |
| --- | ---: | ---: | --- |
| SHA-1 | 1,280 MiB/s | 2,482 MiB/s | Repeated 1 MiB pieces |
| SHA-256 Merkle | 514 MiB/s | 2,210 MiB/s | All leaves and parent hashes for a 1 MiB v2 piece |
| Piece decoding | 27,737 MiB/s | 60,316 MiB/s | In-memory 16 KiB frames with a reusable reader buffer |
| RC4 | 1,233 MiB/s | 1,068 MiB/s | Unchanged cipher, single stream, timing varied |
| 480 skipped slices | 6,439 ms | 459 ms | Total time to commit 32 verified pieces with durable partfile updates |

These are three-run medians. The CPU tests use the same resident data repeatedly. RC4 was excluded from the plaintext loopback test. The skipped-slice comparison used a separate local driver against both release libraries. Each 64 KiB piece spanned one wanted file and fifteen skipped files. A new store reopened the index and rechecked all pieces. The checked-in `boundary_commits` fixture recreates this layout from bencoded metainfo. This is an intentionally demanding case for the partfile index. Ordinary single-file downloads do not pay this cost.

A separate five-run 1 GiB experiment changing only the hashes increased median warm recheck throughput from 1,179 to 2,225 MiB/s. Most of the recheck improvement was already present before changing read sizes.

## Implementation and decisions

- **Scheduling.** [The request pump](../crates/monarr-bt/src/swarm.rs) previously compared two rate meters created at different times. At the first 500 ms update the torrent could report GiB/s while its only peer still reported 64 KiB/s. The picker could then defer a 1 MiB piece to a faster peer that did not exist. A deterministic 500 ms versus 499 ms test returned zero requests before the fix and eight after. With one connected peer the pump now uses that peer's rate for both inputs. Multi-peer scheduling retains the relative speed check.
- **Queue pressure.** The pump checks remaining writer capacity before choosing blocks. Cancellation messages still go first. If another control message fills the queue, all unsent reservations return to the picker immediately. This avoids holding channel capacity during selection. Small positive `reqq` values stay below the local minimum even during backoff. Cross-peer cancellation delivery remains best effort on saturated channels.
- **Frames and memory.** [The decoder](../crates/monarr-bt/src/wire.rs) reads the bounded header first, rejects empty or larger-than-32-KiB Piece payloads before allocation and reads directly into owned bytes. This removes a payload copy and reduces initial per-reader scratch from 24 or 32 KiB to 64 bytes. The picker still assembles blocks into pieces. Writers reuse the batch vector. Uploads reuse priority snapshots, avoid allocating a waker and skip partfile metadata when all files are wanted. The largest observed process RSS in the updated paired and 2 GiB runs was about 105 MiB, including the synthetic peer.
- **Storage.** [The disk engine](../crates/monarr-bt/src/storage_io.rs) batches multiple skipped slices after verification and padding checks. [The partfile store](../crates/monarr-bt/src/partfile.rs) syncs the batch and atomically writes one index snapshot per piece. Single-slice behavior and completion sync remain intact. V1 rechecks use up to 256 KiB per scratch buffer with cancellation between chunks, including skipped slices. A failed partial read discards its candidate hash before fallback. On Unix a 1 MiB contiguous file slice needs four full positional reads instead of a seek and sixteen full reads. Short reads can require extra calls. V2 still reuses a piece buffer.
- **CPU specialization.** `otool -tvV` showed `sha1c.4s` in RustCrypto's SHA-1 compressor and `sha256h.4s` in its SHA-256 compressor with `sha1` 0.11.0 and `sha2` 0.11.3. The old binary already had unrelated SHA-256 instructions in `ring`. The direct hash dependencies retain [CPU detection](https://docs.rs/cpufeatures/latest/cpufeatures/) and portable fallback. Axum and Tungstenite still use transitive SHA-1 0.10.7. A separate macOS `sample` run showed waiting, socket calls, hashing and file I/O. The profile covers both peers and several phases. It did not establish another CPU routine worth replacing with assembly.

## Reproduce locally

Run from the workspace root. These ignored tests use synthetic data and require no tracker credentials. The transfer fixture defaults to 256 MiB and accepts 1–4096 MiB. Allow space in the temporary directory for the chosen payload. On a fast host use 2 GiB or more to span the meter update. Use the same target, filesystem, cache state, settings and test fixture for comparisons.

```sh
export CARGO_PROFILE_RELEASE_STRIP=none
MONARR_BT_BENCH_MIB=2048 cargo test --locked --release -p monarr-bt \
    --test swarm_conformance loopback_throughput -- --ignored --nocapture
cargo test --locked --release -p monarr-bt --test swarm_conformance \
    costs:: -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p monarr-bt --test swarm_conformance \
    boundary_commits -- --ignored --nocapture
```

For a baseline, copy the same [conformance test](../crates/monarr-bt/tests/swarm_conformance.rs) and its [support directory](../crates/monarr-bt/tests/support/) to a clean source snapshot of the baseline revision. Keep its own manifest and lockfile. Use a shared Cargo target cache. Alternate builds when collecting samples, avoid concurrent builds during timing, and run profiling separately. Inspect `MONARR_BT_BENCH` JSON and `cost=` lines. Compare the 128 MiB intervals and final sync alongside the medians.

These observations apply to local plaintext TCP and warm storage on this Mac. Production NAS disks, Linux containers, x86 CPUs, cold rechecks, encrypted transfers, uTP and multi-peer WAN throughput need separate measurements. The loopback fixture disables SSRF mitigation only in its isolated engine to reach the in-process tracker. The daemon defaults are unchanged.
