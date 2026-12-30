# Postgres for the integration tests: names uid 100 `mosquitto`, so peer auth maps the broker's uid to that role.
FROM postgres:17
RUN useradd --uid 100 --no-create-home --shell /usr/sbin/nologin mosquitto
