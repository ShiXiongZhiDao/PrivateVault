# PVLT Compatibility Policy V1

**Status:** P0 proposed for approval.

## 1. Goals

A user must be able to preserve a `.pvault` container and password for years and recover the original file after changing computers, storage providers, or Private Vault installations. A third party must be able to implement an independent recovery tool from the public protocol.

Recovery requires only:

```text
one .pvault file + compatible software + correct password
```

It does not require a Private Vault database, account, server, original device, local configuration, or external key file.

## 2. Frozen V1 contract

The following are normative for V1:

- Header Magic `PVLT`, Format Version `1`, Suite `1`, KDF ID `1`.
- Header Core length 178 bytes, 32-byte Header MAC, 92-byte Footer.
- Big-endian integer encoding and explicit field order in [FORMAT.md](FORMAT.md).
- Argon2id version 0x13 with parameters stored in each Header.
- HKDF-SHA256 labels and key-purpose separation in [CRYPTO_PROTOCOL.md](CRYPTO_PROTOCOL.md).
- XChaCha20-Poly1305 nonce and AAD constructions.
- HMAC-SHA256 Header and Footer authentication.
- SHA-256 Header Digest.
- Unicode NFC password normalization using Unicode 18.0.0 behavior, pinned by `unicode-normalization` 0.1.26 and test vectors.
- 4 MiB plaintext chunk size.
- No unknown extensions in V1.

Changing any of these silently is prohibited.

## 3. Version handling

- **Unknown format version:** reject with `unsupported_format`.
- **Unknown algorithm suite or KDF ID:** reject with `unsupported_format`.
- **Unknown Metadata version or flags:** reject rather than guess.
- **Known version with corrupt fields:** reject with `malformed_container` or authentication failure.
- **File extension mismatch:** inspect internal Magic and structure; do not infer format from `.pvault` alone.

## 4. Dependency and Unicode stability

`Cargo.lock` is mandatory for release builds. Cryptographic behavior is locked by exact dependency versions and deterministic vectors.

NFC behavior depends on Unicode data. V1 pins `unicode-normalization` 0.1.26 and Unicode 18.0.0 tables. The exact dependency and covered vectors must be recorded. Test passwords containing canonically equivalent sequences, normalization expansions, and then-unassigned code points must derive the same KEK across supported builds. If a dependency update changes a relevant result, stop release and investigate.

Library upgrades may not alter frozen V1 output or decoding without new vectors proving compatibility.

## 5. Future changes

New algorithms, KDF identifiers, metadata fields, chunk schemes, or structural changes require a new format version and separate vectors. V1 readers must not attempt heuristic interpretation of future formats.

A newer application may support multiple readers. The PVLT crate must retain V1 support independently of desktop UI and any future Vault Manager format.

## 6. Independent recovery

The normative documents and vectors are sufficient for an independent implementation. PVLT is an exchange format, not the internal storage format of a future vault.

A future Vault Manager may import PVLT only after full authentication, and may export PVLT using the same core crate. It must not create a second incompatible crypto implementation.

## 7. Release preservation

Release packages must include:

- Source code and build scripts.
- `Cargo.lock`, frontend lockfile, and dependency inventory.
- Protocol, format, KDF, and compatibility documents.
- V1 deterministic vectors and tamper fixtures.
- SHA-256 checksums for published binaries.
- Migration and deprecation notes when applicable.

A security vulnerability that makes a V1 version unsafe to read must be disclosed with migration guidance. Do not strand existing containers silently.

## 8. Explicit non-goals for V1

V1 does not promise:

- Random-access decryption.
- Resume after interruption.
- Parallel encryption.
- Traffic hiding or padding.
- Compatibility with the design document's earlier non-normative SVF name.
- Use of PVLT as a future vault database format.

Private Vault's application-level policy rejects declared or actual plaintext lengths above 16 TiB before temporary output creation. This does not narrow the PVLT V1 `u64` interchange field and is not a format-version rule. Independent implementations must state their own explicit resource limits.
