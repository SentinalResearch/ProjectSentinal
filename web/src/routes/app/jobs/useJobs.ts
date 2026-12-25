import { useCallback, useEffect, useRef, useState } from "react";

import { dataAdapter } from "../../../data";
import type { JobChange, MachineJobs } from "../../../data/jobs";

const REFRESH_MS = 5_000;

function reason(error: unknown): string {
  const text = error instanceof Error ? error.message : "The Machine did not answer.";
  const plain = text.replace(/^daemon request failed: /, "");
  return plain.charAt(0).toUpperCase() + plain.slice(1);
}

/** Every Machine's Jobs, read again while the page is open, and one change at a time. */
export function useJobs() {
  const [lists, setLists] = useState<MachineJobs[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // An answer read before a change must not put the old list back.
  const changes = useRef(0);

  const refresh = useCallback(async () => {
    const asked = changes.current;
    try {
      const next = await dataAdapter.getJobs();
      if (asked === changes.current) setLists(next);
    } catch (failure) {
      setLists((shown) => shown ?? []);
      setError(reason(failure));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const timer = setInterval(() => {
      if (!document.hidden) void refresh();
    }, REFRESH_MS);
    return () => clearInterval(timer);
  }, [refresh]);

  /** Ask one Machine; true when it did it. */
  const change = useCallback(async (machineId: string, request: JobChange): Promise<boolean> => {
    setBusy(true);
    setError(null);
    changes.current += 1;
    try {
      const jobs = await dataAdapter.changeJobs(machineId, request);
      setLists((shown) => (shown ?? []).map((list) => (list.machineId === machineId ? { ...list, jobs } : list)));
      return true;
    } catch (failure) {
      setError(reason(failure));
      return false;
    } finally {
      changes.current += 1;
      setBusy(false);
      // A refused start may have found a new problem with the Job.
      void refresh();
    }
  }, [refresh]);

  return { lists, error, busy, change };
}
