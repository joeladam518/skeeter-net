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
   that doesn't parse, fails `init` with a log line naming the key. An unknown or repeated key fails too.
2. **Default.** A default must suit any deployment. Never default to a real domain, path or database name. If there's
   no neutral default, make the option required.
3. **Reload.** Decide whether `MOSQ_EVT_RELOAD` re-reads it. Today only the contents of `db_password_file` and the
   secret are. The broker passes no options on a reload, so anything else needs a restart.
4. **Tests.** Unit-test the default, a valid value, an invalid value and, if required, its absence.
5. **Integration conf.** Add it to the integration test broker confs.
6. **Docs.** Update the tables in `docs/configuration.md` and add a `CHANGELOG.md` entry, with placeholder values.
7. **Elsewhere.** Tell the maintainer that deployment confs may need the same change.
   `AGENTS.local.md`, when present, says where they are. Don't edit them unless asked.

## Verify

`cargo test`, then the `container-build` skill. Run the `public-safety-reviewer` agent before finishing.
