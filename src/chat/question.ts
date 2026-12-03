// Agent questions (the `AskUserQuestion` tool). The request's input holds the questions;
// the answer is a map from each question's text to the chosen label(s), verified
// against the CLI (design doc §9, item 14).

import type { PermissionRequest } from "./events";

export interface QuestionOption {
  label: string;
  description: string | null;
}

export interface Question {
  question: string;
  header: string | null;
  options: QuestionOption[];
  multiSelect: boolean;
}

/** What the user picked for one question, plus anything typed under "Other". */
export interface Selection {
  chosen: string[];
  other: string;
}

export const isQuestion = (r: PermissionRequest) => r.toolName === "AskUserQuestion";

const str = (v: unknown): string | null => (typeof v === "string" ? v : null);

/** The questions in a request, skipping any that are malformed. */
export function questionsOf(request: PermissionRequest): Question[] {
  const raw = (request.input as { questions?: unknown } | null)?.questions;
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((q): Question[] => {
    const text = str(q?.question);
    if (!text) return [];
    const options = Array.isArray(q.options)
      ? q.options.flatMap((o: unknown): QuestionOption[] => {
          const label = str((o as { label?: unknown })?.label);
          return label
            ? [{ label, description: str((o as { description?: unknown }).description) }]
            : [];
        })
      : [];
    return [{ question: text, header: str(q.header), options, multiSelect: q.multiSelect === true }];
  });
}

/** The answer for one question, or null if it has none yet. */
export function answerFor(q: Question, s: Selection): string | null {
  const other = s.other.trim();
  if (q.multiSelect) {
    const all = [...s.chosen, ...(other ? [other] : [])];
    return all.length ? all.join(", ") : null;
  }
  return other || s.chosen[0] || null;
}

/** The `answers` map to send, or null until every question has an answer. */
export function buildAnswers(
  questions: Question[],
  selections: Selection[],
): Record<string, string> | null {
  if (questions.length === 0) return null;
  const answers: Record<string, string> = {};
  for (const [i, q] of questions.entries()) {
    const a = answerFor(q, selections[i] ?? { chosen: [], other: "" });
    if (a === null) return null;
    answers[q.question] = a;
  }
  return answers;
}

/** Updates a selection when an option is clicked. */
export function toggle(q: Question, s: Selection, label: string) {
  if (!q.multiSelect) {
    s.chosen = [label];
    s.other = "";
  } else if (s.chosen.includes(label)) {
    s.chosen = s.chosen.filter((l) => l !== label);
  } else {
    s.chosen = [...s.chosen, label];
  }
}
