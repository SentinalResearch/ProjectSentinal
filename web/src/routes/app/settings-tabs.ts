export type SettingsTabKey = "machines" | "model" | "agents" | "notifications" | "diagnostics" | "account" | "setup" | "simulation";

export interface SettingsTab {
  key: SettingsTabKey;
  label: string;
}

const BASE_TABS: readonly SettingsTab[] = [
  { key: "machines", label: "Machines" },
  { key: "model", label: "Local model" },
  { key: "agents", label: "Agent access" },
  { key: "notifications", label: "Notifications" },
  { key: "diagnostics", label: "Diagnostics" },
  { key: "account", label: "Account" },
];

/** Return Settings tabs for the selected build-time data source. */
export function settingsTabs(mockData: boolean): readonly SettingsTab[] {
  return mockData ? [...BASE_TABS, { key: "simulation", label: "Simulation" }] : BASE_TABS;
}
