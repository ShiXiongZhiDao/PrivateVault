import hashlib
import hmac
import json
import os
import struct
import subprocess
import unicodedata
from pathlib import Path

import argon2
import cryptography
from argon2.low_level import Type
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.kdf.hkdf import HKDF
from importlib.metadata import version

OUTPUT = Path(__file__).with_name("vectors") / "pvlt-v1.json"
AEAD_HELPER = Path(__file__).with_name("generate_aead.mjs")


def aead_encrypt(key, nonce, plaintext, aad):
    request = {
        "key_hex": key.hex(),
        "nonce_hex": nonce.hex(),
        "plaintext_hex": plaintext.hex(),
        "aad_hex": aad.hex(),
    }
    environment = os.environ.copy()
    result = subprocess.run(
        ["node", str(AEAD_HELPER)],
        input=json.dumps(request),
        text=True,
        capture_output=True,
        check=True,
        env=environment,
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


password_nfc = "Café🔐\u0378"
password_nfd = unicodedata.normalize("NFD", password_nfc)
password_bytes = unicodedata.normalize("NFC", password_nfc).encode("utf-8")
salt = patterned(16, 0x10)
file_id = patterned(16, 0x40)
nonce_prefix = patterned(16, 0x60)
dek = patterned(32, 0x20)

kek = argon2.low_level.hash_secret_raw(
    secret=password_bytes,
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
subkeys = {name: hkdf_sha256(dek, label) for name, label in labels.items()}

wrap_nonce = patterned(24, 0x80)
wrap_aad = (
    b"PVLT/v1/dek-wrap"
    + struct.pack(">HHHIII", 1, 1, 1, 65536, 3, 1)
    + salt
    + file_id
)
wrapped_dek = aead_encrypt(kek, wrap_nonce, dek, wrap_aad)

header_core = patterned(178, 0xA0)
metadata_nonce = patterned(24, 0xC0)
metadata_aad = (
    b"PVLT/v1/metadata"
    + struct.pack(">HH", 1, 1)
    + file_id
    + header_core
)
filename = "秘密🔐.txt".encode("utf-8")
metadata_plaintext = (
    struct.pack(">HHHQ", 1, 0, len(filename), 12_345_678) + filename
)
metadata_ciphertext = aead_encrypt(
    subkeys["metadata"], metadata_nonce, metadata_plaintext, metadata_aad
)

header_digest = patterned(32, 0xE0)
chunk_index = 7
chunk_plaintext = patterned(257, 0x42)
chunk_aad = (
    b"PVLT/v1/chunk"
    + struct.pack(">HH", 1, 1)
    + file_id
    + header_digest
    + struct.pack(">QII", chunk_index, len(chunk_plaintext), len(chunk_plaintext) + 16)
)
chunk_nonce = nonce_prefix + struct.pack(">Q", chunk_index)
chunk_ciphertext = aead_encrypt(
    subkeys["chunk"], chunk_nonce, chunk_plaintext, chunk_aad
)

header_mac_input = header_core + metadata_ciphertext
header_mac = hmac.new(subkeys["header"], header_mac_input, hashlib.sha256).digest()
full_header_digest = hashlib.sha256(header_mac_input + header_mac).digest()
footer_mac_input = (
    b"PVLTFTR1"
    + struct.pack(">HHQQ", 1, 0, 3, 12_345_678)
    + full_header_digest
)
footer_mac = hmac.new(subkeys["footer"], footer_mac_input, hashlib.sha256).digest()

vector = {
    "generator": {
        "python_cryptography": cryptography.__version__,
        "python_argon2_cffi": version("argon2-cffi"),
        "node_noble_ciphers": "2.4.0",
        "python_unicode_version": unicodedata.unidata_version,
        "note": "The Rust implementation pins Unicode 18.0.0; vector code points are stable and include one unassigned code point.",
    },
    "password_nfc": password_nfc,
    "password_nfd": password_nfd,
    "normalized_password_utf8_hex": password_bytes.hex(),
    "kdf": {
        "algorithm": "Argon2id",
        "version": "0x13",
        "memory_kib": 65536,
        "iterations": 3,
        "parallelism": 1,
        "salt_hex": salt.hex(),
        "kek_hex": kek.hex(),
    },
    "dek_hex": dek.hex(),
    "file_id_hex": file_id.hex(),
    "nonce_prefix_hex": nonce_prefix.hex(),
    "subkeys_hex": {name: key.hex() for name, key in subkeys.items()},
    "wrap": {
        "nonce_hex": wrap_nonce.hex(),
        "aad_hex": wrap_aad.hex(),
        "wrapped_dek_hex": wrapped_dek.hex(),
    },
    "header_core_hex": header_core.hex(),
    "metadata": {
        "nonce_hex": metadata_nonce.hex(),
        "aad_hex": metadata_aad.hex(),
        "plaintext_hex": metadata_plaintext.hex(),
        "ciphertext_hex": metadata_ciphertext.hex(),
    },
    "header_mac_input_hex": header_mac_input.hex(),
    "header_mac_hex": header_mac.hex(),
    "full_header_digest_hex": full_header_digest.hex(),
    "chunk": {
        "index": chunk_index,
        "nonce_hex": chunk_nonce.hex(),
        "aad_hex": chunk_aad.hex(),
        "plaintext_hex": chunk_plaintext.hex(),
        "ciphertext_hex": chunk_ciphertext.hex(),
    },
    "chunk_header_digest_hex": header_digest.hex(),
    "footer_mac_input_hex": footer_mac_input.hex(),
    "footer_mac_hex": footer_mac.hex(),
}

OUTPUT.write_text(json.dumps(vector, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
print(f"wrote {OUTPUT}")
