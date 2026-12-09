import { computed, reactive } from "vue";
import type { AssetScope } from "./types";

export interface ManagerTab {
  id: number;
  history: AssetScope[];
  index: number;
}

const state = reactive({
  tabs: [] as ManagerTab[],
  activeId: 0,
});

let seq = 1;

function create(scope: AssetScope): ManagerTab {
  const tab: ManagerTab = { id: seq++, history: [scope], index: 0 };
  state.tabs.push(tab);
  state.activeId = tab.id;
  return tab;
}

export function useManagerTabs() {
  const tabs = computed(() => state.tabs);
  const activeTab = computed(() => state.tabs.find((tab) => tab.id === state.activeId) ?? null);
  const activeScope = computed<AssetScope | null>(() => {
    const tab = activeTab.value;
    return tab ? tab.history[tab.index] : null;
  });
  const canBack = computed(() => (activeTab.value?.index ?? 0) > 0);
  const canForward = computed(() => {
    const tab = activeTab.value;
    return tab ? tab.index < tab.history.length - 1 : false;
  });

  function ensure(scope: AssetScope) {
    if (!state.tabs.length) create(scope);
  }
  function push(scope: AssetScope) {
    if (!state.tabs.length) {
      create(scope);
      return;
    }
    const tab = state.tabs.find((item) => item.id === state.activeId);
    if (!tab) return;
    tab.history = tab.history.slice(0, tab.index + 1);
    tab.history.push(scope);
    tab.index = tab.history.length - 1;
  }
  function newTab(scope: AssetScope): ManagerTab {
    return create(scope);
  }
  function duplicate(id: number): ManagerTab | null {
    const source = state.tabs.find((tab) => tab.id === id);
    if (!source) return null;
    return create(source.history[source.index]);
  }
  function move(id: number, toIndex: number) {
    const from = state.tabs.findIndex((tab) => tab.id === id);
    if (from < 0) return;
    const [tab] = state.tabs.splice(from, 1);
    const target = Math.max(0, Math.min(state.tabs.length, toIndex));
    state.tabs.splice(target, 0, tab);
  }
  function closeOthers(id: number): ManagerTab | null {
    const keep = state.tabs.find((tab) => tab.id === id);
    if (!keep) return activeTab.value;
    state.tabs.splice(0, state.tabs.length, keep);
    state.activeId = keep.id;
    return keep;
  }
  function activate(id: number): ManagerTab | null {
    if (state.tabs.some((tab) => tab.id === id)) state.activeId = id;
    return activeTab.value;
  }
  function close(id: number): ManagerTab | null {
    const position = state.tabs.findIndex((tab) => tab.id === id);
    if (position < 0) return activeTab.value;
    const wasActive = state.tabs[position].id === state.activeId;
    state.tabs.splice(position, 1);
    if (!state.tabs.length) return null;
    if (wasActive) {
      const next = state.tabs[Math.min(position, state.tabs.length - 1)];
      state.activeId = next.id;
      return next;
    }
    return activeTab.value;
  }
  function go(delta: number): AssetScope | null {
    const tab = activeTab.value;
    if (!tab) return null;
    const next = Math.max(0, Math.min(tab.history.length - 1, tab.index + delta));
    if (next === tab.index) return null;
    tab.index = next;
    return tab.history[next];
  }
  function reset() {
    state.tabs.splice(0);
    state.activeId = 0;
  }

  return { tabs, activeTab, activeScope, canBack, canForward, ensure, push, newTab, duplicate, move, closeOthers, activate, close, go, reset };
}