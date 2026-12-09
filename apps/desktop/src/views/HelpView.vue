<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { LockKeyhole, UnlockKeyhole, ShieldCheck, KeyRound } from "@lucide/vue";

const { t, tm } = useI18n();
const encryptSteps = computed(() => tm("help.encryptSteps") as string[]);
const decryptSteps = computed(() => tm("help.decryptSteps") as string[]);
</script>

<template>
  <main class="page">
    <header><p class="eyebrow">Private Vault</p><h1>{{ t("help.title") }}</h1><p>{{ t("help.intro") }}</p></header>
    <section class="grid">
      <article><span><LockKeyhole :size="24" /></span><h2>{{ t("help.encryptTitle") }}</h2><ol><li v-for="step in encryptSteps" :key="step">{{ step }}</li></ol></article>
      <article><span><UnlockKeyhole :size="24" /></span><h2>{{ t("help.decryptTitle") }}</h2><ol><li v-for="step in decryptSteps" :key="step">{{ step }}</li></ol></article>
      <article><span><ShieldCheck :size="24" /></span><h2>{{ t("help.verifyTitle") }}</h2><p>{{ t("help.verifyDesc") }}</p></article>
      <article class="warning"><span><KeyRound :size="24" /></span><h2>{{ t("help.safetyTitle") }}</h2><p>{{ t("help.safetyDesc") }}</p></article>
    </section>
  </main>
</template>

<style scoped>
.page { max-width: 960px; margin: 0 auto; padding: 46px 48px; }
.eyebrow { margin: 0 0 10px; color: var(--gold-strong); font-size: 11px; font-weight: 700; letter-spacing: .16em; text-transform: uppercase; }
h1 { margin: 0; font-size: 34px; }
header > p:last-child { color: var(--muted); font-size: 13px; line-height: 1.8; }
.grid { display: grid; grid-template-columns: 1fr 1fr; gap: 18px; margin-top: 30px; }
article { background: var(--surface); border: 1px solid var(--line); border-radius: 14px; padding: 24px; }
article > span { color: var(--gold-strong); }
h2 { margin: 16px 0 12px; font-size: 16px; }
ol { margin: 0; padding-left: 22px; color: var(--muted); font-size: 12px; line-height: 2; list-style: decimal; }
p { color: var(--muted); font-size: 12px; line-height: 1.9; }
.warning { background: var(--gold-soft); }
</style>
