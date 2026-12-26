import { useState } from "react";
import { useNavigate, useParams } from "react-router-dom";

import { MockBadge } from "../../components/MockBadge";
import { isMockData } from "../../data";
import { AccountTab } from "./AccountTab";
import { AgentsTab } from "./AgentsTab";
import { DiagnosticsTab } from "./DiagnosticsTab";
import { MachinesTab } from "./MachinesTab";
import { ModelTab } from "./model/ModelTab";
import { NotificationsTab } from "./NotificationsTab";
import { SetupGuideTab } from "./SetupGuideTab";
import { SimulationTab } from "./SimulationTab";
import { settingsTabs, type SettingsTabKey } from "./settings-tabs";
import { Choices, Page, PageHeading } from "./page/Page";
import styles from "./SettingsPage.module.css";
import { useIsPhone } from "../../hooks/useViewport";
import { BackBar } from "./phone/BackBar";
import { PhoneSettingsHome } from "./phone/SettingsHome";
import { PageTitle } from "./phone/PageTitle";

const TABS = settingsTabs(isMockData);

function normalizeTab(tab: string | undefined): SettingsTabKey {
  // The setup guide belongs to Machines and is no tab of its own.
  return tab === "setup" || TABS.some((t) => t.key === tab) ? (tab as SettingsTabKey) : "machines";
}

function Tab({ active }: { active: SettingsTabKey }) {
  switch (active) {
    case "machines":
      return <MachinesTab />;
    case "model":
      return <ModelTab />;
    case "agents":
      return <AgentsTab />;
    case "notifications":
      return <NotificationsTab />;
    case "diagnostics":
      return <DiagnosticsTab />;
    default:
      // These still bring their own heading and columns.
      return (
        <div className={styles.main}>
          {active === "account" && <AccountTab />}
          {active === "setup" && <SetupGuideTab />}
          {active === "simulation" && isMockData && <SimulationTab />}
        </div>
      );
  }
}

/** design_handoff_sentinal/design/SentinalSettings.dc.html */
export function SettingsPage() {
  const { tab } = useParams<{ tab?: string }>();
  const navigate = useNavigate();
  const active = normalizeTab(tab);
  const isPhone = useIsPhone();

  // On phones bare /app/settings is the Settings home (E1, reached from the
  // Menu); each Settings screen backs out to it.
  if (isPhone) {
    if (!tab) return <PhoneSettingsHome />;
    return (
      <>
        <BackBar parentLabel="Settings" parentPath="/app/settings" />
        <Page dense>
          <PageTitle>Settings</PageTitle>
          <Tab active={active} />
        </Page>
      </>
    );
  }

  return (
    <Page dense>
      <PageHeading heavy="Settings" compact />
      <Choices
        label="Settings sections"
        value={active === "setup" ? "machines" : active}
        options={TABS.map((t) => ({ value: t.key, label: t.label }))}
        onChange={(key) => navigate(`/app/settings/${key}`)}
      />
      <Tab active={active} />
      <MockBadge />
    </Page>
  );
}
