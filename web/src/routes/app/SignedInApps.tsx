import { useCallback, useEffect, useState } from "react";

import { dataAdapter } from "../../data";
import type { DeviceSignIn } from "../../protocol/DeviceSignIn";
import styles from "./SettingsPage.module.css";

function day(ms: number): string {
  return new Date(ms).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
}

/**
 * Settings → Account: the Sentinal apps (iPhone, Mac) signed in as the owner.
 * An app's sign-in lasts 30 days from its last use; signing one out here ends
 * it at once.
 */
export function SignedInApps() {
  const [devices, setDevices] = useState<DeviceSignIn[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setDevices(await dataAdapter.auth.devices());
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load the signed-in apps.");
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function signOut(device: DeviceSignIn) {
    try {
      await dataAdapter.auth.revokeDevice(device.id);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : `Could not sign out ${device.name}.`);
    }
  }

  return (
    <section className={styles.section} aria-label="Signed-in apps">
      <span className={styles.sectionHeading}>Signed-in apps</span>
      {devices?.map((device) => (
        <div key={device.id} className={styles.browserRow}>
          <div className={styles.browserCol}>
            <span className={styles.machineName}>{device.name}</span>
            <span className={styles.machineOs}>
              Signed in {day(device.created_at)} · last used {day(device.last_active_at)}
            </span>
          </div>
          <button
            type="button"
            className={styles.smallBtn}
            aria-label={`Sign out ${device.name}`}
            onClick={() => void signOut(device)}
          >
            Sign out
          </button>
        </div>
      ))}
      {devices?.length === 0 && (
        <div className={styles.browserRow}>
          <span className={styles.machineOs}>
            No apps are signed in. The Sentinal app for iPhone and Mac shows here once it signs in; its sign-in lasts 30
            days from its last use.
          </span>
        </div>
      )}
      {error && (
        <span role="alert" className={styles.pwMessage} style={{ color: "var(--s-failed-fg)" }}>
          {error}
        </span>
      )}
    </section>
  );
}
