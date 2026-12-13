export type SettingsTabKey = "machines" | "agents" | "notifications" | "diagnostics" | "account" | "setup" | "simulation";

export interface SettingsTab {
  key: SettingsTabKey;
  label: string;
}

const BASE_TABS: readonly SettingsTab[] = [
  { key: "machines", label: "Machines" },
  { key: "agents", label: "Agent access" },
  { key: "notifications", label: "Notifications" },
  { key: "diagnostics", label: "Diagnostics" },
  { key: "account", label: "Account" },
  { key: "setup", label: "Set up a Machine" },
];

/** Return Settings tabs for the selected build-time data source. */
export function settingsTabs(mockData: boolean): readonly SettingsTab[] {
  return mockData ? [...BASE_TABS, { key: "simulation", label: "Simulation" }] : BASE_TABS;
}
