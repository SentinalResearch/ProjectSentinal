import { useCallback, useEffect, useRef, useState } from "react";

import { dataAdapter } from "../../../data";
import type { LocalModelChange } from "../../../data/localModel";
import type { LocalModel } from "../../../protocol/LocalModel";

const REFRESH_MS = 5_000;
const ANSWER_MS = 500;

function reason(error: unknown): string {
  const text = (error instanceof Error ? error.message : "The Machine did not answer.").replace(/^daemon request failed: /, "");
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** One Machine's local model, read again while the page is open, faster while a question waits or a test runs. */
export function useLocalModel(machineId: string) {
  const [model, setModel] = useState<LocalModel | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // An answer read before a change must not put the old state back.
  const changes = useRef(0);

  const refresh = useCallback(async () => {
    const asked = changes.current;
    try {
      const next = await dataAdapter.localModel(machineId);
      if (asked === changes.current) setModel(next);
    } catch (failure) {
      if (asked === changes.current) setProblem(reason(failure));
    }
  }, [machineId]);

  const waits = model !== null && (model.test !== null || model.tries.some(({ state }) => state === "WAITING"));
  useEffect(() => {
    void refresh();
    const timer = setInterval(() => {
      if (!document.hidden) void refresh();
    }, waits ? ANSWER_MS : REFRESH_MS);
    return () => clearInterval(timer);
  }, [refresh, waits]);

  /** Ask for a change; true when the Machine did it. */
  const change = useCallback(async (request: LocalModelChange): Promise<boolean> => {
    setBusy(true);
    setProblem(null);
    changes.current += 1;
    try {
      const next = await dataAdapter.localModel(machineId, request);
      setModel(next);
      return true;
    } catch (failure) {
      setProblem(reason(failure));
      return false;
    } finally {
      changes.current += 1;
      setBusy(false);
    }
  }, [machineId]);

  return { model, problem, busy, change };
}
