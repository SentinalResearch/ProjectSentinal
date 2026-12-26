import { useId, type ReactNode } from "react";

import styles from "./Parts.module.css";

/** On or off, at once: nothing to save. */
export function Switch({ label, on, disabled, onChange }: { label: string; on: boolean; disabled?: boolean; onChange: (on: boolean) => void }) {
  return (
    <button type="button" role="switch" aria-checked={on} aria-label={label} className={styles.switch} disabled={disabled} onClick={() => onChange(!on)} />
  );
}

export interface PickOption<T extends string> {
  value: T;
  title: string;
  detail?: ReactNode;
  /** What stands at the right: a state, a score. */
  side?: ReactNode;
  disabled?: boolean;
}

/** Pick one from a list where each needs more than a word. */
export function PickList<T extends string>({ label, options, value, disabled, onChange }: {
  label: string;
  options: readonly PickOption<T>[];
  value: T | null;
  disabled?: boolean;
  onChange: (value: T) => void;
}) {
  const name = useId();
  return (
    <div role="radiogroup" aria-label={label} className={styles.rows}>
      {options.map((option) => (
        <label key={option.value} className={styles.pick} data-off={option.disabled || undefined}>
          <input type="radio" name={name} checked={option.value === value} disabled={disabled || option.disabled} onChange={() => onChange(option.value)} />
          <span className={styles.pickText}>
            <span className={styles.rowTitle}>{option.title}</span>
            {option.detail && <span className={styles.dim}>{option.detail}</span>}
          </span>
          {option.side && <span className={styles.side}>{option.side}</span>}
        </label>
      ))}
    </div>
  );
}

/** One line of a list: what it is, what that means, and what can be done. */
export function Row({ title, detail, children }: { title: ReactNode; detail?: ReactNode; children?: ReactNode }) {
  return (
    <div className={styles.row}>
      <div className={styles.rowText}>
        <span className={styles.rowTitle}>{title}</span>
        {detail && <span className={styles.dim}>{detail}</span>}
      </div>
      {children && <div className={styles.rowTools}>{children}</div>}
    </div>
  );
}

/** Short facts, each with its name above it. */
export function Facts({ facts }: { facts: readonly (readonly [string, ReactNode] | null | false | undefined)[] }) {
  return (
    <dl className={styles.facts}>
      {facts.map((fact) => fact && (
        <div key={fact[0]}>
          <dt>{fact[0]}</dt>
          <dd>{fact[1]}</dd>
        </div>
      ))}
    </dl>
  );
}
