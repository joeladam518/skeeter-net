-- Integration test schema: docs/table-contract.md's columns plus extras the plugin must never read.
-- Every name is fake.
-- Every row's password is "test": the SHA-256 fixture from tests/fixtures/sha256_password.txt.
CREATE TABLE mosquitto_credentials (
    id BIGSERIAL PRIMARY KEY,
    label VARCHAR(255) NOT NULL,
    username VARCHAR(255) NOT NULL UNIQUE,
    password VARCHAR(255) NOT NULL,
    acl JSON NULL,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMP NULL,
    updated_at TIMESTAMP NULL
);

INSERT INTO mosquitto_credentials (label, username, password, acl, enabled) VALUES
    ('Bridge', 'bridge', '9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08',
     '[{"pattern": "to/home/#", "access": "read"}, {"pattern": "home/#", "access": "write"}]', TRUE),
    ('Switched off', 'off', '9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08', '[]', FALSE),
    ('No ACL', 'noacl', '9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08', NULL, TRUE),
    ('Bad ACL', 'badacl', '9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08', '[{"pattern": "#", "access": "admin"}]', TRUE);

-- The token secret: one row, always id 1. The value is a FAKE test secret (harness.rs FIRST_SECRET).
CREATE TABLE mosquitto_token_secrets (
    id SMALLINT NOT NULL PRIMARY KEY,
    secret VARCHAR(255) NOT NULL,
    created_at TIMESTAMP NULL,
    updated_at TIMESTAMP NULL
);
INSERT INTO mosquitto_token_secrets (id, secret) VALUES (1, 'fake-integration-secret-1');

CREATE ROLE mosquitto LOGIN;
GRANT CONNECT ON DATABASE app_db TO mosquitto;
GRANT USAGE ON SCHEMA public TO mosquitto;
GRANT SELECT (id, username, password, acl, enabled) ON mosquitto_credentials TO mosquitto;
GRANT SELECT (id, secret) ON mosquitto_token_secrets TO mosquitto;
