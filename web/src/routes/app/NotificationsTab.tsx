import { useEffect, useState } from "react";

import { dataAdapter } from "../../data";
import { pushApi } from "../../data/api/push";
import { useLiveData } from "../../data/LiveDataContext";
import type { JournalNotification, NotificationRuleSet, NotificationRules } from "../../data/types";
import { JobMessages } from "./JobMessages";
import { NotificationDevices } from "./NotificationDevices";
import { differenceText, KINDS, usualOf, type Kind } from "./notificationKinds";
import { Choices, PageSection } from "./page/Page";
import page from "./page/Page.module.css";
import { Row, Switch } from "./page/Parts";
import parts from "./page/Parts.module.css";
import { RuleChips } from "./phone/RuleChips";

const ALL = "all";
const FIRST = 8;

/** Settings → Notifications: where messages go, about what, and the Sessions that are an exception. */
export function NotificationsTab() {
  const { machines, terminals } = useLiveData();
  const [rules, setRules] = useState<NotificationRules | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [scope, setScope] = useState(ALL);
  const [picked, setPicked] = useState<string[]>([]);

  useEffect(() => {
    dataAdapter.notifications.getRules().then(setRules, () => setRules({}));
  }, []);

  /** Shown at once, and put back when the Machine refuses. */
  async function save(id: string, next: NotificationRuleSet) {
    const before = rules?.[id];
    setProblem(null);
    setRules((all) => ({ ...all, [id]: next }));
    try {
      await dataAdapter.notifications.setRule(id, next);
    } catch (failure) {
      setRules((all) => {
        const { [id]: _, ...rest } = all ?? {};
        return before ? { ...rest, [id]: before } : rest;
      });
      setProblem(failure instanceof Error ? failure.message : "The Machine refused the rule.");
    }
  }

  if (!rules) return <PageSection name="Notifications"><p className={page.empty}>Loading…</p></PageSection>;

  const chosen = scope === ALL ? machines : machines.filter((machine) => machine.id === scope);
  const isOn = (kind: Kind) => chosen.length > 0 && chosen.every((machine) => usualOf(rules, machine.id)[kind]);
  const mixed = (kind: Kind) => !isOn(kind) && chosen.some((machine) => usualOf(rules, machine.id)[kind]);
  const nameOf = (id: string) => machines.find((machine) => machine.id === id)?.name ?? id;
  const own = terminals.flatMap((session) => {
    const differs = differenceText(rules[session.id], usualOf(rules, session.machine));
    return differs || picked.includes(session.id) ? [{ session, differs }] : [];
  });
  return (
    <>
      <NotificationDevices />
      <PageSection name="What" note="For every Session without a choice of its own.">
        <div className={parts.stack}>
          {machines.length > 1 && (
            <Choices label="Machine" value={scope} options={[{ value: ALL, label: "All Machines" }, ...machines.map(({ id, name }) => ({ value: id, label: name }))]} onChange={setScope} />
          )}
          {problem && <p className={parts.problem} role="alert">{problem}</p>}
          <div className={parts.rows}>
            {KINDS.map(({ key, label, means }) => (
              <Row key={key} title={label} detail={mixed(key) ? `${means} On for some Machines only.` : means}>
                <Switch
                  label={label}
                  on={isOn(key)}
                  onChange={(on) => {
                    for (const machine of chosen) {
                      const usual = usualOf(rules, machine.id);
                      if (usual[key] !== on) void save(`${machine.id}:default`, { ...usual, [key]: on });
                    }
                  }}
                />
              </Row>
            ))}
          </div>
        </div>
      </PageSection>
      <JobMessages />
      <PageSection name="Own choices" note="Sessions that differ from the rest.">
        <div className={parts.stack}>
          {own.length > 0 && (
            <div className={parts.rows}>
              {own.map(({ session, differs }) => {
                const usual = usualOf(rules, session.machine);
                const rule = rules[session.id] ?? usual;
                return (
                  <div key={session.id} role="group" aria-label={`${session.name} on ${nameOf(session.machine)}`}>
                    <Row title={session.name} detail={`${nameOf(session.machine)}. ${differs ?? "The same as the rest."}`}>
                      {differs && <button type="button" className={parts.link} onClick={() => void save(session.id, usual)}>Same as the rest</button>}
                    </Row>
                    <RuleChips rule={rule} onToggle={(kind) => void save(session.id, { ...rule, [kind]: !rule[kind] })} />
                  </div>
                );
              })}
            </div>
          )}
          <label className={parts.inline}>
            <span>Another Session</span>
            <select className={parts.select} value="" onChange={(event) => setPicked([...picked, event.target.value])}>
              <option value="" disabled>Choose…</option>
              {terminals.filter((session) => !own.some((entry) => entry.session.id === session.id)).map((session) => (
                <option key={session.id} value={session.id}>{session.name}, {nameOf(session.machine)}</option>
              ))}
            </select>
          </label>
        </div>
      </PageSection>
      <Sent />
    </>
  );
}

/** "delivered", "3 attempts": what became of a message. */
function outcome(entry: JournalNotification): string {
  if (entry.state === "RULE_DISABLED") return "not sent, you turned it off";
  if (entry.state === "NOT_CONFIGURED") return "not sent, no device is on";
  const words = entry.state?.toLowerCase().replace(/_/g, " ") ?? (entry.delivered === false ? "not delivered" : "sent");
  return entry.attempts !== undefined && entry.attempts > 1 ? `${words}, ${entry.attempts} attempts` : words;
}

/** What was sent lately, and whether it arrived at the service that carries it. */
function Sent() {
  const [journal, setJournal] = useState<JournalNotification[]>([]);
  const [all, setAll] = useState(false);
  useEffect(() => {
    dataAdapter.notifications.getJournal().then((entries) => setJournal((shown) => [...shown.filter(({ id }) => id.startsWith("push-")), ...entries]), () => {});
    pushApi.history().then((entries) => setJournal((shown) => [
      ...entries.map((entry): JournalNotification => ({
        id: `push-${entry.id}`,
        text: entry.text,
        category: entry.category ?? undefined,
        state: entry.state ?? undefined,
        attempts: entry.attempts ?? undefined,
        at: entry.at,
        delivered: entry.delivered,
      })),
      ...shown.filter(({ id }) => !id.startsWith("push-")),
    ]), () => {});
  }, []);
  return (
    <PageSection name="Sent" note="How it looks on a phone is up to ntfy or the browser.">
      {journal.length === 0 ? <p className={page.empty}>Nothing was sent yet.</p> : (
        <>
          <table className={`${parts.table} ${parts.wide}`}>
            <thead>
              <tr>
                <th scope="col">When</th>
                <th scope="col">Message</th>
                <th scope="col">Result</th>
              </tr>
            </thead>
            <tbody>
              {(all ? journal : journal.slice(0, FIRST)).map((entry) => (
                <tr key={entry.id}>
                  <td className={parts.soft}>{entry.at === undefined ? "—" : new Date(entry.at).toLocaleString(undefined, { dateStyle: "short", timeStyle: "short" })}</td>
                  <td>{entry.text}</td>
                  <td className={entry.state === "PERMANENTLY_FAILED" ? parts.bad : parts.soft}>{outcome(entry)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {journal.length > FIRST && <button type="button" className={parts.link} onClick={() => setAll(!all)}>{all ? "Show fewer" : `Show all ${journal.length}`}</button>}
        </>
      )}
    </PageSection>
  );
}
