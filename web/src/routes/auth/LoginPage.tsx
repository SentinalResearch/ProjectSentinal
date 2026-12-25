import { useEffect, useRef, useState, type FormEvent } from "react";

import { useAuth } from "../../context/AuthContext";
import { config } from "../../data/config";
import { AuthLayout } from "./AuthLayout";
import styles from "./auth.module.css";
import { ConnectionChecks } from "./ConnectionChecks";
import type { AuthMode } from "./copy";
import { countdownDots, formatClock } from "./countdown";
import { PasswordField } from "./PasswordField";

function modeFromStatus(status: string): AuthMode {
  if (status === "wrong" || status === "locked" || status === "expired") return status;
  return "login";
}

const SHAKE_MS = 450;
const FOOT = "This browser stays signed in until you sign out or the sign-in runs out.";

export function LoginPage() {
  const { status, attempts, lockUntil, message, reachable, login } = useAuth();
  const mode = modeFromStatus(status);

  const [pw, setPw] = useState("");
  const [shown, setShown] = useState(false);
  const [busy, setBusy] = useState(false);
  const [ok, setOk] = useState(false);
  const [shaking, setShaking] = useState(false);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!shaking) return;
    const timer = setTimeout(() => setShaking(false), SHAKE_MS);
    return () => clearTimeout(timer);
  }, [shaking]);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (busy || ok) return;
    input.current?.focus();
    if (pw.length === 0) return;
    setBusy(true);
    const result = await login(pw);
    setBusy(false);
    setPw("");
    if (result.status === "signedIn") setOk(true);
    else setShaking(result.status === "wrong");
  }

  if (!reachable) {
    return (
      <AuthLayout mode="unreachable">
        <ConnectionChecks />
      </AuthLayout>
    );
  }
  if (mode === "locked") {
    return <AuthLayout mode="locked">{lockUntil !== null && <LockCountdown until={lockUntil} />}</AuthLayout>;
  }

  const refused = mode === "wrong" && !busy && !ok;
  return (
    <AuthLayout mode={mode} busy={busy} ok={ok} shaking={shaking} foot={FOOT}>
      <form className={styles.form} onSubmit={handleSubmit}>
        <PasswordField
          inputRef={input}
          id="login-password"
          label="Password"
          value={pw}
          onChange={setPw}
          shown={shown}
          autoFocus
          autoComplete="current-password"
          readOnly={busy || ok}
          invalid={refused}
          describedBy={refused ? "login-error" : undefined}
        >
          <button
            type="button"
            className={styles.word}
            aria-label={shown ? "Hide password" : "Show password"}
            onClick={() => setShown((s) => !s)}
          >
            {shown ? "Hide" : "Show"}
          </button>
          <button type="submit" className={styles.go} aria-label="Sign in">
            <span aria-hidden="true">→</span>
          </button>
        </PasswordField>
        <div className={styles.under}>
          {busy && (
            <span role="status" className={styles.note}>
              Checking…
            </span>
          )}
          {refused && <Refusal id="login-error" attempts={attempts} message={message} />}
        </div>
      </form>
    </AuthLayout>
  );
}

/** Why the last try failed. A message means it was not the password: no tries were used. */
function Refusal({ id, attempts, message }: { id: string; attempts: number; message?: string }) {
  const left = Math.max(0, config.loginMaxAttempts - attempts);
  const lockMinutes = Math.round(config.loginLockMs / 60_000);
  return (
    <>
      <span id={id} role="alert" className={styles.error}>
        {message ?? `Wrong password. ${left === 1 ? `1 try left before a ${lockMinutes}-minute lock.` : `${left} tries left.`}`}
      </span>
      {message === undefined && (
        <span className={styles.tries} aria-hidden="true">
          {Array.from({ length: config.loginMaxAttempts }, (_, i) => (
            <i key={i} data-left={i < left || undefined} />
          ))}
        </span>
      )}
    </>
  );
}

/** The time left on a lock, as a clock and as one dot per second; ends the lock at zero. */
function LockCountdown({ until }: { until: number }) {
  const { clearLock } = useAuth();
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const interval = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(interval);
  }, []);

  const remaining = until - now;
  useEffect(() => {
    if (remaining <= 0) clearLock();
  }, [remaining, clearLock]);

  const dots = countdownDots(remaining, config.loginLockMs);
  return (
    <div>
      <div className={styles.clock} role="timer" aria-label="Time until you can try again">
        {formatClock(remaining)}
      </div>
      <p className={styles.clockNote}>until you can try again</p>
      <svg
        className={styles.seconds}
        viewBox={`0 0 600 ${dots.rows * 10}`}
        fill="none"
        strokeWidth="6"
        strokeLinecap="round"
        aria-hidden="true"
      >
        <path d={dots.gone} stroke="var(--dot)" />
        <path d={dots.left} stroke="var(--text-1)" />
        <path d={dots.now} stroke="var(--s-failed)" />
      </svg>
    </div>
  );
}
