-- Separate database from native character saves. Never mint native inventory.
CREATE TABLE IF NOT EXISTS orun_rooms (
    campaign text PRIMARY KEY,
    district text NOT NULL,
    package bytea NOT NULL,
    host text NOT NULL,
    epoch bigint NOT NULL DEFAULT 0,
    revision bigint NOT NULL DEFAULT 0,
    state text NOT NULL DEFAULT 'suspended' CHECK (state IN ('active','grace','suspended')),
    last_tick bigint NOT NULL DEFAULT 0,
    heartbeat timestamptz,
    grace_end timestamptz,
    suspended_at timestamptz
);
CREATE TABLE IF NOT EXISTS orun_edits (
    campaign text REFERENCES orun_rooms,
    revision bigint NOT NULL,
    resource text NOT NULL,
    actor text NOT NULL,
    command_id text NOT NULL,
    epoch bigint NOT NULL,
    PRIMARY KEY (campaign, revision),
    UNIQUE (campaign, actor, command_id)
);
CREATE TABLE IF NOT EXISTS orun_chunks (
    campaign text NOT NULL,
    x integer NOT NULL,
    y integer NOT NULL,
    revision bigint NOT NULL,
    PRIMARY KEY (campaign,x,y),
    FOREIGN KEY (campaign, revision) REFERENCES orun_edits
);
CREATE TABLE IF NOT EXISTS orun_stock (
    campaign text REFERENCES orun_rooms,
    item text NOT NULL,
    quantity bigint NOT NULL CHECK (quantity >= 0),
    PRIMARY KEY (campaign, item)
);
CREATE TABLE IF NOT EXISTS orun_receipts (
    campaign text REFERENCES orun_rooms,
    actor text NOT NULL,
    command_id text NOT NULL,
    digest bytea NOT NULL,
    revision bigint NOT NULL,
    result text NOT NULL CHECK (result IN ('felled','stale')),
    PRIMARY KEY (campaign, actor, command_id)
);
