<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { LockKeyhole, UnlockKeyhole, ShieldCheck, ArrowRight, Check } from "@lucide/vue";
import { api } from "../services/tauri";

const router = useRouter();
const { t } = useI18n();
const error = ref("");
let unlisten: (() => void) | undefined;

onMounted(() => {
  if (!("__TAURI_INTERNALS__" in window)) return;
  void getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type !== "drop" || event.payload.paths.length === 0) return;
    error.value = "";
    if (event.payload.paths.length !== 1) return void (error.value = t("errors.multiple_files"));
    const path = event.payload.paths[0];
    void api.getFileInfo(path).then((info) => {
      if (!info.isFile) return void (error.value = t("errors.not_file"));
      return router.push(path.toLowerCase().endsWith(".pvault")
        ? { name: "decrypt", query: { path } }
        : { name: "encrypt", query: { path } });
    }).catch(() => { error.value = t("errors.io_error"); });
  }).then((unlistenFn) => { unlisten = unlistenFn; });
});
onUnmounted(() => unlisten?.());
</script>

<template>
  <main class="home">
    <header class="page-heading">
      <p class="eyebrow">{{ t("home.eyebrow") }}</p>
      <h1>{{ t("home.title") }}</h1>
      <p>{{ t("home.intro") }}</p>
      <p v-if="error" class="error" role="alert">{{ error }}</p>
    </header>
    <section class="actions" aria-label="Main actions">
      <button class="action primary-action" @click="router.push({ name: 'encrypt' })">
        <span class="action-icon"><LockKeyhole :size="28" /></span>
        <span class="action-copy"><strong>{{ t("nav.encrypt") }}</strong><small>{{ t("home.encryptDesc") }}</small></span>
        <ArrowRight class="action-arrow" :size="21" />
      </button>
      <button class="action secondary-action" @click="router.push({ name: 'decrypt' })">
        <span class="action-icon"><UnlockKeyhole :size="28" /></span>
        <span class="action-copy"><strong>{{ t("nav.decrypt") }}</strong><small>{{ t("home.decryptDesc") }}</small></span>
        <ArrowRight class="action-arrow" :size="21" />
      </button>
    </section>
    <button class="verify-row" @click="router.push({ name: 'verify' })">
      <ShieldCheck :size="24" /><span><strong>{{ t("nav.verify") }}</strong><small>{{ t("home.verifyDesc") }}</small></span><ArrowRight :size="19" />
    </button>
    <section class="trust-strip" aria-label="Product guarantees">
      <span><Check :size="15" />{{ t("home.trust.container") }}</span>
      <span><Check :size="15" />{{ t("home.trust.recovery") }}</span>
      <span><Check :size="15" />{{ t("home.trust.authenticated") }}</span>
      <span><Check :size="15" />{{ t("home.trust.noOverwrite") }}</span>
    </section>
  </main>
</template>

<style scoped>
.home { position: relative; overflow: hidden; max-width: 900px; margin: 0 auto; padding: clamp(44px, 7.5vh, 78px) 56px 36px; }
.home::before { display: none; }
.page-heading, .actions, .verify-row, .trust-strip { position: relative; z-index: 1; }
.page-heading { max-width: 660px; }
.eyebrow { margin: 0 0 12px; color: var(--gold); font-size: 10.5px; font-weight: 700; letter-spacing: .24em; text-transform: uppercase; }
h1 { margin: 0; font-size: clamp(32px, 3.6vw, 42px); line-height: 1.22; letter-spacing: .01em; }
.page-heading > p:not(.error):last-child { margin: 16px 0 0; color: var(--muted); font-size: 13px; line-height: 1.9; max-width: 520px; }
.error { margin: 14px 0 0; color: var(--danger); font-size: 12px; }
.actions { display: grid; gap: 13px; margin-top: 34px; max-width: 640px; }
.action { width: 100%; min-height: 102px; border: 1px solid var(--line); border-radius: 13px; background: linear-gradient(160deg, var(--surface), var(--bg)); display: flex; align-items: center; gap: 18px; padding: 19px 22px; text-align: left; cursor: pointer; transition: border-color .18s ease, box-shadow .18s ease; }
.action:hover { border-color: color-mix(in srgb, var(--gold) 55%, var(--line)); }
.primary-action { border-color: color-mix(in srgb, var(--gold) 42%, transparent); background:
  linear-gradient(160deg, color-mix(in srgb, var(--gold) 8%, transparent), transparent 55%),
  linear-gradient(160deg, var(--surface-2), var(--surface));
  box-shadow: inset 0 1px 0 rgb(255 255 255 / 5%), var(--card-shadow); }
.primary-action::after { content: ""; position: absolute; inset: 0; border-radius: 13px; pointer-events: none; background: var(--card-glow); }
.primary-action { position: relative; }
.action-icon { width: 50px; height: 50px; border-radius: 50%; display: grid; place-items: center; border: 1px solid color-mix(in srgb, var(--gold) 40%, transparent); background: color-mix(in srgb, var(--gold) 6%, transparent); color: var(--gold); flex: 0 0 auto; }
.action-copy { display: grid; gap: 6px; flex: 1; }
.action-copy strong { font-family: var(--font-serif); font-weight: 700; font-size: 17.5px; letter-spacing: .02em; }
.action-copy small { color: var(--muted); font-size: 11px; }
.action-arrow { color: var(--gold); opacity: .85; }
.verify-row { margin-top: 13px; width: 100%; max-width: 640px; min-height: 62px; border: 1px solid var(--line); border-radius: 10px; background: color-mix(in srgb, var(--surface) 40%, transparent); display: flex; align-items: center; gap: 15px; padding: 0 22px; text-align: left; cursor: pointer; }
.verify-row:hover { border-color: color-mix(in srgb, var(--gold) 45%, var(--line)); }
.verify-row > svg:first-child { color: var(--gold); }
.verify-row > span { display: grid; gap: 4px; flex: 1; }
.verify-row strong { font-size: 12.5px; font-weight: 650; }
.verify-row small { color: var(--muted); font-size: 10.5px; }
.verify-row > svg:last-child { color: var(--gold); opacity: .8; }
.trust-strip { display: flex; flex-wrap: wrap; gap: 22px; margin-top: 26px; color: var(--muted); font-size: 10.5px; }
.trust-strip span { display: flex; align-items: center; gap: 6px; }
.trust-strip svg { color: var(--gold); }
</style>
