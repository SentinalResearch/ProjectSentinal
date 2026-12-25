import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";

import { useTheme } from "../../../context/ThemeContext";
import { dataAdapter } from "../../../data";
import { isMockData } from "../../../data/mode";
import { useLiveData } from "../../../data/LiveDataContext";
import { TermKeyboard } from "../../../terminal/keyboard/TermKeyboard";
import type { Recipe } from "../../../data/types";
import { settingsTabs } from "../settings-tabs";
import { parseFind, type SearchResult } from "../../../data/search";
import { ghostText, searchText, suggest, type PromptGroup, type PromptSuggestion } from "./promptGrammar";
import styles from "./PromptBar.module.css";

const IS_MAC = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);

let recipeCache: Promise<Recipe[]> | null = null;
function loadRecipes(): Promise<Recipe[]> {
  recipeCache ??= dataAdapter.getRecipes().catch(() => {
    recipeCache = null;
    return [];
  });
  return recipeCache;
}

/** Typing pauses this long before every Machine is asked. */
const SEARCH_DEBOUNCE_MS = 150;
/** Found rows the prompt can show. */
const SEARCH_LIMIT = 8;

const GROUP_LABEL: Record<PromptGroup, string> = {
  ANSWER: "Answer",
  GO: "Go",
  RUN: "Run",
  FIND: "Find",
  DO: "Do",
};

/**
 * Search and commands: the blue pill opened across the page, with a
 * deterministic grammar. It only proposes; the shell performs the chosen
 * action with the same confirmations the rest of the app uses.
 */
export function PromptBar({
  initialText,
  onClose,
  onChoose,
  sheet = false,
}: {
  initialText: string;
  onClose: () => void;
  onChoose: (suggestion: PromptSuggestion, options: { split: boolean }) => void;
  /** Phones: the whole page, typed on the built-in keyboard. */
  sheet?: boolean;
}) {
  const { machines, terminals } = useLiveData();
  const { theme } = useTheme();
  const [text, setText] = useState(initialText);
  const [selected, setSelected] = useState(0);
  const [recipes, setRecipes] = useState<Recipe[]>([]);
  const [found, setFound] = useState<{ query: string; results: SearchResult[] }>();
  const input = useRef<HTMLInputElement>(null);
  const pill = useRef<HTMLLabelElement>(null);
  const listId = useId();

  // Search every Machine once typing settles; a reply for older text is dropped.
  const query = searchText(text);
  useEffect(() => {
    if (query === undefined) return;
    let live = true;
    const timer = setTimeout(() => {
      dataAdapter
        .search({ ...parseFind(query, machines), limit: SEARCH_LIMIT })
        .then((results) => live && setFound({ query, results }))
        .catch(() => live && setFound({ query, results: [] }));
    }, SEARCH_DEBOUNCE_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [query, machines]);

  useEffect(() => {
    let live = true;
    void loadRecipes().then((loaded) => live && setRecipes(loaded));
    return () => {
      live = false;
    };
  }, []);

  // The field starts where the search pill is on the page, at its size.
  useLayoutEffect(() => {
    const to = pill.current;
    const from = document.querySelector("[data-search-pill]");
    if (!to || !from) return;
    delete to.dataset.grow; // Measured at rest, also when React runs this twice.
    const start = from.getBoundingClientRect();
    const end = to.getBoundingClientRect();
    to.style.setProperty("--from-width", `${start.width}px`);
    to.style.setProperty("--from-height", `${start.height}px`);
    to.style.setProperty("--from-x", `${start.left - end.left}px`);
    to.style.setProperty("--from-y", `${start.top - end.top}px`);
    to.dataset.grow = "";
  }, []);

  useEffect(() => {
    const field = input.current;
    if (!field) return;
    field.focus();
    field.setSelectionRange(field.value.length, field.value.length);
  }, []);

  const suggestions = useMemo(
    () =>
      suggest(text, {
        sessions: terminals,
        machines,
        recipes,
        settingsTabs: settingsTabs(isMockData),
        theme: theme === "light" ? "light" : "dark",
        found,
      }),
    [text, terminals, machines, recipes, theme, found],
  );
  const current = suggestions[Math.min(selected, suggestions.length - 1)];
  const ghost = ghostText(text, current);

  function choose(suggestion: PromptSuggestion | undefined, split = false) {
    if (!suggestion) return;
    onChoose(suggestion, { split });
  }

  /** Built-in keyboard bytes edit the input at its caret; ⏎ runs the selection. */
  function typed(bytes: string) {
    const field = input.current;
    const start = field?.selectionStart ?? text.length;
    const end = field?.selectionEnd ?? text.length;
    const place = (next: string, caret: number) => {
      setText(next);
      setSelected(0);
      requestAnimationFrame(() => field?.setSelectionRange(caret, caret));
    };
    if (bytes === "\r") choose(current);
    else if (bytes === "\x7f") {
      if (start !== end) place(text.slice(0, start) + text.slice(end), start);
      else if (start > 0) place(text.slice(0, start - 1) + text.slice(end), start - 1);
    } else if (bytes === "\x1b[D" || bytes === "\x1b[C") {
      const caret = Math.max(0, Math.min(text.length, start + (bytes === "\x1b[C" ? 1 : -1)));
      field?.setSelectionRange(caret, caret);
    } else if (!bytes.startsWith("\x1b") && !/[\x00-\x1f]/.test(bytes)) {
      place(text.slice(0, start) + bytes + text.slice(end), start + bytes.length);
    }
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Escape") {
      event.preventDefault();
      onClose();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (suggestions.length === 0) return;
      const step = event.key === "ArrowDown" ? 1 : -1;
      setSelected((index) => (Math.min(index, suggestions.length - 1) + step + suggestions.length) % suggestions.length);
    } else if (event.key === "Tab") {
      if (!current) return;
      event.preventDefault();
      setText(current.completion);
      setSelected(0);
    } else if (event.key === "Enter") {
      event.preventDefault();
      choose(current, event.metaKey || event.ctrlKey);
    }
  }

  // Groups in suggestion order, so the selected first row is drawn first.
  const order = Array.from(new Set(suggestions.map((suggestion) => suggestion.group)));
  const groups = order.map((group) => ({
    group,
    items: suggestions.map((suggestion, index) => ({ suggestion, index })).filter(({ suggestion }) => suggestion.group === group),
  }));
  const optionId = (index: number) => `${listId}-option-${index}`;

  return (
    <div className={styles.layer} role="presentation" data-prompt data-sheet={sheet || undefined}>
      <div className={styles.scrim} aria-hidden="true" onMouseDown={onClose} />
      <div className={styles.dock} role="dialog" aria-modal="true" aria-label="Prompt">
        {suggestions.length > 0 && (
          <div className={styles.panel}>
            <div id={listId} role="listbox" aria-label="Suggestions" className={styles.list}>
              {groups.map(({ group, items }) => (
                <div key={group} className={styles.group} role="group" aria-labelledby={`${listId}-${group}`}>
                  <div id={`${listId}-${group}`} className={styles.groupLabel} role="presentation">
                    {GROUP_LABEL[group]}
                  </div>
                  {items.map(({ suggestion, index }) => {
                    const active = current === suggestion;
                    return (
                      <div
                        key={suggestion.id}
                        id={optionId(index)}
                        role="option"
                        aria-selected={active}
                        className={styles.row}
                        data-active={active || undefined}
                        // Movement, not enter: a list opening under a still cursor keeps its selection.
                        onMouseMove={() => selected !== index && setSelected(index)}
                        onMouseDown={(event) => {
                          event.preventDefault();
                          choose(suggestion, event.metaKey || event.ctrlKey);
                        }}
                      >
                        <span className={styles.command}>{suggestion.command}</span>
                        <span className={styles.detail}>{suggestion.detail}</span>
                        {active && (
                          <span className={styles.enter} aria-hidden="true">
                            ↵
                          </span>
                        )}
                      </div>
                    );
                  })}
                </div>
              ))}
            </div>
            {!sheet && (
            <div className={styles.footer} aria-hidden="true">
              <span>↵ run</span>
              <span>tab complete</span>
              <span>{IS_MAC ? "⌘↵" : "Ctrl ↵"} open in split</span>
              <span className={styles.footerEnd}>esc close</span>
            </div>
            )}
          </div>
        )}
        <label ref={pill} className={styles.inputPill}>
          <span className={styles.caret} aria-hidden="true">
            /
          </span>
          <span className={styles.field}>
            <input
              ref={input}
              className={styles.input}
              value={text}
              onChange={(event) => {
                setText(event.target.value);
                setSelected(0);
              }}
              onKeyDown={onKeyDown}
              role="combobox"
              aria-label="Command"
              aria-expanded={suggestions.length > 0}
              aria-controls={listId}
              aria-autocomplete="list"
              aria-activedescendant={current ? optionId(suggestions.indexOf(current)) : undefined}
              spellCheck={false}
              autoComplete="off"
              autoCapitalize="off"
              autoCorrect="off"
              inputMode={sheet ? "none" : undefined}
            />
            {ghost && (
              // What Tab would add, drawn after the typed text (5.A).
              <span className={styles.ghost} aria-hidden="true" data-testid="prompt-ghost">
                <span className={styles.ghostTyped}>{text}</span>
                {ghost}
              </span>
            )}
          </span>
          {sheet ? (
            <button type="button" className={styles.cancel} onClick={onClose}>
              Cancel
            </button>
          ) : (
            <span className={styles.grammar} aria-hidden="true">
              go · run · find · y · n · end · inbox
            </span>
          )}
        </label>
        {sheet && <TermKeyboard onBytes={typed} accessory={false} />}
      </div>
    </div>
  );
}
