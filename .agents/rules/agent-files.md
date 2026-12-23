---
trigger: glob
description: "Source-of-truth conventions for AGENTS.md, CLAUDE.md, .agents/ and .claude/."
globs: "**/AGENTS.md, **/CLAUDE.md, **/.agents/**, **/.claude/**"
paths:
  - "AGENTS.md"
  - "CLAUDE.md"
  - ".agents/**"
  - ".claude/**"
---

# Agent files

- The sources are `AGENTS.md`, `.agents/rules/`, `.agents/skills/` and `.agents/agents/`. Edit only those.
- `.claude/rules`, `.claude/skills` and `.claude/agents` are directory symlinks into `.agents/`. Don't replace them
  with copies.
- `CLAUDE.md` imports `AGENTS.md` and holds only Claude-specific notes.
- These files are committed and will be public (`public-repo.md`). Private context (people, where the private spec
  lives, deployment facts) goes only in git-ignored `AGENTS.local.md`.
- Keep `.agents/` and `AGENTS.md` agent-agnostic. A skill's frontmatter is `name` and `description`. Claude-only
  settings go in `.claude/settings.json`.
- Every rule needs both headers: `trigger`, `description` and `globs` for Antigravity, and `paths` for Claude Code.
  Antigravity silently drops a rule with no `trigger`. Keep `globs` and `paths` on the same files. A rule that always
  applies uses `trigger: always_on`, with no `globs` or `paths`.
- Every line in `AGENTS.md` loads in every session. Tighten before you add.
- A rule says what to always or never do, with the shortest reason. A procedure is a skill. Design belongs in the spec,
  linked, not copied.
- The rule `paths:` globs were written before the crate existed. When the source layout lands or moves, update them
  so each rule still loads where it matters.
- When a skill, agent or rule is added or renamed, update the lists in `AGENTS.md`.
