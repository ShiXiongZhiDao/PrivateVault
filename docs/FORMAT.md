# PVLT Container Format V1

**Status:** P0 proposed for approval.
**Normative encoding:** All fields are encoded explicitly. Multi-byte integers are unsigned big-endian. Native struct layouts are irrelevant.
**Companion:** [CRYPTO_PROTOCOL.md](CRYPTO_PROTOCOL.md) defines key derivation, nonces, AAD, and authentication.

## 1. Constants

| Constant | Value |
|---|---|
| Extension | `.pvault` |
| Header Magic | ASCII `PVLT` |
| Format Version | `1` (`u16`) |
| Algorithm Suite ID | `1` (`u16`) |
| KDF ID | `1` (`u16`) |
| Chunk Size | `4194304` bytes (4 MiB) |
| AEAD tag length | 16 bytes |
| Header MAC length | 32 bytes |
| Footer Magic | ASCII `PVLTFTR1` |
| Footer Version | `1` (`u16`) |
| Footer length | 92 bytes |
| Header Core length | 178 bytes |

V1 has no extension fields. Unknown versions, suites, KDF IDs, Metadata versions, flags, and reserved values are rejected.

## 2. Container overview

```text
Header
  fixed fields + Encrypted Metadata + Header MAC
Encrypted Data
  Chunk 0 || Chunk 1 || ... || Chunk N
Fixed Footer
  92 bytes
```

```text
file_size = HeaderLength
          + TotalPlaintextLength
          + ChunkCount * 16
          + 92
```

The equation is normative and must be evaluated with checked arithmetic.

## 3. Header layout

| Offset | Size | Field | Encoding / rule |
|---:|---:|---|---|
| `0x0000` | 4 | Magic | ASCII `PVLT` |
| `0x0004` | 2 | Format Version | `u16`; must equal `1` |
| `0x0006` | 4 | Header Length | `u32`; total bytes including Header MAC |
| `0x000A` | 2 | Algorithm Suite ID | `u16`; must equal `1` |
| `0x000C` | 2 | KDF ID | `u16`; must equal `1` |
| `0x000E` | 4 | Argon2 Memory | `u32` KiB; accepted range in KDF policy |
| `0x0012` | 4 | Argon2 Iterations | `u32`; accepted range in KDF policy |
| `0x0016` | 4 | Argon2 Parallelism | `u32`; accepted range in KDF policy |
| `0x001A` | 16 | Salt | Random |
| `0x002A` | 16 | File ID | Random |
| `0x003A` | 16 | Nonce Prefix | Random |
| `0x004A` | 24 | Wrap Nonce | Random |
| `0x0062` | 48 | Wrapped DEK | XChaCha20-Poly1305 output |
| `0x0092` | 24 | Metadata Nonce | Random |
| `0x00AA` | 4 | Metadata Cipher Length | `u32`; plaintext length + 16 |
| `0x00AE` | 4 | Chunk Size | `u32`; must equal `4194304` |
| `0x00B2` | N | Encrypted Metadata | `N = Metadata Cipher Length` |
| `0x00B2 + N` | 32 | Header MAC | HMAC-SHA256 |

The fixed prefix before Encrypted Metadata is **178 bytes** (Header Core). Therefore:

```text
HeaderLength = 178 + N + 32 = 210 + N
```

### Header length limits

- Metadata plaintext: minimum 15 bytes, maximum 1038 bytes.
- Metadata ciphertext `N`: minimum 31 bytes, maximum 1054 bytes.
- Header Length: minimum 241 bytes, maximum 1264 bytes.

V1's interchange fields can represent a `u64` plaintext length. As an application resource policy, Private Vault rejects files whose declared or actual plaintext length exceeds **16 TiB** (`17592186044416` bytes) with `resource_exhausted` before creating a temporary output. This is not a format-version limit; third-party readers may choose their own explicit resource limits. Writers must reject inputs above the same application limit rather than produce a container this application cannot decrypt.

Before trusting Header Length, an implementation must verify that the file is large enough to contain the complete Header and the 92-byte Footer.

## 4. Metadata plaintext layout

Metadata plaintext is encrypted with `K_metadata` and Metadata Nonce. It uses this binary layout:

| Offset | Size | Field | Rule |
|---:|---:|---|---|
| `0` | 2 | Metadata Version | `u16`; must equal `1` |
| `2` | 2 | Flags | `u16`; must equal `0` |
| `4` | 2 | Original Filename Length | `u16`; UTF-8 bytes, `1..=1024` |
| `6` | 8 | Original File Length | `u64` plaintext bytes |
| `14` | L | Original Filename | UTF-8, exact original filename text |

Plaintext length is `14 + L`. The original full path is never stored. V1 stores no creation time, tags, MIME type, or other unnecessary attributes.

Filename validation happens again before decryption output. Empty names, path separators, traversal names, Windows reserved names, trailing dots/spaces, and invalid names are replaced with:

```text
decrypted_<32 lowercase hex File ID>.bin
```

## 5. Chunk layout

Chunks have no independent header. Their lengths are derived from the authenticated Footer.

Let:

```text
S = 4194304
P = TotalPlaintextLength
C = ChunkCount
```

For `P = 0`, `C` must equal zero and there is no data region.

For `P > 0`:

```text
C = ceil(P / S)
plaintext_length(i) = S                 for i < C - 1
plaintext_length(C - 1) = P - (C - 1)*S
ciphertext_length(i) = plaintext_length(i) + 16
```

A stored chunk count inconsistent with `ceil(P / S)` is malformed. All multiplication, subtraction, and addition are checked.

## 6. Footer layout

The Footer is always the final 92 bytes.

| Offset | Size | Field | Encoding / rule |
|---:|---:|---|---|
| `0` | 8 | Footer Magic | ASCII `PVLTFTR1` |
| `8` | 2 | Footer Version | `u16`; must equal `1` |
| `10` | 2 | Reserved | `u16`; must equal `0` |
| `12` | 8 | Chunk Count | `u64` |
| `20` | 8 | Total Plaintext Length | `u64` |
| `28` | 32 | Header Digest | SHA-256 of full Header including Header MAC |
| `60` | 32 | Footer MAC | HMAC-SHA256 over bytes `0..60` |

Footer MAC verification authenticates all fields before their values are trusted for container-size validation.

## 7. Validation order

### 7.1 Structure inspection (no password)

1. Require at least 210 fixed Header bytes and 92 Footer bytes.
2. Check Header Magic, version, suite, KDF ID, Header Length, Metadata length, and Chunk Size.
3. Bound KDF parameters without invoking Argon2id or allocating KDF memory.
4. Check Footer Magic, version, and reserved value.
5. Evaluate the container-size equation with checked arithmetic and compare with actual file size.
6. Check chunk-count consistency and reject truncation or appended bytes.

A successful structure inspection says only that the container is structurally plausible. It does not prove authenticity.

### 7.2 Authenticated verification (password required)

1. Perform structure inspection.
2. Derive KEK from the accepted parameters.
3. Unwrap DEK; derive all subkeys.
4. Verify Header MAC.
5. Decrypt and authenticate Metadata.
6. Verify Footer MAC before trusting any Footer value.
7. Compute Header Digest, compare with the authenticated Footer value, and recheck total length and chunk count.
8. Buffer each Chunk (at most 4 MiB), decrypt and authenticate it, and only then write accepted plaintext to the temporary file. Full verification discards accepted chunks without writing them.

Any failure aborts. Full verification never produces a plaintext file.

### 7.3 Decryption

Follow the authenticated verification order, but buffer and authenticate each chunk before writing its accepted plaintext to a temporary file. Publish only after every check succeeds and the file is flushed and synced.

## 8. Rejection rules

Reject at least all of the following:

- Unknown format, Footer, Metadata, suite, or KDF version/identifier.
- Out-of-range KDF parameters.
- Unknown flags or nonzero reserved bytes.
- Header or Metadata lengths outside limits.
- Chunk Size other than 4 MiB.
- Truncated Header, Metadata, data region, or Footer.
- Appended bytes after Footer.
- Chunk count inconsistent with plaintext length.
- Metadata file length inconsistent with Footer total plaintext length.
- Integer overflow in any offset, count, or length calculation.
- Failed DEK unwrap, Header MAC, Metadata AEAD, Footer MAC, or Chunk AEAD.
- Chunk removal, duplication, reordering, or cross-container substitution.

## 9. Output naming

### Encryption

- **Preserve original name (default):** `<original filename>.pvault`.
- **Random name:** `<32 lowercase hex characters>.pvault`, generated from 16 CSPRNG bytes.

If the target exists, encryption fails. It never overwrites, renames silently, or deletes an existing user file.

### Decryption

The recovered filename comes only from Metadata, never from the container path. If unsafe or unavailable, use `decrypted_<fileid>.bin`. If the target exists, the user must choose a different name or directory.

## 10. Compatibility

PVLT V1 is a frozen exchange format. A V1 reader must reject unknown variants rather than guess. Future format changes require a new version identifier and test vectors. Third-party implementations can recover data using this document, [CRYPTO_PROTOCOL.md](CRYPTO_PROTOCOL.md), and the published vectors; no Private Vault database, server, account, or original device is required.
