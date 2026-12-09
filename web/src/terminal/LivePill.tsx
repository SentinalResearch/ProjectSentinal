import type { Terminal } from "@xterm/xterm";
import { useEffect, useState } from "react";

import { hiddenBelow, newestTop } from "./boxScroll";
import styles from "./ResumeTag.module.css";


/**
 * Shown while the viewer is scrolled up (in the scrollback, or above the
 * newest rows of a screen taller than its box): one tap back to the newest output.
 */
export function LivePill({ terminal, host }: { terminal: Terminal | null; host?: HTMLElement | null }) {
  const [scrolledUp, setScrolledUp] = useState(false);
  useEffect(() => {
    if (!terminal) return;
    let frame = 0;
    // After this frame: the box follows new output in the same callbacks.
    const check = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const buffer = terminal.buffer.active;
        setScrolledUp(buffer.viewportY < buffer.baseY || (host ? hiddenBelow(host) : false));
      });
    };
    const scrolled = terminal.onScroll(check);
    const written = terminal.onWriteParsed(check);
    host?.addEventListener("scroll", check, { passive: true });
    check();
    return () => {
      cancelAnimationFrame(frame);
      scrolled.dispose();
      written.dispose();
      host?.removeEventListener("scroll", check);
    };
  }, [terminal, host]);
  if (!terminal || !scrolledUp) return null;
  return (
    <button
      type="button"
      className={styles.livePill}
      onClick={() => {
        terminal.scrollToBottom();
        if (host) host.scrollTop = newestTop(host);
      }}
    >
      ↓ Back to the latest
    </button>
  );
}
