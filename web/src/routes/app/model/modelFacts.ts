import type { ModelEngine } from "../../../protocol/ModelEngine";
import type { ModelTestResult } from "../../../protocol/ModelTestResult";

/** Models this release was measured with (docs/MODEL_ENGINE_DESIGN.md, `KNOWN_MODELS` in the daemon). */
export const KNOWN_MODELS = [
  { id: "800ec73f7237cf92649bd98465d334356b73d54332b0a57ebc64983be9cccf30", title: "Qwen3.5 2B, fast file", file: "s2-r4-Q4_0", bytes: 1_200_000_000, right: 727 },
  { id: "2c5ed68f1990989e30c7849d9417df211fb3cd2a716b79b2e3203a3e2aec8cbf", title: "Qwen3.5 2B, first file", file: "s2-r4-Q4_K_M", bytes: 1_200_000_000, right: 719 },
] as const;
export const QUESTIONS = 749;

export const ENGINES: Record<ModelEngine, { title: string; detail: string; typical: string }> = {
  SENTINAL: { title: "Sentinal engine", detail: "Comes with Sentinal. Opens no port, needs no other program.", typical: "0.10 s" },
  LLAMA_SERVER: { title: "llama-server", detail: "Your own copy of llama.cpp. Uses a port that only this Machine can reach.", typical: "0.20 s" },
};

export interface Case {
  command: string;
  exitCode: number;
  lines: string[];
  /** The right line, from 1; null when the output gives no reason. */
  line: number | null;
}

/** Real failures from eval/assistant, chosen to show what the model is good and bad at. */
export const CASES: Case[] = [
  { command: "tar -xf i.png", exitCode: 1, lines: ["tar: Error opening archive: Unrecognized archive format"], line: 1 },
  { command: "zsh t.zsh", exitCode: 127, lines: ["start", "./settings.zsh:source:3: no such file or directory: ./settings.zsh"], line: 2 },
  {
    command: "python3 port.py",
    exitCode: 1,
    lines: [
      "Traceback (most recent call last):",
      '  File "/home/user/work/port.py", line 3, in <module>',
      '    b=socket.socket();b.bind(("127.0.0.1",p))',
      "                      ~~~~~~^^^^^^^^^^^^^^^^^",
      "OSError: [Errno 48] Address already in use",
    ],
    line: 5,
  },
  { command: "python3 sweep.py", exitCode: 137, lines: ["trial 7 finished: 0.81", "trial 8 started"], line: null },
  { command: "bash clean.sh", exitCode: 5, lines: ["removed 12 folders", "rm: skipping missing cache folder"], line: null },
];

export type Verdict = "right" | "partly" | "wrong";
interface Screen {
  name: string;
  text: string;
  /** Qwen3.5 2B, then FunctionGemma 270M. */
  answers: [string, Verdict][];
}

/** Measured before this release with eval/; Sentinal does not read screens with a model yet. */
export const SCREENS: Screen[] = [
  { name: "vLLM server", text: "INFO Uvicorn running on http://0.0.0.0:8000 (Press CTRL+C to quit)", answers: [["Server on port 8000", "right"], ["Server on port 8000", "right"]] },
  { name: "Python unittest", text: "Ran 81 tests in 0.412s\n\nOK (skipped=3)", answers: [["78 passed, 3 skipped", "right"], ["78 passed, 3 skipped", "right"]] },
  { name: "Training log in Chinese", text: "第 1/5 轮  损失=1.989", answers: [["1 of 5, loss 1.989. Kept the unit in Chinese", "partly"], ["Epoch 1 of 5, loss 1.989. Made up: accuracy 7.5", "wrong"]] },
  {
    name: "Lightning progress bar",
    text: "Epoch 2: 20%|████▌     | 40/200 [00:30<00:37, 2.95it/s, v_num=3, loss=2.02, lr=2e-04]",
    answers: [["Step 40 of 200, loss 2.02. Missed the epoch", "partly"], ["Step 20 of 200, which is wrong. Loss 2.02", "wrong"]],
  },
];

/** Each kind of mistake in words, the common ones first. */
export function mistakes({ wrong_line: line, made_up: invented, missed, failed }: ModelTestResult): string {
  const kinds: [number, string][] = [[line, "wrong line"], [invented, "invented reason"], [missed, "missed reason"], [failed, "without an answer"]];
  return kinds.filter(([count]) => count > 0).map(([count, what]) => `${count} ${what}${count > 1 && !what.startsWith("without") ? "s" : ""}`).join(", ") || "None";
}
