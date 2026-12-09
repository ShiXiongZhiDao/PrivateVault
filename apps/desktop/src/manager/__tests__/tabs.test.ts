import { beforeEach, describe, expect, it } from "vitest";
import { useManagerTabs } from "../tabs";

const tabs = useManagerTabs();
const home = { kind: "home" } as const;
const all = { kind: "all" } as const;
const favorites = { kind: "favorites" } as const;

beforeEach(() => tabs.reset());

describe("manager tabs", () => {
  it("ensure creates the first tab and push tracks history", () => {
    tabs.ensure(home);
    tabs.push(all);
    expect(tabs.tabs.value).toHaveLength(1);
    expect(tabs.activeScope.value).toEqual(all);
    expect(tabs.canBack.value).toBe(true);
    expect(tabs.go(-1)).toEqual(home);
    expect(tabs.canForward.value).toBe(true);
  });

  it("push truncates forward history", () => {
    tabs.ensure(home);
    tabs.push(all);
    tabs.go(-1);
    tabs.push(favorites);
    expect(tabs.activeScope.value).toEqual(favorites);
    expect(tabs.canForward.value).toBe(false);
    expect(tabs.activeTab.value?.history).toHaveLength(2);
  });

  it("duplicate clones the current scope into a new active tab", () => {
    tabs.ensure(favorites);
    tabs.push(all);
    const active = tabs.activeTab.value;
    const copy = tabs.duplicate(active ? active.id : 0);
    expect(copy?.history).toEqual([all]);
    expect(tabs.activeTab.value?.id).toBe(copy?.id);
    expect(tabs.tabs.value).toHaveLength(2);
  });

  it("move reorders tabs and keeps the active tab", () => {
    const first = tabs.newTab(home);
    const second = tabs.newTab(all);
    tabs.move(first.id, 1);
    expect(tabs.tabs.value.map((tab) => tab.id)).toEqual([second.id, first.id]);
    expect(tabs.activeTab.value?.id).toBe(second.id);
  });

  it("closeOthers keeps only the target tab", () => {
    tabs.newTab(home);
    const keep = tabs.newTab(all);
    const result = tabs.closeOthers(keep.id);
    expect(result?.id).toBe(keep.id);
    expect(tabs.tabs.value).toHaveLength(1);
  });

  it("close activates a neighbour and returns null when empty", () => {
    const first = tabs.newTab(home);
    const second = tabs.newTab(all);
    expect(tabs.close(second.id)?.id).toBe(first.id);
    expect(tabs.close(first.id)).toBeNull();
    expect(tabs.tabs.value).toHaveLength(0);
  });
});