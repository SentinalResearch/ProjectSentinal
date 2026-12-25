import { useEffect } from "react";

import { appTitle } from "../../components/DevBadge";
import { LiveDataProvider } from "../../data/LiveDataContext";
import { useIsPhone } from "../../hooks/useViewport";
import { AutoClear } from "./AutoClear";
import { GlassShell } from "./shell/GlassShell";
import { PhoneShell } from "./phone/PhoneShell";

/**
 * The app shell (sentinal-glass-handoff/START_HERE.md): the glass shell —
 * top bar, prompt, back-history sheets — from 768 px, and the phone shell
 * below. LiveDataProvider stays above the switch so rotation keeps live data.
 */
export function AppShell() {
  const isPhone = useIsPhone();
  useEffect(() => {
    document.title = appTitle();
  }, []);
  return (
    <LiveDataProvider>
      <AutoClear />
      {isPhone ? <PhoneShell /> : <GlassShell />}
    </LiveDataProvider>
  );
}
