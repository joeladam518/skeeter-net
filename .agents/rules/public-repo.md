---
trigger: always_on
description: "What must never be committed to this public repo."
---

# Public repo

Write every committed file as if it's already public. That covers code, comments, tests, fixtures, docs, workflow files,
agent files and commit messages. Git history goes public too, so a later commit doesn't take anything back.

## Never commit

- Personal names, emails, usernames or handles, beyond the license, the author fields and the repo's own URL.
- Real domains, hostnames, IP addresses, ports tied to a real deployment, server paths, database or schema names,
  Unix users and groups from a real server, or descriptions of anyone's home network or devices.
- The names, paths, docs or code of private repos. Say "the issuing app" or "the web app", never a specific project.
- Real secrets, tokens, password hashes or keys. Test fixtures use throwaway values that are obviously fake, with a
  comment saying so.
- Anything from `AGENTS.local.md` or `CLAUDE.local.md`, verbatim or paraphrased.

## Instead

- Use placeholders: `example.com`, `broker.example.com`, `app_db`, `/etc/mosquitto/...`.
- Document an option, not where one site sets it. A default must suit any deployment.
- When unsure whether something is private, leave it out and ask.

Before finishing, run the `public-safety-reviewer` agent on the change.
