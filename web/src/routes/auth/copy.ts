import { defaultDaemonHttpUrl } from "../../data/api";
import { config } from "../../data/config";

export type AuthMode = "startup" | "unreachable" | "login" | "wrong" | "locked" | "expired" | "setup";

export interface AuthCopy {
  /** The title: a heavy first line, then a light one. */
  heavy: string;
  light: string;
  /** One sentence under the title; `host` is the server being signed in to. */
  body: (host: string) => string;
}

const SIGN_IN: AuthCopy = {
  heavy: "Sign in",
  light: "to Sentinal",
  body: (host) => `Enter the admin password for ${host}.`,
};

export const AUTH_COPY: Record<AuthMode, AuthCopy> = {
  startup: { heavy: "Connecting", light: "to Sentinal", body: (host) => `Looking for ${host}.` },
  unreachable: {
    heavy: "No answer",
    light: "from the server",
    body: (host) => `Nothing answered at ${host}. Check that Sentinal is running, then try again.`,
  },
  login: SIGN_IN,
  wrong: SIGN_IN,
  locked: {
    heavy: "Locked",
    light: "for now",
    body: () => `Sign-in is paused after ${config.loginMaxAttempts} wrong passwords. Your Sessions keep running.`,
  },
  expired: {
    heavy: "Sign in",
    light: "again",
    body: (host) => `Your sign-in to ${host} ran out. Your Sessions kept running.`,
  },
  setup: {
    heavy: "First run",
    light: "set a password",
    body: () => "Sentinal has one account: yours. You will use this password on every device.",
  },
};

/** The server being signed in to: the daemon's host when it lives elsewhere, else this page's. */
export function serverHost(daemonUrl: string = defaultDaemonHttpUrl(), pageHost: string = window.location.host): string {
  try {
    if (/^https?:\/\//.test(daemonUrl)) return new URL(daemonUrl).host;
  } catch {
    // Fall through to the page host.
  }
  return pageHost;
}
