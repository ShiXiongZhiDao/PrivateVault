<script setup lang="ts">
/**
 * 真实金库门（ADR-0026，几何经 ADR-0027 / ADR-0029 / ADR-0031 修订）：
 * 参考 Animorio「The vault sign-in」移植（许可：自有项目使用，禁止原样转售/代码合集发布）。
 * 门体 = 程序化 SVG 机械门（行星齿轮组 24/15/54 齿真实啮合、6 栓随螺旋轨迹进出并藏于门厚、
 * 烟熏玻璃、100 刻度转盘 + 滚花旋钮 + 黄铜指针、门框六角螺栓 + 外置轴铰链、30u 门厚）+ GSAP 编排
 * （转盘弹簧联动、点击即时响应、拒绝动画、铰链开门 96° + 淡出）。
 * 材质由门皮变量（--pv-door-brass / --pv-door-steel）参数化。
 */
import { onBeforeUnmount, onMounted, ref } from "vue";
import gsap from "gsap";

const props = defineProps<{
  disabled: boolean;
  ariaLabel: string;
}>();

const emit = defineEmits<{
  "door-click": [];
  /** 成功序列：齿轮组收回螺栓、铰链开门开始（父级在此点亮内室暖光） */
  "gears-done": [];
  /** 成功序列播完（铰链开门稳定），父级读取内室圆并 confirmUnlock */
  opened: [];
  /** 拒绝动画中段：父级清空凭据输入（转盘随之自行回退一整圈） */
  "refuse-clear": [];
  /** 拒绝动画播完：父级显示错误文案并回焦点 */
  "refuse-done": [];
}>();

/* ---- 可调参数（参考版默认值） ---- */
const SPIN = 1; /* 每个字符的转盘刻度权重：1 为 20~75 刻度 */
const STIFFNESS = 170; /* 转盘弹簧刚度 */
const DAMPING = 13; /* 转盘阻尼 */
const DETENT = 0.75; /* 棘爪顿挫（0~0.95） */
const BOLTS = 0.8; /* 齿轮组收回螺栓时长（秒） */
const SWING = 1.4; /* 沉重开门时长（秒） */
const OPEN_ANGLE = 96; /* ADR-0031：开到刚过正侧面，内室完全无遮挡（>90° 后门体淡出） */
const SHAKE = 5; /* 拒绝时门体颤抖像素 */
const REFUSE_TIME = 1.9; /* 拒绝动画总时长（秒） */

const REDUCED = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
const RAD = Math.PI / 180;

/* ---- 行星齿轮组常量（(24+54)/3 为整数，三卫星轮同时啮合，参考版移植） ---- */
const M = 2.6;
const ZS = 24; /* 太阳轮齿数 */
const ZP = 15; /* 卫星轮齿数 */
const ZR = 54; /* 内齿圈齿数 */
const PLANET_AT = (M * (ZS + ZP)) / 2; /* 卫星轮轴心半径 */
const PLANETS = [-30, 90, 210];
const CAM = 24; /* 凸轮环收回螺栓所需角度 */
const DRIVE = (CAM * ZR) / ZS; /* 转盘驱动太阳轮的角度（= 54°） */
const PIN_LOCK = 85; /* 螺栓销锁定半径 */
const PIN_OPEN = 76.5; /* 螺栓销收回半径 */
const TRAVEL = PIN_LOCK - PIN_OPEN;
const BOLT_LEN = 28;
/* ADR-0027 D6：6 栓，铰侧留空——删除 157.5°/202.5°（与左缘铰链扇区冲突） */
const BOLT_ANGLES = [22.5, 67.5, 112.5, 247.5, 292.5, 337.5];
const EDGE = 12; /* ADR-0027 D1：门厚 12 层 × 2.5u = 30u（门盘直径的 14.4%） */
const EDGE_STEP = 2.5; /* 每层 translateZ 步距（u） */
const HINGE_AXIS = -119; /* ADR-0027 D2：铰链轴外移半个门厚（门板缘 104 + 15） */
const HINGE_AXIS_PCT = `${(((HINGE_AXIS + 128) / 256) * 100).toFixed(3)}%`; /* SVG x=-119 → 元素内 (-119+128)/256 = 3.516% */
const HINGE_Y = 36; /* 框双铰节 / 门侧铰叶的 y 位置（±36，四角半径 125.9 < 128） */
const BOLT_IN_R = 90; /* ADR-0027 D4：机芯层掩膜上限（玻璃 91 内留 1u） */
const BOLT_OUT_R = 106.3; /* 门外栓头层掩膜下限（止口唇外缘 106.2 之外 0.1u） */

/* ---- SVG 路径助手（参考版移植） ---- */
const pt = (r: number, a: number) => `${(r * Math.cos(a)).toFixed(2)} ${(r * Math.sin(a)).toFixed(2)}`;
const circlePath = (r: number) => `M${r} 0A${r} ${r} 0 1 1 ${-r} 0A${r} ${r} 0 1 1 ${r} 0Z`;
/** 齿轮齿形路径：z 齿、模数 m；internal 时齿朝内（内齿圈） */
function gearPath(z: number, m: number, internal: boolean) {
  const rp = (m * z) / 2;
  const tipR = internal ? rp - m : rp + m;
  const rootR = internal ? rp + 1.25 * m : rp - 1.25 * m;
  const step = (2 * Math.PI) / z;
  const tip = step * 0.16;
  const root = step * 0.29;
  let d = `M${pt(rootR, -root)}`;
  for (let k = 0; k < z; k++) {
    const c = k * step;
    d += `L${pt(tipR, c - tip)}A${tipR} ${tipR} 0 0 1 ${pt(tipR, c + tip)}L${pt(rootR, c + root)}A${rootR} ${rootR} 0 0 1 ${pt(rootR, c + step - root)}`;
  }
  return `${d}Z`;
}

/* ---- 静态路径字符串（运行时只更新齿轮相位/螺栓位移） ---- */
const camTeethPath = `${circlePath(89)}${gearPath(ZR, M, true)}`;
const planetPath = gearPath(ZP, M, false);
const hexPath = (() => {
  let d = "";
  for (let s = 0; s < 6; s++) d += `${s ? "L" : "M"}${pt(3.1, (s * 60 + 30) * RAD)}`;
  return `${d}Z`;
})();
const ringPath = `${circlePath(126)}${circlePath(106)}`;
/* 刻度盘：100 刻度（每 10 加长），数字每 10 一个 */
const marks = Array.from({ length: 100 }, (_, n) => {
  const a = (n * 3.6 - 90) * RAD;
  const len = n % 10 === 0 ? 5.6 : n % 5 === 0 ? 4.2 : 2.6;
  return { d: `M${pt(38.6 - len, a)}L${pt(38.6, a)}`, thick: n % 5 === 0 };
});
const thinMarks = marks.filter((m) => !m.thick).map((m) => m.d).join("");
const thickMarks = marks.filter((m) => m.thick).map((m) => m.d).join("");
const numbers = Array.from({ length: 10 }, (_, n) => ({ n: n * 10, deg: n * 36 }));

/* ---- 机械状态：转盘弹簧 + 齿轮相位（参考版移植） ---- */
const train = { d: 0 }; /* 转盘驱动太阳轮的角度，0 → DRIVE */
const dial = { a: 0, v: 0, target: 0, base: 0, running: false };
const planetAngle = (th: number, sun: number) => th + 180 - 180 / ZP + (ZS / ZP) * (th - sun);
const ringAngle = (sun: number) => {
  const th = PLANETS[0];
  return th - (ZP / ZR) * (th - planetAngle(th, sun)) - 180 / ZR;
};
const camBase = ringAngle(0);

/* ---- 元素引用 ---- */
const bodyEl = ref<HTMLElement | null>(null);
const camTeethEl = ref<SVGGElement | null>(null);
const camEl = ref<SVGGElement | null>(null);
const planetTurns = ref<SVGGElement[]>([]);
const boltMoves = ref<SVGGElement[]>([]);
const boltOutMoves = ref<SVGGElement[]>([]); /* ADR-0027 D4：门外栓头层（与门内杆身同步位移） */
const dialEl = ref<HTMLElement | null>(null);
const alarmEl = ref<HTMLElement | null>(null);
const slideEl = ref<HTMLElement | null>(null); /* 拒绝动画时门场景整体微抖目标 */
let tl: gsap.core.Timeline | null = null;

/* 齿轮相位：齿圈/凸轮/卫星轮旋转 + 螺栓位移 + 转盘（参考版 drawGears/drawDial 移植） */
function drawGears() {
  const sun = train.d;
  const ring = ringAngle(sun);
  camTeethEl.value?.setAttribute("transform", `rotate(${ring.toFixed(3)})`);
  camEl.value?.setAttribute("transform", `rotate(${(ring - camBase).toFixed(3)})`);
  planetTurns.value.forEach((p, i) => p.setAttribute("transform", `rotate(${planetAngle(PLANETS[i], sun).toFixed(3)})`));
  const f = clamp(sun / DRIVE, -0.2, 1.05);
  boltMoves.value.forEach((b) => b.setAttribute("transform", `translate(${(-TRAVEL * f).toFixed(3)} 0)`));
  boltOutMoves.value.forEach((b) => b.setAttribute("transform", `translate(${(-TRAVEL * f).toFixed(3)} 0)`));
  drawDial();
}
/* 棘爪顿挫：显示角 = a − k·sin(2πa/3.6)·3.6/2π（k<1 时单调，转盘减速时在每格上顿挫） */
const detent = clamp(DETENT, 0, 0.95);
function drawDial() {
  const a = dial.a;
  const shown = a - ((detent * 3.6) / (2 * Math.PI)) * Math.sin((2 * Math.PI * a) / 3.6);
  if (dialEl.value) dialEl.value.style.transform = `rotate(${(shown + train.d).toFixed(3)}deg)`;
}

/* 转盘弹簧（GSAP ticker 驱动；拉力限 60°，长行程匀速、末段振荡） */
function stepDial(_time: number, deltaMs: number) {
  const dt = Math.min(deltaMs / 1000, 1 / 30);
  const pull = clamp(dial.target - dial.a, -60, 60);
  dial.v += (STIFFNESS * pull - DAMPING * dial.v) * dt;
  dial.a += dial.v * dt;
  if (Math.abs(dial.v) < 0.4 && Math.abs(dial.target - dial.a) < 0.04) {
    dial.a = dial.target;
    dial.v = 0;
    stopDial();
  }
  drawDial();
}
function startDial() {
  if (REDUCED) {
    dial.a = dial.target;
    drawDial();
    return;
  }
  if (dial.running) return;
  dial.running = true;
  gsap.ticker.add(stepDial);
}
function stopDial() {
  if (!dial.running) return;
  dial.running = false;
  gsap.ticker.remove(stepDial);
}
/* 每个字符的刻度权重：20~75 刻度、左右交替（参考版 combination 移植） */
function combination(value: string) {
  let t = 0;
  [...value].forEach((ch, i) => {
    const n = 20 + (((ch.codePointAt(0) ?? 0) * 37) % 56);
    t += (i % 2 ? -1 : 1) * Math.round(n * SPIN) * 3.6;
  });
  return t;
}
const nearestTurn = (a: number) => Math.round(a / 360) * 360;
/* 转盘回零（取最近的整圈，弹簧归位 0.25~0.55s），返回时间轴进度 */
function toZero(at: number) {
  const zero = nearestTurn(dial.a);
  stopDial();
  dial.v = 0;
  if (REDUCED) {
    dial.a = zero;
    drawDial();
    return at;
  }
  const dur = clamp(Math.abs(zero - dial.a) / 360, 0.25, 0.55);
  tl?.to(dial, { a: zero, duration: dur, ease: "power2.inOut", onUpdate: drawDial }, at);
  return at + dur;
}
function killTimeline() {
  if (tl) {
    tl.kill();
    tl = null;
  }
  const targets: (object | null)[] = [bodyEl.value!, slideEl.value!, alarmEl.value!, dial, train];
  gsap.killTweensOf(targets.filter((t): t is object => t !== null));
}

/* ---- 对外方法（WelcomeView 状态机驱动） ---- */
/** 输入联动：密码/恢复码每键入/删除一个字符，转盘按其权重转动/回退（ADR-0026 决策 5） */
function onInput(value: string) {
  dial.target = dial.base + combination(value);
  startDial();
}
/** 校验中：点击解锁后立即让机构运转（真实环境 KDF 可能耗时数百毫秒以上，画面不得静止，
 *  否则用户以为卡死/损坏）。齿圈与卫星轮缓慢往复；一个循环压缩到 0.5s，校验一返回立即接正式序列。 */
let pendingTl: gsap.core.Timeline | null = null;
/** 待验证可衔接：记录当前齿轮角度与转盘角度，供成功/拒绝序列接管时平滑过渡（不留冻结空档） */
let pendingActive = false;
function playPending() {
  stopPending();
  if (REDUCED) return;
  pendingActive = true;
  const tilt = { v: train.d };
  pendingTl = gsap.timeline({ repeat: -1, defaults: { ease: "sine.inOut" } });
  pendingTl
    .to(tilt, { v: 6, duration: 0.22, onUpdate: () => { train.d = tilt.v; drawGears(); } })
    .to(tilt, { v: -3, duration: 0.16, onUpdate: () => { train.d = tilt.v; drawGears(); } })
    .to(tilt, { v: 0, duration: 0.12, onUpdate: () => { train.d = tilt.v; drawGears(); } });
}
function stopPending() {
  if (pendingTl) {
    pendingTl.kill();
    pendingTl = null;
  }
  pendingActive = false;
}
/** 成功序列：转盘对齐（点击即时响应已接管时跳过回零）→ 齿轮组收回 6 栓 → 咚 →
 *  铰链开门（96°+4° 过冲回弹）→ 越过 90° 后门体淡出（ADR-0031）。 */
function playOpen() {
  /* 待验证摆动中直接接管：先把转盘目标角度对齐到当前角度（避免回零空档卡住齿轮），
     再从当前齿轮角度直接收栓——保证「点解锁→齿轮动→收栓」全程无冻结。 */
  const fromPending = pendingActive;
  if (fromPending) {
    stopDial();
    dial.v = 0;
    dial.a = dial.target;
    dial.base = nearestTurn(dial.target);
    drawDial();
  }
  stopPending();
  killTimeline();
  const t = gsap.timeline({ onComplete: () => emit("opened") });
  tl = t;
  let at = fromPending ? 0 : toZero(0.05);
  if (REDUCED) {
    /* reduced-motion：直接到位，opened 由 timeline onComplete 统一发出（不重复 emit） */
    t.call(() => {
      train.d = DRIVE;
      drawGears();
    }, undefined, at)
      .call(() => emit("gears-done"), undefined, at)
      .to(bodyEl.value!, { opacity: 0, duration: 0.3, ease: "power1.inOut" }, at);
    return;
  }
  t.to(train, { d: DRIVE, duration: BOLTS, ease: "power2.inOut", onUpdate: drawGears }, at + 0.05);
  at += 0.05 + BOLTS;
  /* 螺栓入位时门体一震（咚） */
  t.fromTo(bodyEl.value!, { x: 0 }, { keyframes: { x: [0, 1.6, -0.8, 0] }, duration: 0.18, ease: "none" }, at - 0.04);
  const swing = Math.max(0.5, SWING);
  const angle = clamp(OPEN_ANGLE, 20, 140);
  /* ADR-0031：开到 96°（刚过正侧面，内室完全无遮挡）→ 越过 90° 后门体淡出，
     避免留下一块悬浮的门背钢板，也避免大角度下门放大飞出画框在小窗口被裁切 */
  t.call(() => emit("gears-done"), undefined, at + 0.1)
    .to(bodyEl.value!, { rotationY: -(angle + 4), transformOrigin: `${HINGE_AXIS_PCT} 50%`, duration: swing, ease: "power2.inOut" }, at + 0.1)
    .to(bodyEl.value!, { rotationY: -angle, duration: 0.5, ease: "sine.inOut" }, at + 0.1 + swing)
    /* ADR-0031：回稳到 96° 后再停 0.12s，才开始 0.3s 淡出（与验收条款「稳定后 0.12s 起淡出」一致） */
    .to(bodyEl.value!, { opacity: 0, duration: 0.3, ease: "power1.in" }, at + 0.1 + swing + 0.5 + 0.12);
}
/** 拒绝动画：转盘回零 → 螺栓半收反弹（relocker）→ 门体颤抖 + 场景微抖 + 门缝红圈警报 →
 *  凭据清空 + 转盘自行回退一整圈（ADR-0026 决策 3） */
function playRefuse() {
  /* 与 playOpen 同理：待验证摆动中直接接管，避免转盘回零空档让齿轮冻结 */
  const fromPending = pendingActive;
  if (fromPending) {
    stopDial();
    dial.v = 0;
    dial.a = dial.target;
    dial.base = nearestTurn(dial.target);
    drawDial();
  }
  stopPending();
  killTimeline();
  const t = gsap.timeline({ onComplete: () => emit("refuse-done") });
  tl = t;
  const at = fromPending ? 0 : toZero(0);
  if (REDUCED) {
    /* reduced-motion：一次性 emit 两个事件后返回（空时间轴的 onComplete 也会触发，但尽量避免重复） */
    emit("refuse-clear");
    emit("refuse-done");
    t.kill();
    tl = null;
    return;
  }
  t.to(train, { d: DRIVE * 0.2, duration: 0.2, ease: "power2.in", onUpdate: drawGears }, at + 0.04)
    .to(train, { d: 0, duration: 0.8, ease: "elastic.out(1.1, 0.32)", onUpdate: drawGears }, at + 0.24)
    .fromTo(
      bodyEl.value!,
      { x: 0, rotation: 0 },
      {
        keyframes: {
          x: [0, -SHAKE, SHAKE * 0.85, -SHAKE * 0.6, SHAKE * 0.4, -SHAKE * 0.18, 0],
          rotation: [0, -0.8, 0.6, -0.45, 0.25, -0.1, 0],
          easeEach: "sine.inOut",
        },
        duration: 0.56,
        ease: "none",
      },
      at + 0.24,
    )
    .fromTo(slideEl.value!, { y: 0 }, { keyframes: { y: [0, 1.2, -0.8, 0.4, 0] }, duration: 0.3, ease: "none" }, at + 0.24)
    .to(alarmEl.value!, { opacity: 1, duration: 0.1 }, at + 0.24)
    .to(alarmEl.value!, { opacity: 0, duration: 0.7, ease: "power1.in" }, at + 0.6)
    .call(() => {
      emit("refuse-clear");
      dial.base = nearestTurn(dial.a) - 360;
      dial.target = dial.base;
      startDial();
    }, undefined, at + 0.75)
    .to({}, { duration: Math.max(0, REFUSE_TIME - (at + 0.75)) }, at + 0.75);
}
/** 复位：取消/关闭托盘时回到锁定态（转盘归零、螺栓复位、动画清杀） */
function reset() {
  stopPending();
  killTimeline();
  stopDial();
  dial.a = 0;
  dial.v = 0;
  dial.base = 0;
  dial.target = 0;
  train.d = 0;
  gsap.set(bodyEl.value!, { clearProps: "transform,opacity" });
  gsap.set(alarmEl.value!, { clearProps: "opacity" });
  /* 拒绝动画对 slideEl 写入过 keyframes 位移（y 抖动），必须清除，否则会覆盖 open 态的左移让位 */
  if (slideEl.value) gsap.set(slideEl.value, { clearProps: "transform" });
  drawGears();
}

defineExpose({ onInput, playPending, playOpen, playRefuse, reset });

onMounted(() => {
  /* 门体位于门场景 slide 内（门框/警报/门体为组件片段根，父元素即 slide） */
  slideEl.value = bodyEl.value?.parentElement ?? null;
});
onBeforeUnmount(() => {
  /* ADR-0026 决策 8：卸载清理全部时间轴与 ticker（pendingTl 是 repeat:-1，必须一并停止） */
  stopPending();
  killTimeline();
  stopDial();
});
</script>

<template>
  <!-- 门框（静态）：门洞钢环 + 6 锁座槽 + 门止口/门封 + 7 六角螺栓 + 外置轴双铰节（ADR-0027） -->
  <div class="pv-door-frame" aria-hidden="true">
    <svg class="pv-door-frame-svg" viewBox="-128 -128 256 256">
      <defs>
        <linearGradient id="pv-frame-g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 80%, #fff)" />
          <stop offset=".5" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 52%, #000)" />
          <stop offset="1" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 26%, #000)" />
        </linearGradient>
        <linearGradient id="pv-hex-g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 92%, #fff)" />
          <stop offset="1" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 38%, #000)" />
        </linearGradient>
        <linearGradient id="pv-knuckle-g" x1="0" y1="0" x2="1" y2="0">
          <stop offset="0" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 42%, #000)" />
          <stop offset=".42" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 90%, #fff)" />
          <stop offset=".6" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 66%, #fff)" />
          <stop offset="1" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 36%, #000)" />
        </linearGradient>
        <linearGradient id="pv-stop-g" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 95%, #fff)" />
          <stop offset="1" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 50%, #000)" />
        </linearGradient>
      </defs>
      <path :d="ringPath" fill="url(#pv-frame-g)" fill-rule="evenodd" />
      <circle r="125.6" fill="none" stroke="rgba(255,255,255,.12)" stroke-width=".8" />
      <circle r="107.2" fill="none" stroke="rgba(0,0,0,.6)" stroke-width="2.4" />
      <circle r="108.6" fill="none" stroke="rgba(255,255,255,.1)" stroke-width=".6" />
      <!-- ADR-0027 D3：门止口唇（框内缘亮钢细环，门闭合的落点）；外侧加一道暗线分隔，保证浅色皮肤下可辨 -->
      <circle r="106.9" fill="none" stroke="rgba(0,0,0,.45)" stroke-width="1" />
      <circle r="105.8" fill="none" stroke="url(#pv-stop-g)" stroke-width="1.6" />
      <!-- ADR-0027 D3：门封（哑光深色环，位于门板缘与框止口之间的 2u 缝） -->
      <circle r="105" fill="none" stroke="rgba(12,14,17,.92)" stroke-width="2" />
      <circle r="105.9" fill="none" stroke="rgba(255,255,255,.07)" stroke-width=".4" />
      <!-- 6 锁座槽（6 栓入位槽；铰侧无栓故无槽，D6） -->
      <g v-for="th in BOLT_ANGLES" :key="`keep${th}`" :transform="`rotate(${th})`">
        <rect x="103" y="-5.4" width="14.5" height="10.8" rx="2" fill="#07080a" />
        <rect x="116.6" y="-5.4" width="0.9" height="10.8" fill="rgba(255,255,255,.08)" />
      </g>
      <!-- 7 六角螺栓（跳过 4 号位，参考版） -->
      <g v-for="k in 7" :key="`hex${k}`" :transform="`rotate(${k * 45}) translate(118 0)`">
        <path :d="hexPath" fill="url(#pv-hex-g)" stroke="rgba(10,12,14,.6)" stroke-width="0.4" />
        <circle r="1.3" fill="rgba(20,24,28,.55)" />
      </g>
      <!-- ADR-0027 D2：框双铰节（y ±36，x −119…−111；四角半径 125.9 < 128），并开让位切口 -->
      <g v-for="hy in [-HINGE_Y, HINGE_Y]" :key="`hinge${hy}`">
        <rect x="-119" :y="hy - 7" width="10" height="13" rx="2" fill="#14171a" />
        <rect x="-119" :y="hy - 5" width="8" height="10" rx="2.5" fill="url(#pv-knuckle-g)" stroke="rgba(255,255,255,.12)" stroke-width=".5" />
        <circle cx="-115" :cy="hy" r="1.5" fill="#8e969d" />
      </g>
    </svg>
  </div>

  <!-- 门缝警报红圈（拒绝动画时闪亮，ADR-0026 决策 3） -->
  <span ref="alarmEl" class="pv-door-alarm" aria-hidden="true"></span>

  <!-- 门体（GSAP 铰链旋转，绕左缘 9.375% 50%；厚度圆盘 translateZ 阶梯） -->
  <div ref="bodyEl" class="pv-door-body">
    <!-- ADR-0027 D1：门体厚度 12 层 × 2.5u = 30u；背面为 depth 层，侧面由 .pv-door-rim 收口 -->
    <span v-for="i in EDGE" :key="`edge${i}`" class="pv-door-edge" :class="{ back: i === EDGE }" :style="{ transform: `translateZ(calc(var(--door-u) * ${-i * EDGE_STEP}))` }" aria-hidden="true"></span>
    <!-- ADR-0027 D2：门侧铰叶（随门旋转，闭合时压在框正面） -->
    <span v-for="hy in [-HINGE_Y, HINGE_Y]" :key="`leaf${hy}`" class="pv-door-leaf" :style="{ top: `${((hy + 128) / 256) * 100}%` }" aria-hidden="true"></span>
    <button class="pv-door-front" type="button" :disabled="disabled" :aria-label="ariaLabel" @click="emit('door-click')">
      <!-- ADR-0027 D1：门缘圆柱侧面（深钢环 + 上缘高光），读作有厚度的门而非叠片 -->
      <span class="pv-door-rim" aria-hidden="true"></span>
      <!-- 门面：拉丝钢圆盘（皮肤变量材质） -->
      <span class="pv-door-plate" aria-hidden="true"></span>
      <!-- 机械层：珍珠纹表盘底 + 齿圈/凸轮 + 卫星轮 + 螺栓 + 滑轨（烟熏玻璃下） -->
      <svg class="pv-door-mech" viewBox="-128 -128 256 256" aria-hidden="true">
        <defs>
          <linearGradient id="pv-brass-g" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" style="stop-color: color-mix(in srgb, var(--pv-door-brass) 88%, #fff)" />
            <stop offset=".45" style="stop-color: var(--pv-door-brass)" />
            <stop offset="1" style="stop-color: color-mix(in srgb, var(--pv-door-brass) 42%, #000)" />
          </linearGradient>
          <linearGradient id="pv-steel-g" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 92%, #fff)" />
            <stop offset=".5" style="stop-color: var(--pv-door-steel)" />
            <stop offset=".78" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 82%, #fff)" />
            <stop offset="1" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 42%, #000)" />
          </linearGradient>
          <linearGradient id="pv-bolt-g" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 38%, #000)" />
            <stop offset=".38" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 95%, #fff)" />
            <stop offset=".55" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 72%, #fff)" />
            <stop offset="1" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 30%, #000)" />
          </linearGradient>
          <radialGradient id="pv-blue-g" cx=".35" cy=".3" r=".8">
            <stop offset="0" stop-color="#7fa6ec" />
            <stop offset=".45" stop-color="#2f5bb3" />
            <stop offset="1" stop-color="#16295a" />
          </radialGradient>
          <radialGradient id="pv-perl-g" cx=".5" cy=".5" r=".5">
            <stop offset="0" stop-color="#3b4248" />
            <stop offset=".72" stop-color="#20252a" />
            <stop offset="1" stop-color="#31373c" />
          </radialGradient>
          <pattern id="pv-perl-p" width="9" height="8" patternUnits="userSpaceOnUse">
            <rect width="9" height="8" fill="#1d2125" />
            <circle cx="0" cy="0" r="5.2" fill="url(#pv-perl-g)" />
            <circle cx="9" cy="0" r="5.2" fill="url(#pv-perl-g)" />
            <circle cx="4.5" cy="4" r="5.2" fill="url(#pv-perl-g)" />
            <circle cx="0" cy="8" r="5.2" fill="url(#pv-perl-g)" />
            <circle cx="9" cy="8" r="5.2" fill="url(#pv-perl-g)" />
          </pattern>
          <!-- ADR-0027 D4：机芯层螺栓只在玻璃内（r ≤ BOLT_IN_R）显示，栓体藏于门厚 -->
          <mask id="pv-bolt-in-mask" maskUnits="userSpaceOnUse" x="-128" y="-128" width="256" height="256">
            <circle :r="BOLT_IN_R" fill="#fff" />
          </mask>
        </defs>
        <circle r="92" fill="url(#pv-perl-p)" />
        <circle r="91.4" fill="none" stroke="rgba(0,0,0,.55)" stroke-width="1.4" />
        <!-- 齿圈 + 凸轮（内齿 + 6 螺旋槽，齿圈旋转驱动卫星轮、凸轮拉回螺栓） -->
        <g ref="camTeethEl">
          <path :d="camTeethPath" fill="url(#pv-steel-g)" fill-rule="evenodd" stroke="rgba(30,34,38,.7)" stroke-width="0.5" />
        </g>
        <!-- 凸轮环本体边缘线（随齿圈旋转）；ADR-0029 v3 起不再绘制刻线，保持门面干净 -->
        <g ref="camEl">
          <circle r="88.4" fill="none" stroke="rgba(255,255,255,.35)" stroke-width="0.6" />
        </g>
        <!-- 三卫星轮（黄铜齿轮 + 轴孔 + 发蓝螺丝） -->
        <g v-for="(th, pi) in PLANETS" :key="`p${pi}`" :transform="`translate(${(PLANET_AT * Math.cos(th * RAD)).toFixed(2)} ${(PLANET_AT * Math.sin(th * RAD)).toFixed(2)})`">
          <g :ref="(el) => { if (el) planetTurns[pi] = el as SVGGElement }">
            <path :d="planetPath" fill="url(#pv-brass-g)" stroke="#6b4c1c" stroke-width="0.5" stroke-linejoin="round" />
            <circle r="13.2" fill="none" stroke="rgba(90,60,20,.45)" stroke-width="0.6" />
            <circle v-for="h in 3" :key="`h${h}`" :cx="(8.6 * Math.cos((h * 120 + 30) * RAD)).toFixed(2)" :cy="(8.6 * Math.sin((h * 120 + 30) * RAD)).toFixed(2)" r="3.3" fill="#15181b" stroke="#8a6428" stroke-width="0.6" />
          </g>
          <circle r="4.2" fill="url(#pv-blue-g)" stroke="#0e1a38" stroke-width="0.5" />
          <path d="M-2.8 0H2.8" stroke="#0b1530" stroke-width="1" :transform="`rotate(${th + 50})`" />
        </g>
        <!-- ADR-0027 D5：门厚内锁体座剪影（替代原门外导向座与发蓝螺丝，不再外露） -->
        <g v-for="(th, gi) in BOLT_ANGLES" :key="`seat${gi}`" :transform="`rotate(${th})`" opacity=".5">
          <rect x="83.5" y="-6.5" width="6.5" height="13" rx="1.2" fill="#0c0e11" stroke="rgba(255,255,255,.06)" stroke-width=".4" />
        </g>
        <!-- 6 抛光螺栓（销在凸轮螺旋槽内；栓体被 r≤90 掩膜裁切，藏于门厚，D4）
             ADR-0029：销子放大到 3.4u 并加高光，使「销在槽内、随槽滑」可读 -->
        <g v-for="(th, bi) in BOLT_ANGLES" :key="`b${bi}`" :transform="`rotate(${th})`">
          <g :ref="(el) => { if (el) boltMoves[bi] = el as SVGGElement }" mask="url(#pv-bolt-in-mask)">
            <rect :x="PIN_LOCK - 4.5" y="-4" :width="BOLT_LEN + 4.5" height="8" rx="2.8" fill="url(#pv-bolt-g)" stroke="rgba(20,24,28,.6)" stroke-width="0.4" />
            <circle :cx="PIN_LOCK" cy="0" r="3.4" fill="url(#pv-brass-g)" stroke="#4a3410" stroke-width="0.7" />
            <circle :cx="PIN_LOCK - 1.1" cy="-1.1" r="1.1" fill="rgba(255,249,224,.55)" />
          </g>
        </g>
      </svg>
      <!-- 烟熏玻璃（机械层之上，带折射高光与反光条） -->
      <span class="pv-door-glass" aria-hidden="true"></span>
      <!-- 钢圈口（转盘嵌环） -->
      <span class="pv-door-collar" aria-hidden="true"></span>
      <!-- 组合转盘（100 刻度 + 滚花旋钮，GSAP 弹簧驱动旋转） -->
      <span ref="dialEl" class="pv-door-dial" aria-hidden="true">
        <svg class="pv-dial-ring" viewBox="-40 -40 80 80">
          <circle r="40" fill="var(--pv-dial-bg)" />
          <circle r="39.5" fill="none" stroke="rgba(255,255,255,.18)" stroke-width="0.5" />
          <path :d="thinMarks" stroke="#cfd4d8" stroke-width="0.45" />
          <path :d="thickMarks" stroke="#f2f4f5" stroke-width="0.8" />
          <text v-for="(num, ni) in numbers" :key="`n${ni}`" :transform="`rotate(${num.deg}) translate(0 -28.6)`" text-anchor="middle" dominant-baseline="central" class="pv-dial-num">{{ num.n }}</text>
        </svg>
        <span class="pv-door-knob" aria-hidden="true"></span>
      </span>
      <!-- 黄铜指针（固定，指向转盘上缘） -->
      <svg class="pv-door-index" viewBox="-6 -6 12 12" aria-hidden="true">
        <path d="M-3.4 -3.2h6.8l-3.4 5.6z" fill="var(--pv-door-brass)" stroke="#6e5222" stroke-width="0.5" stroke-linejoin="round" />
      </svg>
    </button>
    <!-- ADR-0027 D4：门外栓头层——只显示穿过门缘、进入框锁座的那一段（r ≥ 106.3） -->
    <svg class="pv-door-bolts-out" viewBox="-128 -128 256 256" aria-hidden="true">
      <defs>
        <!-- 与门内 pv-bolt-g 颜色相同，但在独立 SVG 内重复定义（跨 SVG 引用渐变不可靠） -->
        <linearGradient id="pv-bolt-g-out" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 38%, #000)" />
          <stop offset=".38" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 95%, #fff)" />
          <stop offset=".55" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 72%, #fff)" />
          <stop offset="1" style="stop-color: color-mix(in srgb, var(--pv-door-steel) 30%, #000)" />
        </linearGradient>
        <mask id="pv-bolt-out-mask" maskUnits="userSpaceOnUse" x="-128" y="-128" width="256" height="256">
          <rect x="-128" y="-128" width="256" height="256" fill="#fff" />
          <circle :r="BOLT_OUT_R" fill="#000" />
        </mask>
      </defs>
      <g v-for="(th, bi) in BOLT_ANGLES" :key="`bo${bi}`" :transform="`rotate(${th})`">
        <g :ref="(el) => { if (el) boltOutMoves[bi] = el as SVGGElement }" mask="url(#pv-bolt-out-mask)">
          <rect :x="PIN_LOCK - 4.5" y="-4.2" :width="BOLT_LEN + 4.5" height="8.4" rx="2.8" fill="url(#pv-bolt-g-out)" stroke="rgba(20,24,28,.7)" stroke-width="0.4" />
          <rect :x="PIN_LOCK + BOLT_LEN - 1" y="-4.6" width="3.6" height="9.2" rx="1" fill="rgba(255,255,255,.18)" />
        </g>
      </g>
    </svg>
  </div>
</template>
