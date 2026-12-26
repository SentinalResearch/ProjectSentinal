import type { ReactNode } from "react";

import { useIsPhone } from "../../../hooks/useViewport";
import styles from "./Page.module.css";

/** The paper every page is set on. */
export function Page({ children, dense }: { children: ReactNode; /** Many parts on one page: smaller names, less paper between them. */ dense?: boolean }) {
  return (
    <div className={styles.page} data-phone={useIsPhone() || undefined} data-dense={dense || undefined}>
      {children}
    </div>
  );
}

/** A page's name in the site's big type: the heavy word with its blue dot, then a light one. */
export function PageHeading({ heavy, light, compact }: { heavy: string; light?: string; compact?: boolean }) {
  return (
    <h1 className={styles.title} data-compact={compact || undefined}>
      <span className={styles.dotted}>{heavy}</span> {light && <span className={styles.light}>{light}</span>}
    </h1>
  );
}

/** A named part of a page: the name at the left, the content beside it. */
export function PageSection({ name, note, tools, children }: { name: string; /** What it is for, in a sentence. */ note?: ReactNode; tools?: ReactNode; children: ReactNode }) {
  return (
    <section className={styles.section} aria-label={name}>
      <header className={styles.sectionHead}>
        <h2 className={styles.sectionTitle}>{name}</h2>
        {note && <p className={styles.sectionNote}>{note}</p>}
        {tools && <div className={styles.sectionTools}>{tools}</div>}
      </header>
      <div className={styles.body}>{children}</div>
    </section>
  );
}

export interface Choice<T extends string> {
  value: T;
  label: string;
  count?: number;
}

/** Pick one of a few: a dot before each word, blue on the one chosen. */
export function Choices<T extends string>({
  label,
  options,
  value,
  onChange,
}: {
  label: string;
  options: readonly Choice<T>[];
  value: T | null;
  onChange: (value: T) => void;
}) {
  return (
    <div className={styles.choices} role="group" aria-label={label}>
      {options.map((option) => (
        <button key={option.value} type="button" className={styles.tool} aria-pressed={value === option.value} onClick={() => onChange(option.value)}>
          {option.label}
          {option.count !== undefined && <span className={styles.count}>{option.count}</span>}
        </button>
      ))}
    </div>
  );
}
