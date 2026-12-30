-- Integration test schema: docs/table-contract.md's columns plus extras the plugin must never read.
-- Every name and password is fake.
-- Every row's password is "test": the SHA-256 fixture from tests/fixtures/sha256_password.txt.
CREATE TABLE mosquitto_credentials (
    id BIGINT UNSIGNED AUTO_INCREMENT PRIMARY KEY,
    label VARCHAR(255) NOT NULL,
    username VARCHAR(255) NOT NULL UNIQUE,
    password VARCHAR(255) NOT NULL,
    acl JSON NULL,
    enabled TINYINT(1) NOT NULL DEFAULT 1,
    created_at TIMESTAMP NULL,
    updated_at TIMESTAMP NULL
);

INSERT INTO mosquitto_credentials (label, username, password, acl, enabled) VALUES
    ('Bridge', 'bridge', '9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08',
     '[{"pattern": "to/home/#", "access": "read"}, {"pattern": "home/#", "access": "write"}]', 1),
    ('Switched off', 'off', '9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08', '[]', 0),
    ('No ACL', 'noacl', '9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08', NULL, 1),
    ('Bad ACL', 'badacl', '9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08', '[{"pattern": "#", "access": "admin"}]', 1);

-- The token secret: one row, always id 1. The value is a FAKE test secret (harness.rs FIRST_SECRET).
CREATE TABLE mosquitto_token_secrets (
    id TINYINT UNSIGNED NOT NULL PRIMARY KEY,
    secret VARCHAR(255) NOT NULL,
    created_at TIMESTAMP NULL,
    updated_at TIMESTAMP NULL
);
INSERT INTO mosquitto_token_secrets (id, secret) VALUES (1, 'fake-integration-secret-1');

CREATE USER 'mqtt_plugin'@'localhost' IDENTIFIED BY 'fake-db-password';
GRANT SELECT (id, username, password, acl, enabled) ON app_db.mosquitto_credentials TO 'mqtt_plugin'@'localhost';
GRANT SELECT (id, secret) ON app_db.mosquitto_token_secrets TO 'mqtt_plugin'@'localhost';
