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

-- The control service allocates an instance. Only its native worker may
-- publish it or renew its lease. The room keeps its own production clocks.
CREATE TABLE IF NOT EXISTS wb_home (
    campaign text PRIMARY KEY DEFAULT ('wb-home-' || replace(gen_random_uuid()::text,'-',''))
        CHECK (campaign ~ '^wb-home-[0-9a-f]{32}$'),
    administrator uuid NOT NULL UNIQUE REFERENCES wb_player,
    generation bigint NOT NULL DEFAULT 0 CHECK (generation>=0),
    roster bigint NOT NULL DEFAULT 0,
    instance uuid UNIQUE,
    phase text NOT NULL DEFAULT 'idle'
        CHECK (phase IN ('idle','pending','starting','ready','active','grace','draining')),
    lease_until timestamptz,
    join_until timestamptz,
    CHECK ((phase='idle') = (instance IS NULL)),
    CHECK ((phase='idle') = (lease_until IS NULL))
);
CREATE TABLE IF NOT EXISTS wb_member (
    campaign text REFERENCES wb_home,
    player uuid REFERENCES wb_player,
    seat smallint NOT NULL CHECK (seat BETWEEN 1 AND 3),
    role text NOT NULL CHECK (role IN ('resident','visitor')),
    PRIMARY KEY (campaign,player),
    UNIQUE (campaign,seat)
);
ALTER TABLE wb_home ADD COLUMN IF NOT EXISTS dispatched boolean NOT NULL DEFAULT false;
ALTER TABLE wb_ticket ADD COLUMN IF NOT EXISTS home_generation bigint;
