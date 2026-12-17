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
-- A grace reconnect keeps its epoch. The server incarnation also has to
-- match so a previous process cannot return after a different server ran.
ALTER TABLE orun_rooms ADD COLUMN IF NOT EXISTS publisher text;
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
    result text NOT NULL CHECK (result IN ('felled','stale','opened','closed','fitted','salvaged','need_timber')),
    PRIMARY KEY (campaign, actor, command_id)
);

-- Retain old receipts when the installation already has a v1 or v2 campaign.
DO $$ BEGIN
    IF EXISTS (SELECT FROM pg_constraint WHERE conrelid='orun_receipts'::regclass
          AND conname='orun_receipts_result_check'
          AND position('fitted' in pg_get_constraintdef(oid))=0) THEN
        ALTER TABLE orun_receipts DROP CONSTRAINT orun_receipts_result_check,
            ADD CONSTRAINT orun_receipts_result_check CHECK (result IN ('felled','stale','opened','closed','fitted','salvaged','need_timber'));
    END IF;
END $$;

-- Rates per irrigation round. No consumable stock is minted by moving the gate.
CREATE TABLE IF NOT EXISTS orun_water (
    campaign text PRIMARY KEY,
    revision bigint NOT NULL,
    diverted boolean NOT NULL,
    inflow integer NOT NULL CHECK (inflow >= 0),
    wash integer NOT NULL CHECK (wash >= 0),
    crops integer NOT NULL CHECK (crops >= 0),
    spill integer NOT NULL CHECK (spill >= 0),
    CHECK (inflow = wash + crops + spill),
    CHECK (diverted OR (crops = 0 AND spill = 0)),
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits
);

-- Only a fitted module has recoverable timber. Salvage consumes this row.
CREATE TABLE IF NOT EXISTS orun_plank (
    campaign text PRIMARY KEY,
    revision bigint NOT NULL,
    timber bigint NOT NULL CHECK (timber = 1),
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits
);
