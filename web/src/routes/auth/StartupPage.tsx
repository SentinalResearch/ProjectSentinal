import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";

import { useAuth } from "../../context/AuthContext";
import type { AuthStatus } from "../../data/types";
import { AuthLayout } from "./AuthLayout";
import { ConnectionChecks } from "./ConnectionChecks";

/** Shortest time the startup screen stays up, so a fast check doesn't flash. */
export const STARTUP_HOLD_MS = 600;

/** Where startup sends the browser once the server has answered. */
export function startupDestination(status: AuthStatus): string {
  if (status === "signedIn") return "/app/overview";
  if (status === "setup") return "/setup";
  return "/login";
}

function prefersReducedMotion(): boolean {
  return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/**
 * `/` — the first screen: reaches the server, checks the connection and the
 * sign-in, then hands off to sign-in, first run or the app. Shows nothing
 * about Machines or Sessions before sign-in.
 */
export function StartupPage() {
  const { loading, reachable, status } = useAuth();
  const navigate = useNavigate();
  const [held, setHeld] = useState(() => !prefersReducedMotion());

  useEffect(() => {
    if (!held) return;
    const timer = setTimeout(() => setHeld(false), STARTUP_HOLD_MS);
    return () => clearTimeout(timer);
  }, [held]);

  useEffect(() => {
    if (!loading && reachable && !held) navigate(startupDestination(status), { replace: true });
  }, [loading, reachable, held, status, navigate]);

  const unreachable = !loading && !reachable;

  return (
    <AuthLayout
      mode={unreachable ? "unreachable" : "startup"}
      busy={!unreachable}
      foot={unreachable ? undefined : "Nothing about your Machines is shown until you sign in."}
    >
      <ConnectionChecks />
    </AuthLayout>
  );
}
