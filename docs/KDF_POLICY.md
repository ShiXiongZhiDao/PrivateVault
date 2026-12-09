# PVLT KDF Policy V1

**Status:** P0 proposed for approval; parameters are frozen for V1 writers.
**Companion:** [CRYPTO_PROTOCOL.md](CRYPTO_PROTOCOL.md) and [FORMAT.md](FORMAT.md).

## 1. Frozen writer default

| Parameter | Frozen value |
|---|---:|
| Algorithm | Argon2id |
| Argon2 version | `0x13` |
| Memory | `65536` KiB (64 MiB) |
| Iterations | `3` |
| Parallelism | `1` |
| Output | `32` bytes |
| Salt | `16` random bytes |

V1 encryption always writes these values. They are not user-configurable in the ordinary UI.

## 2. Benchmark evidence

Measured on 2026-11-26 with a release-mode Rust benchmark using `argon2` crate `0.5.3`, 5 timed runs after one warm-up, fixed 16-byte salt, and a 32-byte output.

| Memory | Iterations | Parallelism | Median | Min | Max |
|---:|---:|---:|---:|---:|---:|
| 32 MiB | 3 | 1 | 0.100 s | 0.088 s | 0.147 s |
| **64 MiB** | **3** | **1** | **0.167 s** | **0.156 s** | **0.181 s** |
| 64 MiB | 2 | 1 | 0.129 s | 0.112 s | 0.143 s |
| 96 MiB | 3 | 1 | 0.251 s | 0.245 s | 0.278 s |
| 128 MiB | 3 | 1 | 0.334 s | 0.320 s | 0.342 s |
| 192 MiB | 3 | 1 | 0.539 s | 0.510 s | 0.592 s |
| 256 MiB | 3 | 1 | 0.721 s | 0.693 s | 0.773 s |

**Test machine:** Windows 10 22H2 x64, Intel Core i7-6700HQ (4 cores / 8 threads). This is a 2015 mobile-class CPU and provides a useful conservative reference, but it is not a measured minimum-spec machine.

The default is retained at 64 MiB / 3 / 1. A substantially slower supported device should remain near the design target of 0.5–1.5 seconds while avoiding unnecessary high memory use. The benchmark is evidence for the decision, not proof of performance on every device.

## 3. Reader acceptance and resource bounds

Before Argon2id is invoked, validate all values:

| Parameter | Accepted range | Treatment outside range |
|---|---:|---|
| Memory | `19456..=262144` KiB (19–256 MiB) | Reject before allocation |
| Iterations | `1..=6` | Reject |
| Parallelism | `1..=8` | Reject |
| Output length | Fixed `32` bytes | Reject other values |
| Salt length | Fixed `16` bytes | Reject other values |

Also enforce Argon2id library constraints. Arithmetic and conversions must be checked. The decoder must not attempt to derive lower parameters, allocate according to an untrusted header before validation, or retry with a weaker configuration.

## 4. Above-default confirmation

A container is above default when memory, iterations, or parallelism exceeds `65536`, `3`, or `1`, respectively.

If any accepted value is above default, the UI must show a confirmation explaining:

- Memory requirement.
- Iterations and parallelism.
- An estimated delay, clearly labeled as an estimate.
- That the file's declared values cannot safely be changed without breaking decryption.

Only explicit confirmation allows the derivation. Values below default but inside the accepted range remain readable; lowering the default in a later release must not remove support for older PVLT files.

## 5. Compatibility duty

A future writer default may change, but only if:

1. The new value remains inside the reader acceptance policy.
2. Existing V1 files remain decryptable.
3. New vectors and policy notes are added.
4. Any narrowing of reader limits is treated as a breaking compatibility change and normally requires a new format version.

The format carries parameters per file. Device capability must never silently alter them.

V1 permits only one encryption, decryption, verification, or preflight operation process-wide, so concurrent derivations cannot multiply the KDF memory budget. Cancellation is checked before and after the Argon2id call; the active call is not represented as interruptible. If cancellation is requested during derivation, it takes effect immediately afterward and all attempt-specific key material is discarded. Allocation failure returns `resource_exhausted`, never a lower-parameter retry.

## 6. Performance-report honesty

At P6, repeat measurements on every available Windows device, record peak memory and CPU, and report devices not tested. Do not extrapolate benchmark results into claims that the product has passed a security audit or that every supported device meets the timing target.
