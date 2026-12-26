import { useState, type ReactNode } from "react";
import { Link } from "react-router-dom";

import { ConfirmDialog } from "../../../components/ConfirmDialog";
import { MockBadge } from "../../../components/MockBadge";
import { planOf } from "../../../data/jobPlan";
import { approval, placeInList } from "../../../data/jobQueue";
import { draftOf, holdsMachine, isActive, isFinished, type JobDraft, type JobView } from "../../../data/jobs";
import { useLiveData } from "../../../data/LiveDataContext";
import { Page, PageHeading, PageSection } from "../page/Page";
import type { JobAnswer } from "../../../protocol/JobAnswer";
import page from "../page/Page.module.css";
import parts from "../page/Parts.module.css";
import { FinishedJobs } from "./FinishedJobs";
import { JobForm } from "./JobForm";
import { ActiveJob, HeldJob, QueuedJob } from "./JobRow";
import styles from "./Jobs.module.css";
import { ListForm } from "./ListForm";
import { MachineLine } from "./MachineLine";
import { NightPlan } from "./NightPlan";
import { PauseChoices, Question } from "./PauseControls";
import { useJobs } from "./useJobs";

interface Placed {
  job: JobView;
  machineId: string;
}

/**
 * The Job queue (J2, docs/JOB_QUEUE_DESIGN.md): what is ready, what needs
 * attention, and what runs, on every Machine. The owner starts a Job, or
 * approves a list that then runs by itself (J3).
 */
export function JobsPage() {
  const { machines, terminals } = useLiveData();
  const { lists, error, busy, change } = useJobs();
  const [form, setForm] = useState<{ key: number; machineId: string; draft?: JobDraft } | null>(null);
  const [list, setList] = useState<{ machineId: string; jobs: JobView[] } | null>(null);
  const [stopping, setStopping] = useState<Placed | null>(null);
  const [pausing, setPausing] = useState<string | null>(null);

  const nameOf = (id: string) => machines.find((machine) => machine.id === id)?.name ?? id;
  const sessionOf = (job: JobView) => terminals.find((session) => session.id === job.sessionId);
  if (!lists) return <Page><PageHeading heavy="Jobs" light="reading…" /></Page>;

  const now = Date.now();
  const usable = lists.filter((list) => !list.problem);
  const targets = usable.map((list) => ({ id: list.machineId, name: nameOf(list.machineId), jobs: list.jobs, limits: Boolean(list.queue), pauses: Boolean(list.queue?.use_settings), asks: Boolean(list.queue?.messages) }));
  const all: Placed[] = usable.flatMap((list) => list.jobs.map((job) => ({ job, machineId: list.machineId })));
  const running = all.filter(({ job }) => isActive(job) && job.state !== "PAUSED");
  const paused = all.filter(({ job }) => job.state === "PAUSED");
  const ready = all.filter(({ job }) => job.state === "QUEUED");
  const attention = all.filter(({ job }) => job.state === "BLOCKED");
  const finished = all.filter(({ job }) => isFinished(job)).sort((a, b) => (b.job.ended_at ?? 0) - (a.job.ended_at ?? 0));
  const approvable = usable
    .filter((entry) => entry.queue)
    .map(({ machineId }) => ({ machineId, jobs: ready.filter((placed) => placed.machineId === machineId).map(({ job }) => job) }))
    .filter(({ jobs }) => jobs.length > 0);

  const queueOf = (id: string) => lists.find((entry) => entry.machineId === id)?.queue;
  const listRuns = (id: string) => queueOf(id)?.list?.ended === null;
  const open = (machineId: string, draft?: JobDraft) => setForm({ key: Date.now(), machineId, draft });
  const act = (words: string, { job, machineId }: Placed, onClick: () => void, disabled = false) => (
    <button
      type="button"
      className={page.action}
      aria-label={`${words}: ${job.spec.name}${targets.length > 1 ? ` on ${nameOf(machineId)}` : ""}`}
      disabled={busy || disabled}
      onClick={onClick}
    >
      {words}
    </button>
  );
  const cancel = (placed: Placed) =>
    act("Cancel", placed, () => void change(placed.machineId, { type: "CANCEL_JOB", job_id: placed.job.id }));

  const keyOf = ({ job, machineId }: Placed) => `${machineId}:${job.id}`;
  const taken = (placed: Placed) =>
    all.some((other) => other.machineId === placed.machineId && other.job.id !== placed.job.id && holdsMachine(other.job));
  const resume = (label: string, placed: Placed, disabled = false) =>
    act(label, placed, () => void change(placed.machineId, { type: "RESUME_JOB", job_id: placed.job.id }), disabled);

  /** The ways to pause a Job, once asked for. */
  const pauseBox = (placed: Placed) => {
    const { job, machineId } = placed;
    if (pausing !== keyOf(placed) || job.question || job.pause_options.length === 0) return null;
    return (
      <PauseChoices
        name={job.spec.name}
        options={job.pause_options}
        busy={busy}
        onPause={(how) => void change(machineId, { type: "PAUSE_JOB", job_id: job.id, how }).then(() => setPausing(null))}
        onClose={() => setPausing(null)}
      />
    );
  };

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

  const several = targets.length > 1;
  const label = (id: string) => (several ? nameOf(id) : undefined);
  const active = (list: Placed[], actions: (placed: Placed) => ReactNode) => (
    <ol className={styles.jobs}>
      {list.map((placed) => (
        <ActiveJob
          key={keyOf(placed)}
          job={placed.job}
          machine={label(placed.machineId)}
          host={machines.find((machine) => machine.id === placed.machineId)}
          session={sessionOf(placed.job)}
          now={now}
          more={pauseBox(placed)}
        >
          {actions(placed)}
        </ActiveJob>
      ))}
    </ol>
  );
  const asked = [
    ...all.flatMap(({ job, machineId }) => (job.question ? [{
      key: `${machineId}:${job.id}`, title: job.spec.name, about: job.spec.name, question: job.question,
      answer: (answer: JobAnswer) => void change(machineId, { type: "ANSWER_JOB", job_id: job.id, question_id: job.question!.id, answer }),
    }] : [])),
    ...usable.flatMap(({ machineId, queue }) => (queue?.in_use?.question ? [{
      key: machineId, title: `Your model on ${nameOf(machineId)}`, about: "your model", question: queue.in_use.question,
      answer: (answer: JobAnswer) => void change(machineId, { type: "ANSWER_MACHINE_USE", question_id: queue.in_use!.question!.id, answer }),
    }] : [])),
  ];

  const older = lists.filter((list) => list.problem === "OLDER").map((list) => nameOf(list.machineId));
  const away = [
    ...lists.filter((list) => list.problem === "UNREACHABLE").map((list) => nameOf(list.machineId)),
    ...machines.filter((machine) => !lists.some((list) => list.machineId === machine.id)).map((machine) => machine.name),
  ];

  return (
    <Page dense>
      <PageHeading heavy="Jobs" compact />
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
        ) : list ? (
          <ListForm
            jobs={list.jobs}
            machine={nameOf(list.machineId)}
            morning={usable.find((entry) => entry.machineId === list.machineId)?.queue?.messages?.morning ?? undefined}
            busy={busy}
            onApprove={(jobs, endsAt) =>
              void change(list.machineId, approval(jobs, endsAt)).then((approved) => approved && setList(null))
            }
            onClose={() => setList(null)}
          />
        ) : (
          <div className={parts.tools}>
            <button type="button" className={parts.go} disabled={targets.length === 0} onClick={() => open(targets[0].id)}>
              Add a job
            </button>
            {approvable.map(({ machineId, jobs }) => {
              const words = `${listRuns(machineId) ? "Approve a new list" : "Approve for tonight"}${several ? ` on ${nameOf(machineId)}` : ""}`;
              return (
                <button key={machineId} type="button" className={parts.pill} disabled={busy} onClick={() => {
                  setList({ machineId, jobs });
                  window.scrollTo({ top: 0 });
                }}>
                  {words}
                </button>
              );
            })}
            <span className={styles.aside}>
              {usable.some((entry) => listRuns(entry.machineId))
                ? "Approved jobs start one after another without asking."
                : "Nothing starts by itself until you approve it."}
            </span>
            <MockBadge />
          </div>
        )}
        {error && <p className={styles.problem} role="alert">{error}</p>}
        {older.length > 0 && <p className={styles.note}>Update Sentinal on {older.join(", ")} to use jobs there.</p>}
        {away.length > 0 && <p className={styles.note}>Not online now, so its jobs are not shown: {away.join(", ")}.</p>}
      </div>

      {(asked.length > 0 || attention.length > 0) && (
        <PageSection
          name="Needs you"
          tools={attention.length > 0 && (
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
          )}
        >
          <div className={styles.jobs}>
            {asked.map(({ key, answer, ...rest }) => <Question key={key} {...rest} busy={busy} onAnswer={answer} />)}
            {attention.length > 0 && (
              <ol className={styles.jobs}>
                {attention.map((placed) => (
                  <HeldJob key={keyOf(placed)} job={placed.job} machine={label(placed.machineId)} now={now}>
                    {placed.job.needs_accept &&
                      act("Use it as it is now", placed, () => void change(placed.machineId, { type: "ACCEPT_JOB", job_id: placed.job.id }))}
                    {cancel(placed)}
                  </HeldJob>
                ))}
              </ol>
            )}
          </div>
        </PageSection>
      )}
      {running.length > 0 && (
        <PageSection name="Now">
          {active(running, (placed) => (
            <>
              {placed.job.pause_options.length > 0 && !placed.job.question && pausing !== keyOf(placed) &&
                act(placed.job.state === "PAUSING" ? "Pause now" : "Pause", placed, () => setPausing(keyOf(placed)))}
              {placed.job.state === "PAUSING" && placed.job.pause?.signalled_at === null && resume("Do not pause", placed)}
              {act("Stop", placed, () => setStopping(placed), !placed.job.sessionId)}
            </>
          ))}
        </PageSection>
      )}
      {paused.length > 0 && (
        <PageSection name="Paused">
          {active(paused, (placed) => (
            <>
              {placed.job.needs_accept
                ? act("Use it as it is now", placed, () => void change(placed.machineId, { type: "ACCEPT_JOB", job_id: placed.job.id }))
                : resume("Go on", placed, taken(placed))}
              {act("Stop", placed, () => setStopping(placed))}
            </>
          ))}
        </PageSection>
      )}
      <PageSection name="Next" note={ready.length > 0 && "In this order, one at a time on each Machine."}>
        {ready.length === 0 && <p className={page.empty}>Nothing is waiting.</p>}
        {usable.map(({ machineId }) => {
          const own = ready.filter((placed) => placed.machineId === machineId);
          if (own.length === 0) return null;
          const jobs = all.filter((placed) => placed.machineId === machineId).map(({ job }) => job);
          const holder = jobs.find((job) => holdsMachine(job));
          const left = holder && sessionOf(holder)?.estimate?.left_secs;
          const plan = planOf(jobs, now, left ? left * 1000 : undefined);
          return (
            <div key={machineId} className={styles.next}>
              {several && <h3 className={styles.machineName}>{nameOf(machineId)}</h3>}
              <NightPlan plan={plan} machine={nameOf(machineId)} now={now} />
              {!listRuns(machineId) && <p className={styles.note}>Times are from earlier runs, if you approve the list now.</p>}
              <ol className={styles.queue}>
                {own.map((placed, index) => (
                  <QueuedJob
                    key={keyOf(placed)}
                    job={placed.job}
                    number={index + 1}
                    planned={plan.find(({ id }) => id === placed.job.id)}
                    place={placeInList(placed.job, queueOf(machineId))}
                    now={now}
                  >
                    {act(
                      "Start",
                      placed,
                      () => void change(machineId, { type: "START_JOB", job_id: placed.job.id }),
                      placed.job.reasons.length > 0 || taken(placed),
                    )}
                    {move(own, placed)}
                    {cancel(placed)}
                  </QueuedJob>
                ))}
              </ol>
            </div>
          );
        })}
      </PageSection>
      {usable.length > 0 && (
        <PageSection name="Machines" note="Take a Machine back at any time. The list waits until you are done.">
          <div className={parts.rows}>
            {usable.map((entry) => (
              <MachineLine
                key={entry.machineId}
                list={entry}
                machine={nameOf(entry.machineId)}
                now={now}
                busy={busy}
                onChange={(request) => change(entry.machineId, request)}
              />
            ))}
          </div>
          <Link className={page.all} to="/app/settings/notifications">When Machines write to you about jobs →</Link>
        </PageSection>
      )}
      {finished.length > 0 && (
        <PageSection name="Finished">
          <FinishedJobs
            jobs={finished.map((placed) => ({ key: keyOf(placed), job: placed.job, machine: label(placed.machineId) }))}
            now={now}
            actions={(index) => (
              <>
                {act("Add again", finished[index], () => {
                  open(finished[index].machineId, draftOf(finished[index].job.spec));
                  window.scrollTo({ top: 0 });
                })}
                {act("Remove", finished[index], () => void change(finished[index].machineId, { type: "REMOVE_JOB", job_id: finished[index].job.id }))}
              </>
            )}
          />
        </PageSection>
      )}

      <ConfirmDialog
        open={stopping !== null}
        overline={`Stop · ${stopping ? nameOf(stopping.machineId) : ""}`}
        question={`Stop ${stopping?.job.spec.name ?? ""}?`}
        consequence={`Its terminal ends now. Work since its last save is lost. What it printed stays in its Session.${
          stopping && listRuns(stopping.machineId) ? " The next job of the approved list starts after it. Press Hands off first if you need the Machine." : ""
        }`}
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
