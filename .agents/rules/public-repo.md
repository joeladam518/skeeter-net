---
trigger: always_on
description: "What must never be committed to this repo, which will be public."
---

# Public repo

This repo will be open source. Write every committed file as if it's already public. That covers code, comments,
tests, fixtures, docs, workflow files, agent files and commit messages.

## Never commit

- Personal names, emails, usernames or handles, beyond the license and the author fields the maintainer sets.
- Real domains, hostnames, IP addresses, ports tied to a real deployment, server paths, database or schema names,
  Unix users and groups from a real server, or descriptions of anyone's home network or devices.
- The names, paths, docs or code of other repos, private ones above all. Refer to "the issuing app" or "the web app",
  never a specific project.
- Real secrets, tokens, password hashes or keys. Test fixtures use throwaway values that are obviously fake, with a
  comment saying so.
- Anything from `AGENTS.local.md`, `CLAUDE.local.md` or a private spec, verbatim or paraphrased.

## Instead

- Placeholders: `example.com`, `broker.example.com`, `app_db`, `/etc/mosquitto/...`.
- Behavior from the spec is fine to implement and document. The deployment around it isn't: describe the option, not
  where one site sets it.
- A default value from the spec that names a real deployment gets flagged to the maintainer, not committed.
- When unsure whether something is private, leave it out and ask.

## Not covered

`docs/mvp/` is the maintainer's git-ignored study notes. These rules don't apply inside it. Anything copied from it
into a committed file must meet them.

Before finishing, run the `public-safety-reviewer` agent on the change.
