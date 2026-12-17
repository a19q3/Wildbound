CREATE TABLE IF NOT EXISTS wb_player (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    network text NOT NULL,
    account_lock bytea NOT NULL,
    display_name text,
    name_key text UNIQUE,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (network,account_lock),
    CHECK ((name_key IS NULL) = (display_name IS NULL))
);
-- Unnamed keepers are shown by the first eight hexadecimal digits of their ID.
CREATE UNIQUE INDEX IF NOT EXISTS wb_player_keeper_label ON wb_player (left(id::text,8));
CREATE TABLE IF NOT EXISTS wb_request (
    id text PRIMARY KEY,
    issuer text NOT NULL,
    network text NOT NULL,
    callback text NOT NULL,
    state text NOT NULL,
    pkce text NOT NULL,
    address text,
    challenge text,
    expires timestamptz NOT NULL,
    consumed_at timestamptz
);
CREATE TABLE IF NOT EXISTS wb_code (
    digest bytea PRIMARY KEY,
    request text UNIQUE REFERENCES wb_request(id),
    naming_digest bytea UNIQUE,
    player uuid NOT NULL REFERENCES wb_player,
    expires timestamptz NOT NULL
);
CREATE TABLE IF NOT EXISTS wb_session (
    digest bytea PRIMARY KEY,
    player uuid NOT NULL REFERENCES wb_player,
    issuer text NOT NULL,
    audience text NOT NULL,
    expires timestamptz NOT NULL,
    revoked_at timestamptz
);
CREATE TABLE IF NOT EXISTS wb_ticket (
    digest bytea PRIMARY KEY,
    session bytea NOT NULL REFERENCES wb_session,
    server uuid NOT NULL,
    campaign text NOT NULL,
    expires timestamptz NOT NULL
);
CREATE INDEX IF NOT EXISTS wb_request_expiry ON wb_request(expires);
CREATE INDEX IF NOT EXISTS wb_ticket_expiry ON wb_ticket(expires);
