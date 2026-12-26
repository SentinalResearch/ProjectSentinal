import { useEffect, useState } from "react";

import { dataAdapter } from "../../data";
import { pushApi, subscribeCurrentBrowser } from "../../data/api/push";
import { useLiveData } from "../../data/LiveDataContext";
import type { NotificationDeliveryStatus } from "../../data/types";
import type { PushSubscriptionInfo } from "../../protocol/PushSubscriptionInfo";
import { PageSection } from "./page/Page";
import { Row } from "./page/Parts";
import parts from "./page/Parts.module.css";

const DEVICE: Record<PushSubscriptionInfo["state"], string> = {
  ACTIVE: "On.",
  DISABLED: "Off.",
  EXPIRED: "Its browser stopped taking messages. Turn it on there again.",
  ERROR: "The last message could not be sent.",
};

/** "Safari on iPhone": what the owner calls the browser they hold. */
export function browserName(agent: string): string {
  const browser = /Edg\//.test(agent) ? "Edge" : /Firefox\/|FxiOS/.test(agent) ? "Firefox" : /Chrome\/|CriOS/.test(agent) ? "Chrome" : /Safari\//.test(agent) ? "Safari" : "Browser";
  const device = /iPhone/.test(agent) ? "iPhone" : /iPad/.test(agent) ? "iPad" : /Android/.test(agent) ? "Android" : /Mac OS X/.test(agent) ? "Mac" : /Windows/.test(agent) ? "Windows" : /Linux/.test(agent) ? "Linux" : "this device";
  return `${browser} on ${device}`;
}

/** Where messages go: browsers that were turned on, and the ntfy topic of each Machine. */
export function NotificationDevices() {
  const { machines } = useLiveData();
  const [devices, setDevices] = useState<PushSubscriptionInfo[] | null>(null);
  const [here, setHere] = useState(true);
  const [statuses, setStatuses] = useState<NotificationDeliveryStatus[]>([]);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [said, setSaid] = useState<string | null>(null);

  useEffect(() => {
    dataAdapter.notifications.getStatus().then(setStatuses, () => {});
    pushApi.list().then((value) => setDevices(value.devices), () => setHere(false));
  }, []);

  async function act(work: () => Promise<void>, fallback: string) {
    setBusy(true);
    setProblem(null);
    setSaid(null);
    try {
      await work();
    } catch (failure) {
      setProblem(failure instanceof Error ? failure.message : fallback);
    } finally {
      setBusy(false);
    }
  }
  const enable = () => act(async () => {
    await subscribeCurrentBrowser(browserName(navigator.userAgent));
    setDevices((await pushApi.setProvider("WEB_PUSH")).devices);
    setSaid("This browser is on.");
  }, "Could not turn on notifications here.");
  const remove = (id: string) => act(async () => {
    await pushApi.unsubscribe(id);
    setDevices((await pushApi.list()).devices);
  }, "Could not remove this device.");
  const nameOf = (id: string) => machines.find((machine) => machine.id === id)?.name ?? id;

  return (
    <PageSection name="Where" note="Devices that hear from Sentinal.">
      <div className={parts.stack}>
        <div className={parts.rows}>
          {devices?.map((device) => (
            <Row
              key={device.subscription_id}
              title={device.device_label}
              detail={`${DEVICE[device.state]} ${device.last_success_at === null ? "Nothing sent yet." : `Last message ${new Date(device.last_success_at).toLocaleString()}.`}`}
            >
              <button type="button" className={parts.linkStop} disabled={busy} aria-label={`Remove ${device.device_label}`} onClick={() => void remove(device.subscription_id)}>
                Remove
              </button>
            </Row>
          ))}
          <Row
            title="This device"
            detail={here ? "Your browser asks for permission when you turn it on. On an iPhone, add Sentinal to the Home Screen first." : "Only the control's own address can send to a browser. Open Sentinal there."}
          >
            <button type="button" className={parts.go} disabled={busy} onClick={() => void enable()}>
              {busy ? "One moment…" : "Turn on here"}
            </button>
          </Row>
          {statuses.filter((status) => status.configured || status.configurationState === "INVALID").map((status) => (
            <Row
              key={status.machineId}
              title={`ntfy, from ${nameOf(status.machineId)}`}
              detail={status.configurationState === "INVALID"
                ? `Its notify.toml has a mistake${status.diagnostic ? `: ${status.diagnostic}` : "."}`
                : `${status.server}/${status.topic}${status.tokenConfigured ? ", with a token" : ""}`}
            />
          ))}
        </div>
        {said && <p role="status">{said}</p>}
        {problem && <p className={parts.problem} role="alert">{problem}</p>}
      </div>
    </PageSection>
  );
}
