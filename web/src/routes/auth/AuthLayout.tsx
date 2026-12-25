import type { ReactNode } from "react";

import { SentinalMark } from "../../components/SentinalMark";
import { ThemeChoice } from "../../components/ThemeSwitch";
import styles from "./AuthLayout.module.css";
import { AuthMark, dotFor, type AuthMarkProps } from "./AuthMark";
import { AUTH_COPY, serverHost } from "./copy";

export interface AuthLayoutProps extends AuthMarkProps {
  /** Small print at the bottom; omitted when the page has none. */
  foot?: string;
  children?: ReactNode;
}

/**
 * The frame of every page before sign-in: a big title and what to do on the
 * left, the mark on the right showing how it is going. On a phone the mark sits
 * above the title. Nothing about Machines or Sessions is shown here.
 */
export function AuthLayout({ mode, busy = false, ok = false, shaking = false, foot, children }: AuthLayoutProps) {
  const copy = AUTH_COPY[mode];
  const dot = busy || ok ? "var(--accent)" : dotFor(mode);

  return (
    <div className={styles.root}>
      <header className={styles.head}>
        <span className={styles.logo}>
          <SentinalMark size={26} accent={dot} />
        </span>
        <ThemeChoice />
      </header>
      <main className={styles.main}>
        <div className={styles.copy}>
          <h1 className={styles.title}>
            <span className={styles.heavy}>
              {copy.heavy}
              <i className={styles.dot} style={{ background: dot }} aria-hidden="true" />
            </span>{" "}
            <span className={styles.light}>{copy.light}</span>
          </h1>
          <p className={styles.body} role="status">{copy.body(serverHost())}</p>
          {children}
          {foot !== undefined && <p className={styles.foot}>{foot}</p>}
        </div>
        <div className={styles.mark} data-ok={ok || undefined}>
          <AuthMark mode={mode} busy={busy} ok={ok} shaking={shaking} />
        </div>
      </main>
    </div>
  );
}
