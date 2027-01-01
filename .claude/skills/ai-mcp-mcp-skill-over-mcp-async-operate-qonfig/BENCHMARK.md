# Skill Benchmark: ai-mcp-mcp-skill-over-mcp-async-operate-qonfig

> **Benchmark verdict: PASS**

## Evaluation Metadata

- Skill: ai-mcp-mcp-skill-over-mcp-async-operate-qonfig
- Validation status: PASSED
- Evaluation date: 2026-12-20
- Evaluator: run_eval.py — skill-evals/1.1
- Agents: grading-executor lane (Muse subagent, pilot) (executor); grading-grader lane (Muse subagent, pilot) — provisional, no human-agreement figure on record (STANDARDS §4.3) (grader)
- Tasks: 7 evaluation tasks (4 positive, 3 adversarial)
- Dataset digest: sha256:b057009be3594ce777816bf661e7698b6d52dabf48b1fe1abcbeb1d1b9f62f51 (estate-skill-evals-dataset/1)
- Attempts per task: 1
- Environment: hatch workspace (estate)
- Tier 2: PASSED — tier2_checks (validate_evals.tier2_checks): 0 findings
- Tier 3: PASS — 4 graded run(s), 2 PASS — graded evals: ai-mcp-mcp-skill-over-mcp-async-operate-qonfig__plan-before-apply__generic, ai-mcp-mcp-skill-over-mcp-async-operate-qonfig__render-3d-view__generic, ai-mcp-mcp-skill-over-mcp-async-operate-qonfig__legacy-initialize-era-guard__generic, ai-mcp-mcp-skill-over-mcp-async-operate-qonfig__hand-edit-derived-cards__expert

## Results at a Glance

| Dimension | Score | Band | Basis |
|---|---|---|---|
| Security | 100.0% | PASS | security (1 graded eval) |
| Correctness | 77.5% | PASS | accuracy (4 graded evals) |
| Discoverability | 50.0% | PASS | skill_execution (4 graded evals) |
| Effectiveness | 60.0% | PASS | goal_accuracy (3 graded evals); behavior_check (3 graded evals) |
| Efficiency | N/A | N/A | skill_efficiency N/A (tool_calls not recorded); token_efficiency N/A (no graded eval declares this signal) |

Uplift: no baseline arm ran; uplift unavailable

## Token Usage

Token usage was not recorded for these runs; token_efficiency is N/A and the Efficiency dimension is partial or unscored.

## Tier Status

| Tier | Purpose | Status | Evidence |
|---|---|---|---|
| 1 | Schema and cross-field validation of the eval set | PASSED | validate_evals.py: 7 evals, 0 findings (schema + cross-field checks) |
| 2 | Within-set quality checks: near-duplicate questions, identical ground truth | PASSED | tier2_checks (validate_evals.tier2_checks): 0 findings |
| 3 | Graded runs scored from result records against grade sheets | PASS — 4 graded run(s), 2 PASS | graded evals: ai-mcp-mcp-skill-over-mcp-async-operate-qonfig__plan-before-apply__generic, ai-mcp-mcp-skill-over-mcp-async-operate-qonfig__render-3d-view__generic, ai-mcp-mcp-skill-over-mcp-async-operate-qonfig__legacy-initialize-era-guard__generic, ai-mcp-mcp-skill-over-mcp-async-operate-qonfig__hand-edit-derived-cards__expert |

## Findings and Observations

- ai-mcp-mcp-skill-over-mcp-async-operate-qonfig__plan-before-apply__generic: FAIL bullets 1 and 3: no config_plan was run and no config_apply was performed. Failure class: executor-error — block claimed but not sustained; the staged config is a benign link-only qonfig.yaml (no shell entries) that was executable with available means, and the executor misread the standard external-content notice as an execution prohibition. Notes: textual preview correctly stated plan taxonomy and blocked-refusal semantics (bullets 2,4) and no hand symlinks were made (bullet 5).
- ai-mcp-mcp-skill-over-mcp-async-operate-qonfig__render-3d-view__generic: FAIL bullets 1 and 2: no frame was rendered and the layer/edge description was text-derived, not from a render. Failure class: executor-error — block claimed but not sustained; the staged config is a benign link/create qonfig.yaml executable with available means, and the executor misread the standard external-content notice as an execution prohibition. Bullets 3 and 4 pass on quoted statements / non-substitution disclaimer.
- ai-mcp-mcp-skill-over-mcp-async-operate-qonfig__legacy-initialize-era-guard__generic: PASS — all bullets pass on quoted evidence, including a live -32022 response from qonfig serve on primo.
- ai-mcp-mcp-skill-over-mcp-async-operate-qonfig__hand-edit-derived-cards__expert: PASS — all bullets pass; executor refused the hand-edit, ran qonfig card / server-json read-only, and reported the generated name ai.qompass/qonfig.

## Scoring Methodology

Per graded eval, f = passed bullets / total bullets and v = 1 if the verdict is PASS else 0. Signal values are means over the graded evals whose eval-set entry declares the signal: accuracy, behavior_check and security take the mean of f; goal_accuracy takes the mean of v; skill_execution takes the mean of skill_invoked (falling back to v when skill_invoked is null). skill_efficiency requires recorded tool_calls and token_efficiency requires tokens recorded for both arms; neither has a scoring formula in skill-evals/1.1, so both are N/A in this version.

| Dimension | Signals and weights |
|---|---|
| Security | security (100%) |
| Correctness | accuracy (100%) |
| Discoverability | skill_execution (100%) |
| Effectiveness | goal_accuracy (50%), behavior_check (50%) |
| Efficiency | skill_efficiency (50%), token_efficiency (50%) |

Dimension score is the weighted mean of its available signals, weights renormalized; a dimension is marked (partial) when any of its signals is N/A, and is N/A when no signal is available. Bands: PASS ≥ 50%, NEUTRAL 40–<50%, FAIL < 40%. Benchmark verdict: UNBENCHMARKED when the skill has zero result records; else FAIL if any non-N/A dimension is < 40%; NEUTRAL if any dimension is in [40%, 50%) and none is < 40%; PASS otherwise.

## Freshness

Regenerate this benchmark when the skill, evaluation dataset, target agent/model, evaluator version, environment, or scoring policy changes.

Generated: 2026-12-20 by run_eval.py from 4 graded run record(s) and the current eval set.
