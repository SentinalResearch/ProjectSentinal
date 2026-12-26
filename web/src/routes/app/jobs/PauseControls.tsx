import { useState } from "react";

import { ConfirmDialog } from "../../../components/ConfirmDialog";
import { answerWord, PAUSE_WORD, pauseCost } from "../../../data/jobPause";
import type { JobAnswer } from "../../../protocol/JobAnswer";
import type { JobQuestion } from "../../../protocol/JobQuestion";
import type { PauseHow } from "../../../protocol/PauseHow";
import type { PauseOption } from "../../../protocol/PauseOption";
import page from "../page/Page.module.css";
import styles from "./Jobs.module.css";

/** The ways to pause a Job, each with what it costs. */
export function PauseChoices({ name, options, busy, onPause, onClose }: {
  name: string;
  options: PauseOption[];
  busy: boolean;
  onPause: (how: PauseHow) => void;
  onClose: () => void;
}) {
  return (
    <div className={styles.choices} role="group" aria-label={`Pause ${name}`}>
      {options.map((option) => (
        <div key={option.how}>
          <button type="button" className={page.action} disabled={busy} onClick={() => onPause(option.how)}>
            {PAUSE_WORD[option.how]}
          </button>
          <p className={styles.note}>{pauseCost(option)}</p>
        </div>
      ))}
      <div>
        <button type="button" className={page.action} onClick={onClose}>Do not pause</button>
      </div>
    </div>
  );
}

/** Something only the owner can decide. Until then nothing changes. */
export function Question({ question, about, busy, onAnswer }: {
  question: JobQuestion;
  /** The Job or the model it is about. */
  about: string;
  busy: boolean;
  onAnswer: (answer: JobAnswer) => void;
}) {
  const [ending, setEnding] = useState(false);
  return (
    <div className={styles.question} role="group" aria-label={`Question about ${about}`}>
      {question.text.map((text, index) => <p key={text} className={index === 0 ? styles.reason : styles.note}>{text}</p>)}
      <div className={styles.actions}>
        {question.answers.map((answer) => (
          <button
            key={answer}
            type="button"
            className={page.action}
            disabled={busy}
            onClick={() => (answer === "END" ? setEnding(true) : onAnswer(answer))}
          >
            {answerWord(answer, question.kind)}
          </button>
        ))}
      </div>
      <ConfirmDialog
        open={ending}
        overline="End with force"
        question={`End ${about} now?`}
        consequence="It gets no chance to save. A file it is writing now may be damaged."
        confirmLabel="End it"
        focusCancel
        onConfirm={() => {
          setEnding(false);
          onAnswer("END");
        }}
        onCancel={() => setEnding(false)}
      />
    </div>
  );
}
