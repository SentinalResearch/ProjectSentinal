import { useState, type FormEvent } from "react";

import { useAuth } from "../../context/AuthContext";
import { config } from "../../data/config";
import { AuthLayout } from "./AuthLayout";
import styles from "./auth.module.css";
import { PasswordField } from "./PasswordField";

const FOOT = "The password is stored only as an Argon2id hash, on this Machine.";

export function SetupPage() {
  const { setup } = useAuth();
  const [bootstrapToken, setBootstrapToken] = useState("");
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [shown, setShown] = useState(false);
  const [busy, setBusy] = useState(false);
  const [ok, setOk] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const rules = [
    { text: `At least ${config.setupMinPasswordLength} characters`, met: pw.length >= config.setupMinPasswordLength },
    { text: "Both the same", met: pw.length > 0 && pw === pw2 },
  ];
  const valid = bootstrapToken.length > 0 && rules.every((rule) => rule.met);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (!valid || busy || ok) return;
    setBusy(true);
    setError(null);
    const result = await setup(bootstrapToken, pw);
    setBusy(false);
    if (result.status === "signedIn") {
      setOk(true);
    } else {
      setError(result.message ?? "Could not configure the owner password.");
    }
  }

  return (
    <AuthLayout mode="setup" busy={busy} ok={ok} foot={FOOT}>
      <form className={styles.form} onSubmit={handleSubmit}>
        <PasswordField
          id="setup-token"
          label="Machine token"
          value={bootstrapToken}
          onChange={(value) => {
            setBootstrapToken(value);
            setError(null);
          }}
          shown={shown}
          autoFocus
          autoComplete="off"
        />
        <PasswordField id="setup-password" label="New password" value={pw} onChange={setPw} shown={shown} autoComplete="new-password" />
        <PasswordField
          id="setup-again"
          label="The same password again"
          value={pw2}
          onChange={setPw2}
          shown={shown}
          autoComplete="new-password"
        />
        <ul className={styles.rules}>
          {rules.map((rule) => (
            <li key={rule.text} data-met={rule.met || undefined}>
              <span>
                {rule.text}
                <span className="visually-hidden">{rule.met ? ", done" : ", not yet"}</span>
              </span>
            </li>
          ))}
        </ul>
        {error !== null && (
          <div className={styles.under}>
            <span role="alert" className={styles.error}>
              {error}
            </span>
          </div>
        )}
        <div className={styles.buttons}>
          <button type="submit" disabled={!valid} className={`${styles.word} ${styles.action}`}>
            {busy ? "Checking…" : "Create password →"}
          </button>
          <button type="button" className={styles.word} onClick={() => setShown((s) => !s)}>
            {shown ? "Hide" : "Show"}
          </button>
        </div>
      </form>
    </AuthLayout>
  );
}
