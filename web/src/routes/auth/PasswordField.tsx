import type { ReactNode, Ref } from "react";

import styles from "./PasswordField.module.css";

export interface PasswordFieldProps {
  id: string;
  label: string;
  value: string;
  onChange: (value: string) => void;
  /** Show the characters instead of dots. */
  shown: boolean;
  autoComplete: "current-password" | "new-password" | "off";
  autoFocus?: boolean;
  readOnly?: boolean;
  invalid?: boolean;
  /** Id of the message that explains an invalid value. */
  describedBy?: string;
  inputRef?: Ref<HTMLInputElement>;
  /** Buttons at the end of the field. */
  children?: ReactNode;
}

/** A large password field in a blue ring, red when what was typed was refused. */
export function PasswordField(props: PasswordFieldProps) {
  return (
    <div className={styles.field}>
      <label htmlFor={props.id}>{props.label}</label>
      <div className={styles.ring} data-invalid={props.invalid || undefined}>
        <input
          ref={props.inputRef}
          id={props.id}
          type={props.shown ? "text" : "password"}
          value={props.value}
          onChange={(event) => props.onChange(event.target.value)}
          autoComplete={props.autoComplete}
          autoCapitalize="none"
          autoCorrect="off"
          spellCheck={false}
          autoFocus={props.autoFocus}
          readOnly={props.readOnly}
          aria-invalid={props.invalid || undefined}
          aria-describedby={props.describedBy}
          className={styles.input}
        />
        {props.children}
      </div>
    </div>
  );
}
