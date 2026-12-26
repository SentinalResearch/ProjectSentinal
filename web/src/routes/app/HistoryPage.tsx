import { useEffect, useRef } from "react";
import { Link, useNavigate } from "react-router-dom";

import { CaptureBadge } from "../../components/CaptureBadge";
import { MockBadge } from "../../components/MockBadge";
import { StateTag } from "../../components/StateTag";
import { isDefaultCapture } from "../../data/capture";
import { slugifyProject } from "../../data/format";
import { useLiveData } from "../../data/LiveDataContext";
import { useIsPhone } from "../../hooks/useViewport";
import { useShell } from "./shell/ShellContext";
import type { HistoryEntry } from "../../data/types";
import { Choices, Page, PageHeading, PageSection } from "./page/Page";
import page from "./page/Page.module.css";
import { FailureExplanation } from "./FailureExplanation";
import styles from "./HistoryPage.module.css";
import { PhoneHistory } from "./phone/PhoneHistory";
import { DATE_BUCKETS, historyRowState, RESULT_LABEL, RESULTS, useHistoryQuery } from "./useHistoryQuery";

/** design_handoff_sentinal/design/SentinalHistory.dc.html */
export function HistoryPage() {
  return useIsPhone() ? <PhoneHistory /> : <DesktopHistory />;
}

function DesktopHistory() {
  const navigate = useNavigate();
  const { machines, sessions } = useLiveData();
  const inputRef = useRef<HTMLInputElement | null>(null);

  const {
    qInput,
    setQInput,
    rows,
    visible,
    machineFilter,
    projectSlug,
    resultFilter,
    dateFilter,
    projectOptions,
    setParam,
    reset,
  } = useHistoryQuery();

  // Under the glass shell the prompt is the way to search, and "/" must reach
  // it from every page, so History does not take focus on arrival there.
  const glass = useShell() !== null;
  useEffect(() => {
    if (!glass) inputRef.current?.focus();
  }, [glass]);

  // Group by the relative date label (Today, Yesterday, …) the adapter provides.
  const groups = new Map<string, HistoryEntry[]>();
  for (const entry of visible) {
    const day = entry.date ?? "Earlier";
    groups.set(day, [...(groups.get(day) ?? []), entry]);
  }

  function saveAsRecipe(entry: HistoryEntry) {
    const query = new URLSearchParams({ machine: entry.machine!, command: entry.command });
    if (entry.cwd) query.set("cwd", entry.cwd);
    navigate(`/app/recipes/new?${query.toString()}`);
  }

  return (
    <Page>
      <PageHeading heavy="History" light={rows === null ? undefined : `${visible.length} command${visible.length === 1 ? "" : "s"}`} />

      <div className={styles.searchBar}>
        <input
          ref={inputRef}
          value={qInput}
          onChange={(e) => setQInput(e.target.value)}
          aria-label="Search commands"
          placeholder="Search commands, e.g. train.py"
          spellCheck={false}
          className={`${styles.searchInput} mono`}
        />
        {qInput && (
          <button type="button" className={page.action} onClick={() => setQInput("")}>
            Clear
          </button>
        )}
        <MockBadge />
      </div>

      <div className={styles.filters}>
        <Choices
          label="Result"
          value={resultFilter}
          options={[{ value: "All", label: "All" }, ...RESULTS.map((value) => ({ value, label: RESULT_LABEL[value] }))]}
          onChange={(value) => setParam("result", value)}
        />
        <Choices label="When" value={dateFilter} options={DATE_BUCKETS.map((value) => ({ value, label: value }))} onChange={(value) => setParam("date", value)} />
        <Choices
          label="Machine"
          value={machineFilter}
          options={[{ value: "All", label: "Any Machine" }, ...machines.map((machine) => ({ value: machine.id, label: machine.name }))]}
          onChange={(value) => setParam("machine", value)}
        />
        {projectOptions.length > 0 && (
          <Choices
            label="Project"
            value={projectSlug}
            options={[{ value: "All", label: "Any project" }, ...projectOptions.map((project) => ({ value: slugifyProject(project), label: project }))]}
            onChange={(value) => setParam("project", value)}
          />
        )}
      </div>

      {rows?.unavailableMachines && rows.unavailableMachines.length > 0 && (
        <p role="status" className={styles.partial}>
          Partial results · unavailable: {rows.unavailableMachines.map((id) => machines.find((m) => m.id === id)?.name ?? id).join(", ")}
        </p>
      )}

      {[...groups].map(([day, entries]) => (
        <PageSection key={day} name={day}>
          {entries.map((entry) => {
            const session = entry.sessionId ? sessions.find((s) => s.id === entry.sessionId) : undefined;
            const machine = entry.machine ? machines.find((m) => m.id === entry.machine) : undefined;
            const state = historyRowState(entry, session?.state);
            return (
              <div key={entry.id} className={styles.row}>
                <StateTag state={state} size="sm" variant="line" iconOnly />
                {session ? (
                  <Link to={`/app/sessions/${entry.sessionId}`} className={`${styles.command} mono`} title={entry.command}>
                    {entry.command}
                  </Link>
                ) : (
                  <span className={`${styles.command} mono`} title={entry.command}>
                    {entry.command}
                  </span>
                )}
                <span className={styles.badge}>
                  {session && !isDefaultCapture(session) && <CaptureBadge capture={session.capture ?? "FULL"} origin={session.origin} />}
                </span>
                <span className={page.words}>{[machine?.name, entry.cwd ?? entry.project].filter(Boolean).join(", ")}</span>
                {entry.ok === true && entry.machine ? (
                  <button type="button" className={`${page.action} ${styles.save}`} onClick={() => saveAsRecipe(entry)}>
                    Save as recipe
                  </button>
                ) : (
                  <span />
                )}
                <span className={page.end} data-state={state}>
                  {entry.duration}
                </span>
                {entry.failure && (
                  <div className={styles.failure}>
                    <FailureExplanation entry={entry} />
                  </div>
                )}
              </div>
            );
          })}
        </PageSection>
      ))}

      {rows !== null && visible.length === 0 && (
        <div className={styles.empty}>
          <p>No commands match.</p>
          <button type="button" className={page.action} onClick={reset}>
            Reset filters
          </button>
        </div>
      )}
    </Page>
  );
}
