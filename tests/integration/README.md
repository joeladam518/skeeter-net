# Integration test stack

`compose.yaml` starts MariaDB, MySQL, PostgreSQL and six Mosquitto brokers that load the built plugin.

Every name, password, hash and secret here is a **fake, throwaway test value**. None is used anywhere real.

| File | What it is |
|---|---|
| `db_password` | The plugin's database password, `fake-db-password` |
| `passwd` | A `password_file` for the `-defer` brokers, made with `mosquitto_passwd`. Logins: `legacy` / `legacy-pw`, `off` / `test`, `bridge` / `passwd-pw` |
| `seed/*.sql` | The tables and test rows. Every row's password is `test` |
