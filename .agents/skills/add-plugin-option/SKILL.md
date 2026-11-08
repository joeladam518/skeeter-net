---
name: add-plugin-option
description: Add, rename or change the default of a plugin_opt_* setting, keeping the parser, validation, tests and docs in step. Use for any change to the options the broker conf passes to the plugin.
---

# Add or change a plugin option

Options reach `mosquitto_plugin_init` as key/value pairs from `plugin_opt_<key> <value>` lines. Deployments already
have confs that set them, so a rename or a new required option breaks upgrades. Get the maintainer's agreement on the
name and default first.

## Steps

1. **Parse.** Add the key to the config parser with its type and default. A required option that's missing, or a value
   that doesn't parse, fails `init` with a log line naming the key. Unknown keys log a warning.
2. **Default.** A default must suit any deployment. Never default to a real domain, path or database name. If the spec
   gives one like that, make the option required or pick a neutral default, and ask the maintainer which.
3. **Reload.** Decide whether `MOSQ_EVT_RELOAD` re-reads it. The spec reloads only `db_password_file` and the secret
   check. Anything else needs a restart, so say so in the docs.
4. **Tests.** Unit-test the default, a valid value, an invalid value and, if required, its absence.
5. **Integration conf.** Add it to the integration test broker confs.
6. **Docs.** Update the option table and example conf in this repo, with placeholder values.
7. **Elsewhere.** Tell the maintainer that the spec's option table and any deployment confs need the same change.
   `AGENTS.local.md`, when present, says where they are. Don't edit them unless asked.

## Verify

`cargo test`, then the `container-build` skill. Run the `public-safety-reviewer` agent before finishing.
