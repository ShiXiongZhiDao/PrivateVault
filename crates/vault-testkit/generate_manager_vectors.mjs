import { createHash, createHmac, hkdfSync } from "node:crypto";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const { xchacha20poly1305 } = await import("@noble/ciphers/chacha.js");

const here = dirname(fileURLToPath(import.meta.url));
const output = join(here, "..", "vault-manager-testkit", "vectors", "manager-v1.json");
const hex = (value) => Buffer.from(value).toString("hex");
const unhex = (value) => Buffer.from(value, "hex");
const sha256 = (value) => createHash("sha256").update(value).digest();
const hmac = (key, value) => createHmac("sha256", key).update(value).digest();
const hkdf = (ikm, label) => Buffer.from(hkdfSync("sha256", ikm, Buffer.alloc(32), Buffer.from(label), 32));
const seal = (key, nonce, aad, plaintext) => Buffer.from(xchacha20poly1305(key, nonce, aad).encrypt(plaintext));

function pvo1Vector(id, plaintext) {
  const vmk = Buffer.from("11".repeat(32), "hex");
  const vaultId = Buffer.from("22".repeat(16), "hex");
  const objectId = Buffer.from("33".repeat(16), "hex");
  const dek = Buffer.from("44".repeat(32), "hex");
  const noncePrefix = Buffer.from("55".repeat(16), "hex");
  const wrapNonce = Buffer.from("66".repeat(24), "hex");
  const blockSize = 1024 * 1024;
  const blockCount = Math.ceil(plaintext.length / blockSize);
  const wrapKey = hkdf(vmk, "private-vault/pvmv/v1/object-wrap");
  const wrapAad = Buffer.concat([Buffer.from("PVMV/v1/object-dek-wrap"), vaultId, objectId, wrapNonce]);
  const wrappedDek = seal(wrapKey, wrapNonce, wrapAad, dek);
  const headerKey = hkdf(dek, "private-vault/pvmv/v1/object-header");
  const footerKey = hkdf(dek, "private-vault/pvmv/v1/object-footer");
  const chunkKey = hkdf(dek, "private-vault/pvmv/v1/object-chunk");

  const header = Buffer.alloc(180);
  header.write("PVO1", 0, "ascii");
  header.writeUInt16LE(1, 4);
  header.writeUInt16LE(1, 6);
  vaultId.copy(header, 8);
  objectId.copy(header, 24);
  header.writeUInt32LE(blockSize, 40);
  header.writeBigUInt64LE(BigInt(plaintext.length), 44);
  header.writeBigUInt64LE(BigInt(blockCount), 52);
  noncePrefix.copy(header, 60);
  wrapNonce.copy(header, 76);
  wrappedDek.copy(header, 100);
  hmac(headerKey, header.subarray(0, 148)).copy(header, 148);
  const digest = sha256(header);

  const chunks = [];
  for (let index = 0; index < blockCount; index++) {
    const start = index * blockSize;
    const block = plaintext.subarray(start, Math.min(start + blockSize, plaintext.length));
    const nonce = Buffer.alloc(24);
    noncePrefix.copy(nonce, 0);
    nonce.writeBigUInt64BE(BigInt(index), 16);
    const aad = Buffer.concat([
      Buffer.from("PVMV/v1/object-chunk"),
      Buffer.from([1, 0, 1, 0]),
      vaultId,
      objectId,
      digest,
      (() => { const value = Buffer.alloc(8); value.writeBigUInt64LE(BigInt(index)); return value; })(),
      (() => { const value = Buffer.alloc(8); value.writeBigUInt64LE(BigInt(plaintext.length)); return value; })(),
      (() => { const value = Buffer.alloc(4); value.writeUInt32LE(block.length); return value; })(),
      (() => { const value = Buffer.alloc(4); value.writeUInt32LE(block.length + 16); return value; })(),
    ]);
    chunks.push(seal(chunkKey, nonce, aad, block));
  }

  const footer = Buffer.alloc(92);
  footer.write("PVO1FTR1", 0, "ascii");
  footer.writeUInt16LE(1, 8);
  footer.writeUInt16LE(0, 10);
  footer.writeBigUInt64LE(BigInt(blockCount), 12);
  footer.writeBigUInt64LE(BigInt(plaintext.length), 20);
  digest.copy(footer, 28);
  hmac(footerKey, Buffer.concat([Buffer.from("PVMV/v1/object-footer"), footer.subarray(0, 60)])).copy(footer, 60);

  const file = Buffer.concat([header, ...chunks, footer]);
  const full = plaintext.length <= 65536;
  return {
    id,
    format: "PVO1",
    inputs: {
      vmk_hex: hex(vmk),
      vault_id_hex: hex(vaultId),
      object_id_hex: hex(objectId),
      dek_hex: hex(dek),
      nonce_prefix_hex: hex(noncePrefix),
      wrap_nonce_hex: hex(wrapNonce),
      block_size: blockSize,
      plaintext_len: plaintext.length,
      plaintext_sha256: hex(sha256(plaintext)),
      ...(full ? { plaintext_hex: hex(plaintext) } : {}),
    },
    expected: {
      header_hex: hex(header),
      header_digest_hex: hex(digest),
      footer_hex: hex(footer),
      file_sha256: hex(sha256(file)),
      ...(full
        ? { chunk_hex: chunks.map(hex), file_hex: hex(file) }
        : { chunk_sha256: chunks.map((chunk) => hex(sha256(chunk))) }),
    },
  };
}

function pvt1Vector() {
  const vmk = Buffer.from("aa".repeat(32), "hex");
  const vaultId = Buffer.from("bb".repeat(16), "hex");
  const assetId = Buffer.from("cc".repeat(16), "hex");
  const thumbId = Buffer.from("dd".repeat(16), "hex");
  const nonce = Buffer.from("ee".repeat(24), "hex");
  const plaintext = Buffer.from(Array.from({ length: 64 }, (_, index) => index));
  const key = hkdf(vmk, "private-vault/pvmv/v1/thumbnail");
  const header = Buffer.alloc(89);
  header.write("PVT1", 0, "ascii");
  header.writeUInt16LE(1, 4);
  header.writeUInt16LE(1, 6);
  vaultId.copy(header, 8);
  assetId.copy(header, 24);
  thumbId.copy(header, 40);
  header.writeUInt8(1, 56);
  header.writeUInt16LE(320, 57);
  header.writeUInt16LE(240, 59);
  header.writeUInt32LE(plaintext.length, 61);
  nonce.copy(header, 65);
  const aad = Buffer.concat([Buffer.from("PVMV/v1/thumbnail"), header.subarray(0, 65)]);
  const ciphertext = seal(key, nonce, aad, plaintext);
  const file = Buffer.concat([header, ciphertext]);
  return {
    id: "pvt1-positive-001-jpeg",
    format: "PVT1",
    inputs: {
      vmk_hex: hex(vmk),
      vault_id_hex: hex(vaultId),
      asset_id_hex: hex(assetId),
      thumb_id_hex: hex(thumbId),
      nonce_hex: hex(nonce),
      mime: 1,
      width: 320,
      height: 240,
      plaintext_hex: hex(plaintext),
    },
    expected: {
      header_hex: hex(header),
      ciphertext_hex: hex(ciphertext),
      file_hex: hex(file),
      file_sha256: hex(sha256(file)),
    },
  };
}

const small = Buffer.from(Array.from({ length: 4096 }, (_, index) => index % 251));
const crossBlock = Buffer.from(Array.from({ length: 1024 * 1024 + 17 }, (_, index) => index % 251));
const vectors = [pvo1Vector("pvo1-positive-001-short-block", small), pvo1Vector("pvo1-positive-002-cross-block", crossBlock), pvt1Vector()];

mkdirSync(dirname(output), { recursive: true });
writeFileSync(output, JSON.stringify({ schema_version: 1, generator: "node-crypto+noble-ciphers-2.4.0", vectors }, null, 2));
console.log(`wrote ${vectors.length} vectors to ${output}`);
