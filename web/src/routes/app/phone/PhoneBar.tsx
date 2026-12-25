import { useEffect, useRef, useState, type RefObject } from "react";
import { useLocation } from "react-router-dom";

import { useNewSession } from "../NewSession";
import styles from "./PhoneBar.module.css";
import { PhoneMenu } from "./PhoneMenu";

/**
 * The bottom bar, under the thumb: Menu, search with its blue ring, and New.
 * Menu opens every place as one full page of big words.
 */
export function PhoneBar({
  search,
  onSearch,
  menu,
  onMenu,
}: {
  /** The search button, so focus can return to it. */
  search: RefObject<HTMLButtonElement | null>;
  onSearch: () => void;
  menu: boolean;
  onMenu: (open: boolean) => void;
}) {
  const { pathname, search: query } = useLocation();
  const toggle = useRef<HTMLButtonElement>(null);
  const newSession = useNewSession((id) => `/app/sessions/${id}/terminal`);
  const [seen, setSeen] = useState(pathname + query);
  // Going anywhere closes the menu.
  useEffect(() => {
    if (seen === pathname + query) return;
    setSeen(pathname + query);
    onMenu(false);
  }, [seen, pathname, query, onMenu]);

  return (
    <>
      {menu && (
        <PhoneMenu
          onClose={() => {
            onMenu(false);
            toggle.current?.focus();
          }}
        />
      )}
      <div className={styles.bar} data-menu={menu || undefined}>
        <button ref={toggle} type="button" className={styles.word} aria-expanded={menu} onClick={() => onMenu(!menu)}>
          {menu ? "Close" : "Menu"}
        </button>
        {!menu && (
          <>
            <button ref={search} type="button" className={styles.search} data-search-pill onClick={onSearch} aria-label="Search or type a command">
              Search
            </button>
            <button type="button" className={styles.word} aria-label="New session" onClick={() => newSession.start()}>
              New
            </button>
          </>
        )}
      </div>
      {newSession.chooser}
    </>
  );
}
