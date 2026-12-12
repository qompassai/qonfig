# Capability doc — qonfig

- **Server:** qonfig 0.2.0 (`ai.qompass/qonfig`)
- **Implementation:** rmcp
- **Protocol era:** 2026-07-28
- **Transport:** stdio
- **Surface of record:**
  - The installed server at `/opt/qonfig/bin/qonfig` (invocation: `qonfig serve`)
  - This repo's source at `origin/main` (`e8ce32d`, the merge that landed the Rust rewrite + MCP Apps surface on main 2026-12-11)
  - The installed specs at `/opt/qonfig/specs/` (see the divergence note in §6, gap 5: their generated-from stamp predates the installed binary's Apps surface)
- **Evidence rule:** every claim below traces to a live probe of the installed server (2026-12-11) or to source in this tree — file named where it matters.
- **Probe discipline:** the probe was list/discover only — `server/discover`, `tools/list`, `resources/list`, `prompts/list`, `resources/templates/list`. No tool was called; `config_apply` in particular was never invoked against any real config.
- **Scope:** this doc is descriptive and prescriptive only; it changes no code.

---

## Format spec — the fixed section set for every fleet capability doc

- Every fleet MCP server carries one capability doc in its repo's docs, following this exact section set, in this order:
  - **0. Header**
    - Server name, version, registry name, implementation, protocol era, transport
    - The surface of record (installed binary / card / specs) and the date of the probe the doc rests on
    - Example:
    ```markdown
    # Capability doc — qonfig

    - **Server:** qonfig 0.2.0 (`ai.qompass/qonfig`)
    - **Implementation:** rmcp
    - **Protocol era:** 2026-07-28
    - **Transport:** stdio
    - **Surface of record:** the installed server at `/opt/qonfig/bin/qonfig` (probe date 2026-12-11)
    ```
  - **1. Instructions**
    - The server's `instructions` string, drafted to the surveyed pattern (see the fleet instructions survey)
    - First line ≤ 250 chars carrying the key rule (some clients show only the first 250 chars of a deferred server's first line)
    - Call rules paired with skip rules
    - Failure behaviour stated
    - Total ≤ 2,048 chars (the known client truncation ceiling)
    - The doc prints the string verbatim and its two counts
    - Example (excerpt — the string as entered, first and last lines shown):
    ```json
    "instructions": "Plan before you apply: config_plan is a dry run that mutates nothing — never call config_apply on a config you have not just planned, and never pass allow_shell=true unless the user explicitly wants the config's shell entries run.\n…\nDomain failures return isError text carrying a stable QFG-* code as JSON. Read a refusal by its code and stop — a blocked-plan or shell refusal is the gate working, not an error to route around; fix the config, re-plan, and only then re-apply."
    ```
  - **2. Capability declarations**
    - Field by field, alphabetical (completions, experimental, extensions, logging, prompts, resources, tools)
    - Current declaration (from a live discover/probe or the code)
    - Recommended declaration
    - The behaviour that backs it — or why it stays undeclared
    - No recommended declaration without the behaviour that backs it
    - Example (one field, entered as qonfig enters it):
    ```json
    "resources": {}
    ```
    - Example (the field's doc entry):
    ```markdown
    - **Current:** declared `{}`
    - **Recommended:** keep `{}`
    - **Why:** `list_resources` returns exactly one resource (the plan-view App) and `read_resource` renders it from a fresh plan at read time; no `subscribe` (no update notifications exist) and no `listChanged` (the list is static per build).
    ```
  - **3. Per-tool annotations**
    - A table over *every* tool from a live `tools/list`
    - The four hints (readOnly, destructive, idempotent, openWorld)
    - Current value (or "unset → spec default") and recommended value
    - Each justified by what the tool does in code
    - The meaning of each hint, with its spec citation
    - Example (one tool's row, and the profile it comes from):
    ```markdown
    | config_plan | T | F | T | F | Deterministic dry run against a base directory; stats destinations, mutates nothing. |
    ```
    ```json
    "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
    ```
  - **4. Completions candidates**
    - Which prompt arguments / resource-template variables should complete, and from which server-held set
    - If no surface exists where completions apply, the doc says so plainly, with the evidence
    - Example (the exchange a candidate would serve):
    ```json
    → { "method": "completion/complete",
        "params": {
          "ref": { "type": "ref/prompt", "name": "plan" },
          "argument": { "name": "format", "value": "jso" } } }

    ← { "result": { "completion": {
          "values": ["json", "jsonc"],
          "total": 2, "hasMore": false } } }
    ```
    - Example (the no-surface verdict, as qonfig's doc states it):
    ```markdown
    - **Verdict: none.** Live probes return `-32601` for `prompts/list` and `resources/templates/list`, and the single resource is a fixed URI with no template variables — there is no argument surface a `completion/complete` handler could serve.
    ```
  - **5. Structured-output candidates**
    - Which tools should declare `outputSchema` and return `structuredContent` (schema shape sketched for the top candidates)
    - Which stay text, and why
    - Example (one candidate's declaration):
    ```json
    "outputSchema": { "type": "object", "properties": { "base_dir": { "type": "string" }, "blocked": { "type": "integer" } }, "required": ["base_dir", "blocked"] }
    ```
  - **6. Gaps summary**
    - The delta between current and recommended, ordered by value
    - The implementation backlog this doc creates
    - Example (one gap entry):
    ```markdown
    - **1. No annotations on any tool.**
      - Live `tools/list` carries no `annotations` on any of the 6 tools, so spec defaults describe the pure reads as destructive open-world writes.
      - Fix: set the §3 profiles per tool in `tool_definitions` (`src/mcp/server.rs` / `src/dispatch.rs`).
    ```

---

## 1. Instructions

- **Current state: present, but shaped wrong for deferred clients.**
  - A live `server/discover` against the installed server returns an `instructions` string of **710 chars on a single line**.
  - In source it is the `INSTRUCTIONS` constant in `src/mcp/server.rs`, set by `get_info`.
  - The content is accurate — tool list, planning-mutates-nothing, apply's blocked-refusal, the `allow_shell=true` gate, the XDG note.
  - The defect is shape: because the whole string is one line, the "first line" is 710 chars, and the first-250 window a deferred client shows ends mid-description ("…builds a deterministic dry-run plan against a base") — before either safety rule (blocked-refusal, shell gate) appears.
- **Recommended string (DRAFT ONLY — not entered anywhere):**
- **Counts:** 1,576 chars total; first line 230 chars.
- **Cite:** [MCP schema — `instructions` on the discover/initialize result](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter:**

```json
"instructions": "Plan before you apply: config_plan is a dry run that mutates nothing — never call config_apply on a config you have not just planned, and never pass allow_shell=true unless the user explicitly wants the config's shell entries run.\nQonfig is the dotfile manager. It parses qonfig configs (YAML, JSON, JSONC) of link / clean / create / shell tasks into one model, validates them, plans them deterministically against a base directory, and applies the plan.\nStart with config_parse for a config's shape and config_validate for its errors; both are pure reads, as are config_plan and scene3d. Pass exactly one of path or text (+ format); with neither, the discovered default config is used. config_plan and config_apply require base_dir.\nconfig_apply refuses before mutating when any link step is blocked (QFG-APPLY), replaces and relinks destinations the plan disclosed, removes broken links a clean lists, and runs shell entries only with allow_shell=true. A repeat apply converges: already-linked steps skip.\nUse selftest as the positive control when the surface itself is in doubt; it works only in a throwaway temp dir. Use scene3d only when the user wants the config drawn as a 3D graph.\nIf the task is not about a qonfig dotfile config, do not call qonfig at all.\nDomain failures return isError text carrying a stable QFG-* code as JSON ({\"error\": {\"code\", \"message\"}}); argument failures return -32602. Read a refusal by its code and stop — a blocked-plan or shell refusal is the gate working, not an error to route around; fix the config, re-plan, and only then re-apply."
```

- **Drafting notes** — what the redraft changes, each forced by the live surface or by source:
  - The key rule moves into the first line (230 chars): plan-before-apply plus the `allow_shell` gate — the two rules a caller must not miss.
  - The failure taxonomy is stated from `src/mcp/server.rs`'s header and `call_tool`: params failures are protocol `-32602`; domain failures are `isError` text carrying the stable `QFG-*` code as compact JSON.
  - The convergence claim is from `src/dispatch.rs` + `src/apply.rs`: apply rebuilds the plan per call, and `AlreadyLinked` steps skip — so a repeat apply is a no-op for links, while shell entries (if enabled) would run again.
  - The current string's XDG sentence is dropped: it describes qonfig's own state, not a caller rule, and the budget is better spent on the call/skip pairs.

## 2. Capability declarations

- **Source:** the live `server/discover` result (installed server, 2026-12-11).
- **Current declarations, as returned:**

```json
"capabilities": {
  "extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } },
  "resources": {},
  "tools": {}
}
```

- **Net:**
  - The declared set is honest and backed in code (`get_info` in `src/mcp/server.rs`: `enable_tools()` + `enable_resources()` + the Apps extension from `src/mcp/app.rs`).
  - No capability-class change is recommended; the gaps are in annotations (§3), instructions shape (§1), and structured output (§5).

### completions

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - No surface exists for completions to attach to: live `prompts/list` returns `-32601` (method not found) and `resources/templates/list` returns `-32601` (see §4).
  - Declaring it would promise a handler with nothing to complete.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (only if a surface existed — qonfig enters nothing):

```json
"completions": {}
```

### experimental

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server offers no experimental, non-standard capability.
  - Everything it does is in the era's core surface or the one declared extension.
- **Cite:** [MCP schema — `experimental` capability map](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter** (qonfig enters nothing):

```json
"experimental": {}
```

### extensions

- **Current:** `io.modelcontextprotocol/ui` with `mimeTypes: ["text/html;profile=mcp-app"]`
- **Recommended:** keep, unchanged
- **Why:**
  - Backed in code: `src/mcp/app.rs` serves the config plan view as the `ui://qonfig/config-plan` resource, self-contained HTML with a CSP allowing no external origins.
  - `config_plan`'s tool definition carries the `_meta.ui.resourceUri` link (set in `tool_definitions`, `src/mcp/server.rs`).
  - Verified live: the extension is in the discover result, the resource is in `resources/list`, and the link is on the tool in `tools/list`.
- **Cite:** [MCP — Extensions overview](https://modelcontextprotocol.io/extensions/overview)
- **What you enter:**

```json
"extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } }
```

### logging

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server emits no `notifications/message`; service errors go to stderr (`src/mcp/mod.rs`).
  - Logging is also deprecated in the 2026-07-28 era.
  - Nothing to declare.
- **Cite:** [MCP — Logging](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/logging)
- **What you enter** (qonfig enters nothing):

```json
"logging": {}
```

### prompts

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server defines no prompts; live `prompts/list` returns `-32601` (the handler implements no prompt surface — see §6, gap 4 for the empty-list nit).
  - Its guidance to callers belongs in `instructions` (§1), not in prompt templates it does not have.
- **Cite:** [MCP — Prompts](https://modelcontextprotocol.io/specification/2026-07-28/server/prompts)
- **What you enter** (qonfig enters nothing):

```json
"prompts": { "listChanged": false }
```

### resources

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: `list_resources` returns exactly one resource (the plan-view App, `ui://qonfig/config-plan`) and `read_resource` renders it from a fresh `config_plan` dispatch over the discovered default config at read time; any other URI is a typed `-32602` refusal (`src/mcp/server.rs`).
  - A resource read never applies and never runs shell entries (the render bound stated in `src/mcp/app.rs`).
  - No `subscribe` — no resource-update notifications exist.
  - No `listChanged` — the list is one static entry per build; both flags correctly absent.
- **Cite:** [MCP — Resources](https://modelcontextprotocol.io/specification/2026-07-28/server/resources)
- **What you enter:**

```json
"resources": {}
```

### tools

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: 6 tools served from the one catalogue in `dispatch::tool_definitions()` (`src/dispatch.rs`), which the MCP face and the card generator both read.
  - No `listChanged` — the tool list cannot change within a build, so the flag's absence is accurate.
- **Cite:** [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter:**

```json
"tools": {}
```

## 3. Per-tool annotations

- **Source:** live `tools/list` against the installed server — **6 tools**, and **none carries an `annotations` object at all**.
- **In source:** `tool_definitions()` in `src/mcp/server.rs` builds each `Tool::default()` and sets only name, description, input schema, and (for `config_plan`) the `_meta.ui` link; `src/dispatch.rs`'s catalogue tuples carry no annotation data. Nothing is set anywhere in the tree.
- **Defaults:** because everything is unset, the spec defaults apply to every tool — and they invert reality for five of the six (see the table).
- **Cite:** [MCP — Tools (annotations)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter — the read profile** (config_parse, config_validate, config_plan, scene3d):

```json
"annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
```

- **What you enter — the apply profile** (config_apply):

```json
"annotations": { "readOnlyHint": false, "destructiveHint": true, "idempotentHint": false, "openWorldHint": false }
```

- **What you enter — the selftest profile** (selftest):

```json
"annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
```

- **What each hint means** (spec wording, [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)):
  - **`readOnlyHint`** — if true, the tool does not modify its environment.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`destructiveHint`** — if true, the tool may perform destructive updates to its environment; if false, the tool performs only additive updates.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`idempotentHint`** — if true, calling the tool repeatedly with the same arguments will have no additional effect on its environment.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`openWorldHint`** — if true, the tool may interact with an "open world" of external entities; if false, the tool's domain of interaction is closed.
    - The schema's own example: the world of a web search tool is open, whereas that of a memory tool is not.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **Standing caveat (the schema's own note):** all annotation properties are *hints* — they are not guaranteed to faithfully describe tool behaviour, and clients should never make tool-use decisions based on annotations received from untrusted servers.
    - Cite: [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

### All six tools

- **Verdict:** every row needs annotations set; the current state is "unset" for all 24 hint values.
- **Reading the table:** "current" is the value a client must assume today (the spec default, since nothing is declared); the arrow gives the recommended declared value.

| Tool | readOnly | destructive | idempotent | openWorld | Justification (from source) |
|---|---|---|---|---|---|
| config_parse | F → **T** | T → **F** | F → **T** | T → **F** | Pure read: parses `path`/`text` (or the discovered default config) and reports `{format, tasks, counts}` (`src/dispatch.rs`). Modifies nothing. |
| config_validate | F → **T** | T → **F** | F → **T** | T → **F** | Pure read: validation failures return as data (`{valid: false, errors}`), not as mutations or even as tool errors. |
| config_plan | F → **T** | T → **F** | F → **T** | T → **F** | Deterministic dry run: `plan::build_plan` stats destinations and computes per-entry actions; the description's "Mutates nothing" is exact in code. Also carries the `_meta.ui` link (not an annotation concern). |
| config_apply | F (keep) | T (keep, now declared) | F (keep) | T → **F** | The one genuine write, and genuinely destructive per `src/apply.rs`: `Replace` removes the destination file or directory tree (`remove_any`), `Relink` removes the old file, `CleanDir` deletes broken links, and with `allow_shell=true` it executes the config's shell entries. Blocked plans refuse before mutating (QFG-APPLY). Idempotent stays F: although a repeat apply's links converge (`AlreadyLinked` skips), enabled shell entries run again on every call, so "no additional effect" does not hold in general. |
| scene3d | F → **T** | T → **F** | F → **T** | T → **F** | Pure read: builds the scene graph in memory and renders ANSI text; writes nothing. |
| selftest | F (keep) | T → **F** | F → **T** | T → **F** | Not read-only: it writes twin configs, plans, and *applies* inside a throwaway temp dir, then removes the tree (`selftest_run`, `src/dispatch.rs`). But its domain is that temp dir only — nothing outside it is created, overwritten, or deleted, so destructive F is exact; a repeat run produces the same verdict with no residual effect, so idempotent T. |

- **openWorld F is correct for all six:** qonfig interacts only with the caller's own filesystem — the config named by the caller and the destinations that config declares — never with an external or open set of entities. Even `config_apply`'s shell execution runs commands the user's own config names, inside that closed domain.
- **The risk the defaults create today:** a client applying the spec's defaults sees `config_parse` and `config_apply` as the same class of thing (non-read-only, destructive, open-world) — the safest tool and the most dangerous tool on the surface are indistinguishable, and the four pure reads are presented as destructive writes.

## 4. Completions candidates

- **Verdict: none — plainly, with the evidence.**
- **Why:**
  - Completions attach to prompt arguments and resource-template variables.
  - Live probes of the installed server return `-32601` (method not found) for both `prompts/list` and `resources/templates/list`.
  - The single resource is a fixed URI (`ui://qonfig/config-plan`) with no template variables.
  - There is no argument surface a `completion/complete` handler could serve, so the `completions` capability stays undeclared (§2).
- **The near-miss worth recording:**
  - The `format` argument on five tools is chosen from a small server-held set (`yaml` / `json` / `jsonc`, `Format::from_name` in `src/parse.rs`), which *looks* like a completions candidate.
  - But completions do not apply to tool arguments — only to prompt arguments and resource-template variables.
  - If qonfig ever grows prompts (e.g. a "plan" prompt taking a format argument), that argument becomes the first real candidate, completing from the format set.
  - Until then: nothing to build.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (the exchange shape, for when a surface exists — qonfig serves none today):

```json
→ { "method": "completion/complete",
    "params": {
      "ref": { "type": "ref/prompt", "name": "plan" },
      "argument": { "name": "format", "value": "jso" } } }

← { "result": { "completion": {
      "values": ["json", "jsonc"],
      "total": 2, "hasMore": false } } }
```

## 5. Structured-output candidates

- **The finding:**
  - **No tool returns `structuredContent`, and none declares an `outputSchema`.**
  - In source, `call_tool` (`src/mcp/server.rs`) wraps every success as a single text block: the payload `Value` pretty-printed. The payloads themselves are already stable, self-describing JSON built in `src/dispatch.rs` — the shape discipline exists; only the declaration and the structured channel are missing.
  - Failures stay `isError` results carrying the `QFG-*` code as compact JSON text, or protocol `-32602` for params failures — by design, and correctly so.
- **Evidence note:** no tool call was made during this doc's probe (list/discover only, per the apply-face caution), so the no-`structuredContent` claim rests on the `call_tool` source above, and the no-`outputSchema` claim is verified live in `tools/list`.
- **Recommendation:** return `structuredContent` alongside the text and declare `outputSchema` — the payload is already a `Value`; the change is in the wrapper, not the domain code.
- **Cite:** [MCP — Tools (`outputSchema` / `structuredContent`)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

- **Candidate 1 — config_plan** (the plan surface every apply decision rests on; also the Apps view's data)
  - Shape from the dispatch return in `src/dispatch.rs` (step internals to be pinned from `plan::PlanStep` at implementation time).
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "base_dir": { "type": "string" }, "steps": { "type": "array", "items": { "type": "object" } }, "blocked": { "type": "integer" } }, "required": ["base_dir", "steps", "blocked"] }
```

- **Candidate 2 — config_validate** (the `{valid, errors}` contract is already the tool's documented promise)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "valid": { "type": "boolean" }, "format": { "type": "string" }, "tasks": { "type": "integer" }, "errors": { "type": "array", "items": { "type": "object", "properties": { "code": { "type": "string" }, "message": { "type": "string" } } } } }, "required": ["valid", "errors"] }
```

- **Candidate 3 — config_parse** (the shape report every caller reads first)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "format": { "type": "string" }, "tasks": { "type": "integer" }, "counts": { "type": "object" } }, "required": ["format", "tasks", "counts"] }
```

- **Candidate 4 — config_apply** (the receipt: what was actually mutated, and what was refused)
  - Shape is the serialized `ApplyReport` (`src/apply.rs`).
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "applied": { "type": "array", "items": { "type": "string" } }, "shell_refused": { "type": "integer" }, "shell_ran": { "type": "integer" } }, "required": ["applied", "shell_refused", "shell_ran"] }
```

- **Candidate 5 — selftest** (the positive control's verdict is pure data)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "ok": { "type": "boolean" }, "checks": { "type": "object", "properties": { "twin_formats_identical": { "type": "boolean" }, "plan_unblocked": { "type": "boolean" }, "link_created": { "type": "boolean" }, "shell_refused_by_default": { "type": "boolean" } } }, "applied": { "type": "array", "items": { "type": "string" } } }, "required": ["ok", "checks"] }
```

- **What stays text: scene3d's frame, and error results.**
  - `scene3d`'s payload is dominated by `frame` — a 24-bit-colour ANSI rendering meant for a terminal, not for machine consumption. Its counts (`nodes`, `edges`, `cols`, `rows`) could ride a schema at low value; the frame itself gains nothing from one.
  - A refusal is a sentence with a code (`QFG-APPLY`, `QFG-ARG`, …). The compact-JSON error text already carries the machine-readable code; forcing a schema onto it spends the schema budget where no client needs machine shape, and params failures already travel as protocol errors.

## 6. Gaps summary — the backlog this doc creates, ordered by value

- **1. No annotations on any of the 6 tools.**
  - Live `tools/list` carries no `annotations` anywhere, so the spec defaults (readOnly F, destructive T, idempotent F, openWorld T) describe four pure reads and a temp-dir selftest as destructive open-world writes — and leave `config_apply`, the one tool that deletes directory trees and can execute shell entries, indistinguishable from `config_parse`.
  - A client making auto-approve or warning decisions from hints + defaults gets exactly the wrong picture, in both directions.
  - Fix: set the three profiles in §3 per tool. The catalogue lives in `src/dispatch.rs` and the `Tool` objects are built in `src/mcp/server.rs` — annotations need a home in one of the two.
- **2. `instructions` is one 710-char line; the safety rules sit outside the first-250 window.**
  - The string exists and its content is right, but a deferred client showing the first 250 chars shows a description, not a rule — the blocked-plan refusal and the `allow_shell` gate never appear.
  - Fix: replace the `INSTRUCTIONS` constant in `src/mcp/server.rs` with the §1 draft (1,576 chars; first line 230, carrying plan-before-apply and the shell gate). Draft only in this doc.
- **3. `outputSchema` on 0 of 6 tools and no `structuredContent` anywhere, over payloads that are already stable JSON.**
  - Every success payload is a structured `Value` in `src/dispatch.rs`, serialized into a text block by the one `call_tool` wrapper — clients must re-parse text to consume data the server already holds as data. The plan surface (candidate 1) matters most: it is the artefact an apply decision is made from, and it already feeds the Apps view.
  - Fix: emit `structuredContent` in the wrapper and declare the §5 schemas, plan / validate / parse first.
- **4. `prompts/list` and `resources/templates/list` answer `-32601` instead of empty lists.**
  - The capabilities are honestly undeclared, so this is a nit, not a lie — but fleet peers answer these probes with empty lists, and a client (or a census tool) probing qonfig records a method error where "none" is the true answer.
  - Fix: implement the two list handlers returning empty lists, or confirm the era's intended behaviour for undeclared surfaces and record it. Lowest value; do last.
- **5. DIVERGENCE — the installed specs' source stamp predates the installed binary's surface.**
  - `/opt/qonfig/specs/server.json` and `agent-card.json` state generated-from sourceCommit `c1b2cad` (gunsmith 0.6.0, 2026-12-11). That tree has no `src/mcp/app.rs` — the Apps surface landed in `675d114` and merged to main at `e8ce32d`. The installed binary serves the Apps extension, the `ui://qonfig/config-plan` resource, and the `config_plan` UI link live, so it was built from `675d114` or later; the specs describe its tool list correctly (6 tools, verified live) but stamp the wrong commit.
  - Fix: regenerate the specs/cards from the installed build's true commit (a gunsmith act, on its own commission) — until then, any consumer trusting the stamp will look for the Apps surface in a tree that does not contain it.
- **Everything else probed needs no work:**
  - The capability declarations (tools, resources, the UI extension)
  - The absence of completions, prompts, logging, and experimental
  - The failure taxonomy (`-32602` for params, `QFG-*` `isError` text for domain failures)
