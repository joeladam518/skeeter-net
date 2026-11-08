@AGENTS.md

## Claude Code specifics

- `.claude/rules`, `.claude/skills` and `.claude/agents` are symlinks to the folders in `.agents/`. Edit the files
  under `.agents/`. Adding a file there needs no sync step.
- `CLAUDE.local.md` (git-ignored) imports `AGENTS.local.md`, so the private context loads on its own when present.
- `.claude/settings.local.json` is personal and git-ignored.
