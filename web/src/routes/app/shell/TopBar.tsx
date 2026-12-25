import { useEffect, useRef, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router-dom";

import { DevBadge } from "../../../components/DevBadge";
import { SentinalMark } from "../../../components/SentinalMark";
import { ThemeChoice, ThemeSwitch } from "../../../components/ThemeSwitch";
import { needsAttention } from "../../../data/format";
import { useLiveData } from "../../../data/LiveDataContext";
import type { Session } from "../../../data/types";
import { useNewSession } from "../NewSession";
import { BarCard } from "./BarCard";
import { useUnreadCount } from "./IslandInbox";
import { activePlace, NAV_PLACES } from "./navPlaces";
import type { BackEntry } from "./SheetStage";
import styles from "./TopBar.module.css";
import { OPEN_INBOX_EVENT } from "./usePromptActions";

const IS_MAC = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);

/**
 * The menu bar on desktop: the mark, the main places as words, search with its
 * blue ring, unread notifications, theme, and New session. What asks for an
 * answer drops in under it (BarCard).
 */
export function TopBar({
  onOpenPrompt,
  interrupting = null,
  ending = false,
  onCloseInterrupt,
  back = [],
}: {
  onOpenPrompt: (prefill?: string) => void;
  interrupting?: Session | null;
  ending?: boolean;
  onCloseInterrupt?: () => void;
  /** Pages you can go back to, newest first. */
  back?: BackEntry[];
}) {
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const { terminals } = useLiveData();
  const active = activePlace(pathname);
  const needs = terminals.filter(needsAttention).length;
  const unread = useUnreadCount(terminals);
  const newSession = useNewSession((id) => `/app/sessions/${id}`);
  const bar = useRef<HTMLElement>(null);
  const [inboxOpen, setInboxOpen] = useState(false);
  useEffect(() => {
    const open = () => setInboxOpen(true);
    window.addEventListener(OPEN_INBOX_EVENT, open);
    return () => window.removeEventListener(OPEN_INBOX_EVENT, open);
  }, []);
  // A click outside the bar and its card closes the inbox.
  useEffect(() => {
    if (!inboxOpen) return;
    const away = (event: PointerEvent) => {
      if (!bar.current?.contains(event.target as Node)) setInboxOpen(false);
    };
    document.addEventListener("pointerdown", away);
    return () => document.removeEventListener("pointerdown", away);
  }, [inboxOpen]);

  return (
    <>
      <nav ref={bar} className={styles.bar} aria-label="Sentinal">
        <Link to="/app/overview" className={styles.logo} aria-label="Sentinal, home">
          <SentinalMark size={26} />
        </Link>
        <DevBadge />
        <div className={styles.places} role="group" aria-label="Places">
          {NAV_PLACES.map((place) => {
            const count = place === NAV_PLACES[0] ? needs : 0;
            return (
              <Link
                key={place.to}
                to={place.to}
                className={styles.place}
                aria-current={place === active ? "page" : undefined}
                aria-label={count > 0 ? `${place.label}, ${count} need${count === 1 ? "s" : ""} you` : undefined}
              >
                {place.label}
                {count > 0 && <span className={styles.needs}>{count}</span>}
              </Link>
            );
          })}
          {back.length > 0 && <BackPill back={back} onGo={(entry) => navigate(entry.href)} />}
        </div>
        <button
          type="button"
          className={styles.search}
          data-search-pill
          onClick={() => onOpenPrompt()}
          aria-label="Search or type a command"
          aria-keyshortcuts={IS_MAC ? "Meta+K /" : "Control+K /"}
          title={`Search, or type a command (/ or ${IS_MAC ? "⌘K" : "Ctrl K"})`}
        >
          <span>Search</span>
          <kbd>/</kbd>
        </button>
        {(unread > 0 || inboxOpen) && (
          <button
            type="button"
            className={styles.unread}
            aria-expanded={inboxOpen}
            aria-label={unread > 0 ? `${unread} unread notification${unread === 1 ? "" : "s"}` : "Notifications"}
            title="Notifications"
            onClick={() => setInboxOpen((open) => !open)}
          >
            {unread > 0 ? unread : "×"}
          </button>
        )}
        <span className={styles.themeWide}>
          <ThemeChoice />
        </span>
        <span className={styles.themeNarrow}>
          <ThemeSwitch />
        </span>
        <button type="button" className={styles.newSession} onClick={() => newSession.start()}>
          New session →
        </button>
        <BarCard
          interrupting={interrupting}
          ending={ending}
          onCloseInterrupt={onCloseInterrupt}
          inboxOpen={inboxOpen}
          onCloseInbox={() => setInboxOpen(false)}
          quiet={/^\/app(\/overview)?\/?$/.test(pathname)}
        />
      </nav>
      {newSession.chooser}
    </>
  );
}

/**
 * Going back: "← Recipes" goes back one (⌘[ too); hover or focus shows the earlier pages.
 */
function BackPill({ back, onGo }: { back: BackEntry[]; onGo: (entry: BackEntry) => void }) {
  const [newest, ...earlier] = back;
  return (
    <span className={styles.back}>
      <button
        type="button"
        className={styles.backPill}
        onClick={() => onGo(newest)}
        aria-label={`Back to ${newest.label}`}
        aria-keyshortcuts="Meta+BracketLeft"
        title={`Back to ${newest.label} (⌘[)`}
      >
        {`← ${newest.label}`}
      </button>
      {earlier.length > 0 && (
        <span className={styles.backMenu} role="group" aria-label="Earlier pages">
          {earlier.slice(0, 4).map((entry) => (
            <button key={entry.key} type="button" className={styles.backItem} onClick={() => onGo(entry)} aria-label={`Back to ${entry.label}`}>
              {entry.state ? <span className={styles.backDot} data-state={entry.state} aria-hidden="true" /> : <span className={styles.backDot} aria-hidden="true" />}
              {entry.label}
            </button>
          ))}
        </span>
      )}
    </span>
  );
}
