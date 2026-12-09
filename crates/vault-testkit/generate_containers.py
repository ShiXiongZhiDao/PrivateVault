import hashlib
import hmac
import json
import os
import struct
import subprocess
from pathlib import Path

import argon2
from argon2.low_level import Type
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.kdf.hkdf import HKDF
from importlib.metadata import version

ROOT = Path(__file__).parent
VECTORS = ROOT / "vectors"
AEAD_HELPER = ROOT / "generate_aead.mjs"
CHUNK_SIZE = 4 * 1024 * 1024


def aead_encrypt(key, nonce, plaintext, aad):
    request = {
        "key_hex": key.hex(),
        "nonce_hex": nonce.hex(),
        "plaintext_hex": plaintext.hex(),
        "aad_hex": aad.hex(),
    }
    result = subprocess.run(
        ["node", str(AEAD_HELPER)],
        input=json.dumps(request),
        text=True,
        capture_output=True,
        check=True,
        env=os.environ.copy(),
    )
    return bytes.fromhex(result.stdout)


def patterned(length, seed):
    return bytes((seed + index) % 256 for index in range(length))


def hkdf_sha256(dek, label):
    return HKDF(
        algorithm=hashes.SHA256(),
        length=32,
        salt=None,
        info=label.encode("ascii"),
    ).derive(dek)


def build_container(name, password, filename, plaintext, seed):
    salt = patterned(16, seed)
    file_id = patterned(16, seed + 16)
    nonce_prefix = patterned(16, seed + 32)
    wrap_nonce = patterned(24, seed + 48)
    metadata_nonce = patterned(24, seed + 72)
    dek = patterned(32, seed + 96)
    kek = argon2.low_level.hash_secret_raw(
        secret=password.encode("utf-8"),
        salt=salt,
        time_cost=3,
        memory_cost=65536,
        parallelism=1,
        hash_len=32,
        type=Type.ID,
        version=0x13,
    )
    labels = {
        "chunk": "private-vault/pvlt/v1/chunk",
        "metadata": "private-vault/pvlt/v1/metadata",
        "header": "private-vault/pvlt/v1/header",
        "footer": "private-vault/pvlt/v1/footer",
    }
    subkeys = {key: hkdf_sha256(dek, label) for key, label in labels.items()}
    wrap_aad = (
        b"PVLT/v1/dek-wrap"
        + struct.pack(">HHHIII", 1, 1, 1, 65536, 3, 1)
        + salt
        + file_id
    )
    wrapped_dek = aead_encrypt(kek, wrap_nonce, dek, wrap_aad)
    filename_bytes = filename.encode("utf-8")
    metadata_plaintext = (
        struct.pack(">HHHQ", 1, 0, len(filename_bytes), len(plaintext)) + filename_bytes
    )
    metadata_len = len(metadata_plaintext) + 16
    header_len = 210 + metadata_len
    header_core = (
        b"PVLT"
        + struct.pack(">HIHHIII", 1, header_len, 1, 1, 65536, 3, 1)
        + salt
        + file_id
        + nonce_prefix
        + wrap_nonce
        + wrapped_dek
        + metadata_nonce
        + struct.pack(">II", metadata_len, CHUNK_SIZE)
    )
    assert len(header_core) == 178
    metadata_aad = (
        b"PVLT/v1/metadata" + struct.pack(">HH", 1, 1) + file_id + header_core
    )
    metadata_ciphertext = aead_encrypt(
        subkeys["metadata"], metadata_nonce, metadata_plaintext, metadata_aad
    )
    header_mac_input = header_core + metadata_ciphertext
    header_mac = hmac.new(subkeys["header"], header_mac_input, hashlib.sha256).digest()
    header = header_mac_input + header_mac
    header_digest = hashlib.sha256(header).digest()

    chunk_ciphertexts = []
    for index, offset in enumerate(range(0, len(plaintext), CHUNK_SIZE)):
        chunk_plaintext = plaintext[offset : offset + CHUNK_SIZE]
        chunk_aad = (
            b"PVLT/v1/chunk"
            + struct.pack(">HH", 1, 1)
            + file_id
            + header_digest
            + struct.pack(">QII", index, len(chunk_plaintext), len(chunk_plaintext) + 16)
        )
        nonce = nonce_prefix + struct.pack(">Q", index)
        chunk_ciphertexts.append(
            aead_encrypt(subkeys["chunk"], nonce, chunk_plaintext, chunk_aad)
        )

    footer_mac_input = (
        b"PVLTFTR1"
        + struct.pack(">HHQQ", 1, 0, len(chunk_ciphertexts), len(plaintext))
        + header_digest
    )
    footer_mac = hmac.new(subkeys["footer"], footer_mac_input, hashlib.sha256).digest()
    container = header + b"".join(chunk_ciphertexts) + footer_mac_input + footer_mac
    return container, {
        "name": name,
        "password": password,
        "filename": filename,
        "plaintext_size": len(plaintext),
        "plaintext_sha256": hashlib.sha256(plaintext).hexdigest(),
        "container_sha256": hashlib.sha256(container).hexdigest(),
        "header_length": header_len,
        "header_digest_hex": header_digest.hex(),
        "chunk_count": len(chunk_ciphertexts),
        "chunk_ciphertext_lengths": [len(value) for value in chunk_ciphertexts],
        "file": f"{name}.pvault",
    }


def main():
    VECTORS.mkdir(exist_ok=True)
    cases = [
        ("empty", "Empty🔐", "empty.bin", b"", 0x10),
        ("small", "Small🔐", "秘密🔐.txt", patterned(1024, 0x20), 0x40),
        ("small_b", "SmallB🔐", "others🔐.txt", patterned(1024, 0x20), 0xA0),
        (
            "multi",
            "Multi🔐",
            "movie.bin",
            patterned(2 * CHUNK_SIZE + 123, 0x60),
            0x80,
        ),
    ]
    manifest = []
    built = {}
    for name, password, filename, plaintext, seed in cases:
        container, metadata = build_container(name, password, filename, plaintext, seed)
        built[name] = container
        (VECTORS / metadata["file"]).write_bytes(container)
        manifest.append(metadata)
        print(f"{name}: {len(container)} bytes, {metadata['chunk_count']} chunks")

    by_name = {case["name"]: case for case in manifest}
    small = built["small"]
    small_header_len = by_name["small"]["header_length"]
    multi = built["multi"]
    multi_header_len = by_name["multi"]["header_length"]
    full_chunk_ciphertext_len = CHUNK_SIZE + 16
    negatives = []

    def add_negative(name, source, data, expected_error):
        negatives.append(
            {
                "name": name,
                "source": source,
                "expected_error": expected_error,
                "sha256": hashlib.sha256(data).hexdigest(),
            }
        )

    for name, offset in [
        ("header_magic_bit", 0),
        ("wrapped_dek_bit", 98),
        ("metadata_bit", 178),
        ("chunk_bit", small_header_len),
        ("footer_mac_bit", len(small) - 1),
    ]:
        changed = bytearray(small)
        changed[offset] ^= 1
        add_negative(name, "small", bytes(changed), "authentication_or_structure_failure")
    add_negative("truncated_footer", "small", small[:-1], "malformed_container")
    add_negative("appended_byte", "small", small + b"\x00", "malformed_container")

    first_chunk = multi[multi_header_len : multi_header_len + full_chunk_ciphertext_len]
    second_chunk = multi[
        multi_header_len + full_chunk_ciphertext_len : multi_header_len + 2 * full_chunk_ciphertext_len
    ]
    reordered = (
        multi[:multi_header_len]
        + second_chunk
        + first_chunk
        + multi[multi_header_len + 2 * full_chunk_ciphertext_len :]
    )
    add_negative("reordered_chunks", "multi", reordered, "authentication_failure")
    duplicated = (
        multi[: multi_header_len + full_chunk_ciphertext_len]
        + first_chunk
        + multi[multi_header_len + 2 * full_chunk_ciphertext_len :]
    )
    add_negative("duplicated_chunk", "multi", duplicated, "authentication_failure")
    missing = (
        multi[: multi_header_len + full_chunk_ciphertext_len]
        + multi[multi_header_len + 2 * full_chunk_ciphertext_len :]
    )
    add_negative("missing_chunk", "multi", missing, "malformed_container")

    donor_chunk = built["small_b"][
        small_header_len : small_header_len + by_name["small"]["chunk_ciphertext_lengths"][0]
    ]
    spliced = small[:small_header_len] + donor_chunk + small[-92:]
    add_negative("cross_file_chunk", "small", spliced, "authentication_failure")

    payload = {
        "generator": {
            "python_argon2_cffi": version("argon2-cffi"),
            "python_cryptography": version("cryptography"),
            "node_noble_ciphers": "2.4.0",
        },
        "format_version": 1,
        "chunk_size": CHUNK_SIZE,
        "cases": manifest,
        "negative_cases": negatives,
    }
    (VECTORS / "containers.json").write_text(
        json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
