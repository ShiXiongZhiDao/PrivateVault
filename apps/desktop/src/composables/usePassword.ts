import { computed, ref, watch } from "vue";

const ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*-_=+";

function randomIndex(max: number): number {
  const values = new Uint32Array(1);
  const limit = Math.floor(0x1_0000_0000 / max) * max;
  do {
    crypto.getRandomValues(values);
  } while (values[0] >= limit);
  return values[0] % max;
}

export function usePassword() {
  const password = ref("");
  const confirm = ref("");
  const generated = ref(false);

  watch(password, (value) => {
    if (generated.value && value !== confirm.value) generated.value = false;
  });

  const strength = computed(() => {
    const value = password.value;
    const normalizedLength = Array.from(value.normalize("NFC")).length;
    if (!value || value.length < 8 || normalizedLength < 8) return 0;
    let score = 0;
    if (normalizedLength >= 8) score++;
    if (normalizedLength >= 16) score++;
    if (/[a-z]/.test(value) && /[A-Z]/.test(value)) score++;
    if (/\d/.test(value) && /[^a-zA-Z0-9]/.test(value)) score++;
    return Math.min(4, score);
  });

  function generate(length = 20) {
    const values = new Uint8Array(length);
    for (let index = 0; index < length; index++) values[index] = randomIndex(ALPHABET.length);
    password.value = Array.from(values, (value) => ALPHABET[value]).join("");
    confirm.value = password.value;
    generated.value = true;
  }

  function clear() {
    password.value = "";
    confirm.value = "";
    generated.value = false;
  }

  return { password, confirm, generated, strength, generate, clear };
}
