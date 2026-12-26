import { useCallback, useMemo, useRef, useState } from "react";
import { Outlet, useLocation } from "react-router-dom";

import { noteSearchUsed } from "../../../components/LearnTip";
import { useLiveData } from "../../../data/LiveDataContext";
import { ConnectionLost } from "../ConnectionLost";
import { PromptBar } from "../shell/PromptBar";
import type { PromptSuggestion } from "../shell/promptGrammar";
import { ShellContext, type ShellValue } from "../shell/ShellContext";
import { usePromptActions } from "../shell/usePromptActions";
import { IslandBackContext, type IslandBack } from "./islandBack";
import { MobileIsland } from "./MobileIsland";
import { PhoneBar } from "./PhoneBar";
import styles from "./phone.module.css";

/**
 * The phone shell: the mark and unread count on top, and a bottom bar with
 * Menu, search and New. Detail screens put ‹ back in the top row. The prompt
 * is the fast path everywhere but on the terminal, which owns the bottom edge.
 */
export function PhoneShell() {
  const [back, setBack] = useState<IslandBack | null>(null);
  const onTerminal = useLocation().pathname.endsWith("/terminal");
  const [prompt, setPrompt] = useState<{ text: string } | null>(null);
  const [menu, setMenu] = useState(false);
  const { perform, dialogs } = usePromptActions();
  const lost = useLiveData().lostSince != null;
  const pill = useRef<HTMLButtonElement>(null);

  const openPrompt = useCallback((prefill = "") => {
    setPrompt({ text: prefill });
    noteSearchUsed();
  }, []);
  const shell = useMemo<ShellValue>(() => ({ openPrompt }), [openPrompt]);

  function choose(suggestion: PromptSuggestion, options: { split: boolean }) {
    setPrompt(null);
    if (perform(suggestion, options) === "keep-focus") pill.current?.focus();
  }

  return (
    <ShellContext.Provider value={shell}>
      <IslandBackContext.Provider value={setBack}>
        <div className={styles.shell} data-lost={lost || undefined}>
          <div inert={prompt || menu ? true : undefined}>
            <MobileIsland back={back} docked={onTerminal} />
          </div>
          <ConnectionLost />
          <main className={styles.main} inert={prompt || menu ? true : undefined}>
            <Outlet />
          </main>
          {/* The terminal screen's keyboard owns the bottom edge. */}
          {!onTerminal && <PhoneBar search={pill} onSearch={() => openPrompt()} menu={menu} onMenu={setMenu} />}
          {prompt && (
            <PromptBar
              sheet
              initialText={prompt.text}
              onClose={() => {
                setPrompt(null);
                pill.current?.focus();
              }}
              onChoose={choose}
            />
          )}
          {dialogs}
        </div>
      </IslandBackContext.Provider>
    </ShellContext.Provider>
  );
}
