import type { ReactNode } from "react";

import styles from "./phone.module.css";

/** A top-level phone page's name, in the site's big type with its blue dot. */
export function PageTitle({ children }: { children: ReactNode }) {
  return <h1 className={styles.bigTitle}>{children}</h1>;
}
