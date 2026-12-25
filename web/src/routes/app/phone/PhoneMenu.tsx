import { useEffect, useRef } from "react";
import { Link, useLocation } from "react-router-dom";

import { ThemeChoice } from "../../../components/ThemeSwitch";
import { activePlace, NAV_PLACES } from "../shell/navPlaces";
import styles from "./PhoneBar.module.css";

/** Every place as one full page of big words. The shell makes the page under it inert. */
export function PhoneMenu({ onClose }: { onClose: () => void }) {
  const { pathname } = useLocation();
  const active = activePlace(pathname);
  const current = useRef<HTMLAnchorElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    current.current?.focus({ preventScroll: true });
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") close.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className={styles.menu} role="dialog" aria-modal="true" aria-label="Menu">
      <nav className={styles.places} aria-label="Places">
        {NAV_PLACES.map((place) => (
          <Link
            key={place.to}
            ref={place === active ? current : undefined}
            to={place.to}
            className={styles.place}
            aria-current={place === active ? "page" : undefined}
            // Choosing the page you are on changes no address, so close here too.
            onClick={() => close.current()}
          >
            {place.label}
          </Link>
        ))}
      </nav>
      <div className={styles.theme}>
        <ThemeChoice />
      </div>
    </div>
  );
}
