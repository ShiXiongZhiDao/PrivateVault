import type { Component } from "vue";

export interface MenuEntry {
  id: string;
  label: string;
  icon?: Component;
  danger?: boolean;
  divider?: boolean;
  disabled?: boolean;
}

export interface PaletteCommand {
  id: string;
  label: string;
  hint?: string;
  icon?: Component;
  run: () => void;
}