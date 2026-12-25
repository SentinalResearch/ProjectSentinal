import { useState, type ReactNode } from "react";

import { ConfirmDialog } from "../../../components/ConfirmDialog";
import { MockBadge } from "../../../components/MockBadge";
import { draftOf, isActive, isFinished, type JobDraft, type JobView } from "../../../data/jobs";
import { useLiveData } from "../../../data/LiveDataContext";
import { Page, PageHeading, PageSection } from "../page/Page";
import page from "../page/Page.module.css";
import { JobForm } from "./JobForm";
import { JobRow } from "./JobRow";
import styles from "./Jobs.module.css";
import { useJobs } from "./useJobs";

interface Placed {
  job: JobView;
  machineId: string;
}

/**
 * The Job queue (J2, docs/JOB_QUEUE_DESIGN.md): what is ready, what needs
 * attention, and what runs, on every Machine. The owner starts each Job.
 */
export function JobsPage() {
  const { machines } = useLiveData();
  const { lists, error, busy, change } = useJobs();
  const [form, setForm] = useState<{ key: number; machineId: string; draft?: JobDraft } | null>(null);
  const [stopping, setStopping] = useState<Placed | null>(null);

  const nameOf = (id: string) => machines.find((machine) => machine.id === id)?.name ?? id;
  if (!lists) return <Page><PageHeading heavy="Jobs" light="reading…" /></Page>;

  const now = Date.now();
  const usable = lists.filter((list) => !list.problem);
  const targets = usable.map((list) => ({ id: list.machineId, name: nameOf(list.machineId), jobs: list.jobs }));
  const all: Placed[] = usable.flatMap((list) => list.jobs.map((job) => ({ job, machineId: list.machineId })));
  const running = all.filter(({ job }) => isActive(job));
  const ready = all.filter(({ job }) => job.state === "QUEUED");
  const attention = all.filter(({ job }) => job.state === "BLOCKED");
  const finished = all.filter(({ job }) => isFinished(job));

  const open = (machineId: string, draft?: JobDraft) => setForm({ key: Date.now(), machineId, draft });
  const act = (label: string, { job, machineId }: Placed, onClick: () => void, disabled = false) => (
    <button
      type="button"
      className={page.action}
      aria-label={`${label}: ${job.spec.name}${targets.length > 1 ? ` on ${nameOf(machineId)}` : ""}`}
      disabled={busy || disabled}
      onClick={onClick}
    >
      {label}
    </button>
  );
  const cancel = (placed: Placed) =>
    act("Cancel", placed, () => void change(placed.machineId, { type: "CANCEL_JOB", job_id: placed.job.id }));

  /** The waiting Jobs beside this one on its own Machine, in the order they are shown. */
  const move = (list: Placed[], placed: Placed) => {
    const own = list.filter((entry) => entry.machineId === placed.machineId);
    if (own.length < 2) return null;
    const at = own.indexOf(placed);
    const to = (before: number | null) =>
      void change(placed.machineId, { type: "MOVE_JOB", job_id: placed.job.id, before });
    return (
      <>
        {act("Move up", placed, () => to(own[at - 1].job.id), at === 0)}
        {act("Move down", placed, () => to(own[at + 2]?.job.id ?? null), at === own.length - 1)}
      </>
    );
  };

  const rows = (list: Placed[], actions: (placed: Placed) => ReactNode) => (
    <ol className={styles.jobs}>
      {list.map((placed) => (
        <JobRow
          key={`${placed.machineId}:${placed.job.id}`}
          job={placed.job}
          machine={targets.length > 1 ? nameOf(placed.machineId) : undefined}
          now={now}
        >
          {actions(placed)}
        </JobRow>
      ))}
    </ol>
  );

  const older = lists.filter((list) => list.problem === "OLDER").map((list) => nameOf(list.machineId));
  const away = [
    ...lists.filter((list) => list.problem === "UNREACHABLE").map((list) => nameOf(list.machineId)),
    ...machines.filter((machine) => !lists.some((list) => list.machineId === machine.id)).map((machine) => machine.name),
  ];

  return (
    <Page>
      <PageHeading heavy="Jobs" light={`${ready.length} ready`} />
      <div className={styles.top}>
        {form ? (
          <JobForm
            key={form.key}
            targets={targets}
            machineId={form.machineId}
            draft={form.draft}
            busy={busy}
            onAdd={(machineId, spec) =>
              void change(machineId, { type: "ADD_JOB", spec }).then((added) => added && setForm(null))
            }
            onClose={() => setForm(null)}
          />
        ) : (
          <div className={styles.actions}>
            <button type="button" className={styles.primary} disabled={targets.length === 0} onClick={() => open(targets[0].id)}>
              Add a job
            </button>
            <span className={styles.aside}>Each job runs only when you press Start.</span>
            <MockBadge />
          </div>
        )}
        {error && <p className={styles.problem} role="alert">{error}</p>}
        {older.length > 0 && <p className={styles.note}>Update Sentinal on {older.join(", ")} to use jobs there.</p>}
        {away.length > 0 && <p className={styles.note}>Not online now, so its jobs are not shown: {away.join(", ")}.</p>}
      </div>

      {running.length > 0 && (
        <PageSection name="Running now">
          {rows(running, (placed) =>
            act("Stop", placed, () => setStopping(placed), !placed.job.sessionId))}
        </PageSection>
      )}
      <PageSection name="Ready">
        {ready.length === 0 ? (
          <p className={page.empty}>Nothing is waiting.</p>
        ) : (
          rows(ready, (placed) => (
            <>
              {act(
                "Start",
                placed,
                () => void change(placed.machineId, { type: "START_JOB", job_id: placed.job.id }),
                placed.job.reasons.length > 0 || running.some((other) => other.machineId === placed.machineId),
              )}
              {move(ready, placed)}
              {cancel(placed)}
            </>
          ))
        )}
        {ready.length > 0 && running.length > 0 && <p className={styles.note}>One job runs at a time on each Machine.</p>}
      </PageSection>
      {attention.length > 0 && (
        <PageSection
          name="Needs attention"
          tools={
            <button
              type="button"
              className={page.tool}
              disabled={busy}
              onClick={() => {
                for (const id of new Set(attention.map((placed) => placed.machineId))) void change(id, { type: "CHECK_JOBS" });
              }}
            >
              Check again
            </button>
          }
        >
          {rows(attention, (placed) => (
            <>
              {placed.job.needs_accept &&
                act("Use it as it is now", placed, () => void change(placed.machineId, { type: "ACCEPT_JOB", job_id: placed.job.id }))}
              {cancel(placed)}
            </>
          ))}
        </PageSection>
      )}
      {finished.length > 0 && (
        <PageSection name="Finished">
          {rows(finished, (placed) => (
            <>
              {act("Add again", placed, () => {
                open(placed.machineId, draftOf(placed.job.spec));
                window.scrollTo({ top: 0 });
              })}
              {act("Remove", placed, () => void change(placed.machineId, { type: "REMOVE_JOB", job_id: placed.job.id }))}
            </>
          ))}
        </PageSection>
      )}

      <ConfirmDialog
        open={stopping !== null}
        overline={`Stop · ${stopping ? nameOf(stopping.machineId) : ""}`}
        question={`Stop ${stopping?.job.spec.name ?? ""}?`}
        consequence="Its terminal ends now. Work since its last save is lost. What it printed stays in its Session."
        confirmLabel="Stop the job"
        focusCancel
        onConfirm={() => {
          if (stopping) void change(stopping.machineId, { type: "CANCEL_JOB", job_id: stopping.job.id });
          setStopping(null);
        }}
        onCancel={() => setStopping(null)}
      />
    </Page>
  );
}
