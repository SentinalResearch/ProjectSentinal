import type { NotificationRuleSet } from "../../../data/types";
import { KINDS, type Kind } from "../notificationKinds";
import styles from "./phoneSettings.module.css";

/** One Session's own notification rules as wrapping chips. */
export function RuleChips({ rule, onToggle }: { rule: NotificationRuleSet; onToggle: (kind: Kind) => void }) {
  return (
    <div className={styles.chips}>
      {KINDS.map((kind) => (
        <button key={kind.key} type="button" className={styles.chip} aria-pressed={rule[kind.key]} onClick={() => onToggle(kind.key)}>
          {kind.label}
        </button>
      ))}
    </div>
  );
}
