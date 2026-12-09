---
name: "qonfig-config"
description: "Work with qonfig dotfile configs: parse, validate, plan, and apply link/clean/create/shell task files (YAML, JSON, JSONC) through the qonfig CLI or its MCP/A2A tools. Use when editing or checking a qonfig config, previewing what an apply would do, or diagnosing a blocked link step."
---

# Qonfig Config Lifecycle

Qonfig configs are lists of task objects keyed by directive
(`defaults`, `clean`, `create`, `link`, `shell`). The Rust
port exposes one lifecycle over them, identical across the
CLI and the MCP/A2A tools (`config_parse`, `config_validate`,
`config_plan`, `config_apply`):

1. **Parse** first — `qonfig parse -c FILE` reports the
   format and per-directive counts. YAML, JSON, and JSONC
   decode to one model; a file that parses in one format
   must parse identically in the others.
2. **Validate** — `qonfig validate -c FILE` returns
   `{valid, errors}` as data: unknown directives,
   duplicate link destinations, empty shell commands.
3. **Plan before apply, always** — `qonfig plan -c FILE -d BASE`
   is a pure dry run. Every link entry gets an action:
   create / already-linked / relink / replace / **blocked
   with a reason**. A plan with blocked steps is the
   diagnosis; fix the config (or the tree), never force
   past it blindly.
4. **Apply** — `qonfig apply -c FILE -d BASE` executes
   exactly the plan. It refuses *before mutating anything*
   if any step is blocked. **Shell entries are refused
   unless `--allow-shell` is passed** — treat that flag as
   running the config's own commands, because it is.

Semantics worth knowing: `defaults` replace per-directive
(never merge); a link value of `null` is an explicit skip;
link sources must live inside the base directory; `clean`
removes only broken symlinks whose targets resolve inside
the base.
