/**
 * RAG Evaluation — judge quality of candidate answers.
 *
 * The judge output is preformatted by the caller (CLI package)
 * per the expert-judge skill contract. This module only parses and
 * aggregates the scores into a JudgeResult.
 */

import type { ScoredChunk } from "./types.ts";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export interface AnswerResult {
  answer: string;
  inputTokens: number;
  outputTokens: number;
  costUsd: number;
  durationMs: number;
  model: string;
  contextTokens: number;
}

export interface JudgeScore {
  correctness: number;
  completeness: number;
  groundedness: number;
  hallucination_count?: number;
  similarity?: number;
  overall: number;
  reasoning: string;
}

export interface JudgeResult {
  scores: Record<string, JudgeScore>;
  expertAnswer?: string;
  inputTokens: number;
  outputTokens: number;
  costUsd: number;
  durationMs: number;
  model: string;
}

// ---------------------------------------------------------------------------
// Expert Judge input (preformatted by caller per judge skill)
// ---------------------------------------------------------------------------

export interface JudgeModeScore {
  correctness: number;
  completeness: number;
  groundedness: number;
  hallucination_count: number;
  reasoning: string;
}

export interface JudgeOutput {
  expert_answer: string;
  [mode: string]: JudgeModeScore | string;
}

// ---------------------------------------------------------------------------
// Expert Judge — scores candidate answers from preformatted judge output
// ---------------------------------------------------------------------------

/**
 * Expert judge: parses preformatted judge output (produced by the caller per
 * the expert-judge skill) and aggregates it into a JudgeResult.
 *
 * No LLM call is made here. The caller is responsible for obtaining the
 * judgeOutput (e.g. via an LLM in the CLI package).
 */
export async function expertJudge(
  query: string,
  answers: Record<string, string>,
  expertChunks: ScoredChunk[],
  judgeOutput: JudgeOutput,
  opts?: { model?: string; provider?: "claude" | "gemini" },
): Promise<JudgeResult> {
  const expertAnswer =
    typeof judgeOutput.expert_answer === "string"
      ? judgeOutput.expert_answer
      : undefined;

  const scores: Record<string, JudgeScore> = {};
  for (const mode of Object.keys(answers)) {
    const raw = judgeOutput[mode];
    if (raw && typeof raw === "object") {
      const dims = [raw.correctness, raw.completeness, raw.groundedness];
      const overall = dims.reduce((s, v) => s + v, 0) / dims.length;
      scores[mode] = {
        correctness: raw.correctness,
        completeness: raw.completeness,
        groundedness: raw.groundedness,
        hallucination_count: raw.hallucination_count,
        overall: Math.round(overall * 10) / 10,
        reasoning: raw.reasoning,
      };
    } else {
      scores[mode] = {
        correctness: 5,
        completeness: 5,
        groundedness: 5,
        overall: 5,
        reasoning: "Judge output missing for this mode",
      };
    }
  }

  return {
    scores,
    expertAnswer,
    inputTokens: 0,
    outputTokens: 0,
    costUsd: 0,
    durationMs: 0,
    model: opts?.model ?? "unknown",
  };
}
