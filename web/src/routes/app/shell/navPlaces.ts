/** The main places in the app: the top bar's links, and the phone's full-page menu. */
export interface NavPlace {
  label: string;
  to: string;
}

export const NAV_PLACES: NavPlace[] = [
  { label: "Sessions", to: "/app/overview" },
  { label: "Agents", to: "/app/agents" },
  { label: "Jobs", to: "/app/jobs" },
  { label: "Machines", to: "/app/machines" },
  { label: "History", to: "/app/history" },
  { label: "Recipes", to: "/app/recipes" },
  { label: "Settings", to: "/app/settings" },
];

/** The one place a path belongs to; a Session or Project belongs to Sessions, where it is listed; so does split view. */
export function activePlace(pathname: string): NavPlace | undefined {
  const path = pathname.replace(/\/+$/, "");
  if (
    path === "/app" ||
    path.startsWith("/app/overview") ||
    path.startsWith("/app/sessions") ||
    path.startsWith("/app/split") ||
    path.startsWith("/app/projects")
  ) {
    return NAV_PLACES[0];
  }
  const inPlace = NAV_PLACES.filter((place) => path === place.to || path.startsWith(`${place.to}/`));
  return inPlace.sort((left, right) => right.to.length - left.to.length)[0];
}
