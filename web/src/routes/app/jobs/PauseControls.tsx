import { useState } from "react";

import { ConfirmDialog } from "../../../components/ConfirmDialog";
import { answerWord, PAUSE_WORD, pauseCost } from "../../../data/jobPause";
import type { JobAnswer } from "../../../protocol/JobAnswer";
import type { JobQuestion } from "../../../protocol/JobQuestion";
import type { PauseHow } from "../../../protocol/PauseHow";
import type { PauseOption } from "../../../protocol/PauseOption";
import { Row } from "../page/Parts";
import parts from "../page/Parts.module.css";
import styles from "./Jobs.module.css";

const PAUSE_BUTTON: Record<PauseHow, string> = { AFTER_CHECKPOINT: "Pause then", NOW: "Stop now", FREEZE: "Freeze" };

/** The ways to pause a Job, each with what it costs. */
export function PauseChoices({ name, options, busy, onPause, onClose }: {
  name: string;
  options: PauseOption[];
  busy: boolean;
  onPause: (how: PauseHow) => void;
  onClose: () => void;
}) {
  return (
    <div className={parts.box} role="group" aria-label={`Pause ${name}`}>
      <h3 className={styles.boxTitle}>How should it pause?</h3>
      <div className={parts.rows}>
        {options.map((option, index) => (
          <Row key={option.how} title={PAUSE_WORD[option.how]} detail={pauseCost(option)}>
            <button
              type="button"
              className={option.how === "NOW" ? parts.stop : index === 0 ? parts.go : parts.pill}
              disabled={busy}
              aria-label={`${PAUSE_BUTTON[option.how]}: ${PAUSE_WORD[option.how]}`}
              onClick={() => onPause(option.how)}
            >
              {PAUSE_BUTTON[option.how]}
            </button>
          </Row>
        ))}
      </div>
      <div>
        <button type="button" className={parts.link} onClick={onClose}>Keep it running</button>
      </div>
    </div>
  );
}

/** Something only the owner can decide. Until then nothing changes. */
export function Question({ question, title, about, busy, onAnswer }: {
  question: JobQuestion;
  title: string;
  /** The Job or the model it is about. */
  about: string;
  busy: boolean;
  onAnswer: (answer: JobAnswer) => void;
}) {
  const [ending, setEnding] = useState(false);
  return (
    <div className={parts.box} data-ask role="group" aria-label={`Question about ${about}`}>
      <h3 className={styles.boxTitle}>{title}</h3>
      {question.text.map((text) => <p key={text}>{text}</p>)}
      <div className={parts.tools}>
        {question.answers.map((answer, index) => (
          <button
            key={answer}
            type="button"
            className={answer === "END" ? parts.stop : index === 0 ? parts.go : parts.pill}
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
