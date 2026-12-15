CREATE TABLE workspaces (
    id BIGINT PRIMARY KEY,
    slug VARCHAR(64) NOT NULL UNIQUE,
    plan VARCHAR(32) NOT NULL
);

CREATE TABLE api_keys (
    id BIGINT PRIMARY KEY,
    workspace_id BIGINT NOT NULL REFERENCES workspaces(id),
    prefix VARCHAR(16) NOT NULL,
    expires_at TIMESTAMP
);

CREATE TABLE render_jobs (
    id BIGINT PRIMARY KEY,
    workspace_id BIGINT NOT NULL REFERENCES workspaces(id),
    api_key_id BIGINT REFERENCES api_keys(id),
    chart_type VARCHAR(32) NOT NULL,
    status VARCHAR(16) NOT NULL
);
