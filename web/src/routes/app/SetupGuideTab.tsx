import type { ReactNode } from "react";

import { CopyButton } from "../../components/CopyButton";
import settings from "./SettingsPage.module.css";
import styles from "./SetupGuideTab.module.css";

const PLACEHOLDER = "curl -fsSL https://YOUR-CONTROL.ts.net/install.sh | sh";

/**
 * The worker install command for a control served at `origin`. Only the
 * control's Tailscale HTTPS address serves `install.sh`; a plain-HTTP
 * (development) origin has no command.
 */
export function installCommand(origin: string): string | null {
  if (!origin.startsWith("https://")) return null;
  return `curl -fsSL ${origin.replace(/\/+$/, "")}/install.sh | sh`;
}

function Command({ text, copyLabel }: { text: string; copyLabel?: string }) {
  return (
    <div className={styles.commandRow}>
      <code className={`${styles.command} mono`}>{text}</code>
      {copyLabel && <CopyButton text={text} label={copyLabel} />}
    </div>
  );
}

function Step({ number, title, children }: { number: number; title: string; children: ReactNode }) {
  return (
    <section className={styles.step} aria-label={title}>
      <span className={styles.number} aria-hidden="true">
        {number}
      </span>
      <div className={styles.stepBody}>
        <h3 className={styles.stepTitle}>{title}</h3>
        {children}
      </div>
    </section>
  );
}

export interface SetupGuideTabProps {
  /** The address this page was opened at (tests pass one). */
  origin?: string;
}

/** Settings → Set up a Machine: install a worker on a new Machine and connect it to this control. */
export function SetupGuideTab({ origin = window.location.origin }: SetupGuideTabProps) {
  const install = installCommand(origin);

  return (
    <div className={styles.page}>
      <header className={settings.tabHeader}>
        <div className={settings.tabHeaderText}>
          <h2 className={settings.tabTitle}>Set up a Machine</h2>
          <span className={settings.tabSubtitle}>
            Install Sentinal on another Mac or Linux computer and connect it here. About five minutes.
          </span>
        </div>
      </header>

      <Step number={1} title="Before you start">
        <ul className={styles.list}>
          <li>
            The new Machine runs macOS on Apple silicon, or Linux (x86-64 or ARM64). Intel Macs are not supported.
          </li>
          <li>
            Tailscale is installed and signed in to the same Tailnet as this control. Check with{" "}
            <code className="mono">tailscale ip -4</code>: it prints an address starting with 100.
          </li>
        </ul>
      </Step>

      <Step number={2} title="Install">
        <p className={styles.text}>In a terminal on the new Machine, run:</p>
        <Command text={install ?? PLACEHOLDER} copyLabel={install ? "Copy install command" : undefined} />
        {install ? (
          <p className={styles.note}>
            It downloads from this control over your Tailnet, checks the release signature, installs{" "}
            <code className="mono">sentinal</code> and <code className="mono">sentinald</code> in{" "}
            <code className="mono">~/.local/bin</code>, and starts the service. Nothing goes to the internet.
          </p>
        ) : (
          <p className={styles.note}>
            Open this page at your control&apos;s HTTPS address (https://…ts.net) to get the exact command, or replace
            YOUR-CONTROL with it.
          </p>
        )}
        <p className={styles.note}>Open a new terminal afterwards so it finds the sentinal command.</p>
      </Step>

      <Step number={3} title="Connect it to this control">
        <p className={styles.text}>On the new Machine, run:</p>
        <Command text="sentinal setup" copyLabel="Copy" />
        <p className={styles.note}>
          Choose <strong>Connect to my existing Sentinal</strong> and pick this control. The Machine shows four words.
          Here, under Settings → Machines, press <strong>Approve</strong> on the request with the same words.
        </p>
        <p className={styles.note}>
          Or use a one-time code: Settings → Machines → <strong>Add a Machine</strong> shows a code and the command to
          run.
        </p>
      </Step>

      <Step number={4} title="Check it">
        <Command text="sentinal doctor" copyLabel="Copy" />
        <p className={styles.note}>
          Every line should say OK. If the Machine does not appear online, doctor says why: Tailscale not connected,
          the service not answering, or the control unreachable. To restart the service, run{" "}
          <code className="mono">sentinal restart</code>.
        </p>
      </Step>

      <Step number={5} title="On a Mac: stop permission prompts">
        <p className={styles.note}>
          A Session opened in Desktop, Documents or Downloads waits for macOS to ask permission at the Mac. To allow it
          once for good: System Settings → Privacy &amp; Security → Full Disk Access, click +, press ⌘⇧G, enter{" "}
          <code className="mono">~/.local/bin/sentinald</code>, turn it on, then run{" "}
          <code className="mono">sentinal restart</code>.
        </p>
      </Step>

      <Step number={6} title="Keep it up to date">
        <Command text="sentinal update" copyLabel="Copy" />
        <p className={styles.note}>
          Updates come from this control. Terminals that are running keep running through an update.
        </p>
      </Step>
    </div>
  );
}
