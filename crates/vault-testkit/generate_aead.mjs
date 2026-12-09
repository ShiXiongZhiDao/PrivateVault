import fs from "node:fs";

const moduleUrl = process.env.NOBLE_CIPHERS_URL ?? "@noble/ciphers/chacha.js";
const { xchacha20poly1305 } = await import(moduleUrl);
const request = JSON.parse(fs.readFileSync(0, "utf8"));
const decode = (value) => Uint8Array.from(Buffer.from(value, "hex"));
const ciphertext = xchacha20poly1305(
  decode(request.key_hex),
  decode(request.nonce_hex),
  decode(request.aad_hex),
).encrypt(decode(request.plaintext_hex));
process.stdout.write(Buffer.from(ciphertext).toString("hex"));
