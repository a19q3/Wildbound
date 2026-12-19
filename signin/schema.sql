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
    expires timestamptz NOT NULL,
    home_generation bigint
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
    CHECK ((phase='idle') = (lease_until IS NULL)),
    dispatched boolean NOT NULL DEFAULT false,
    settling boolean NOT NULL DEFAULT false,
    family_digest bytea,
    resident_seq bigint NOT NULL DEFAULT 0,
    resident_ready bigint NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS wb_member (
    campaign text REFERENCES wb_home,
    player uuid REFERENCES wb_player,
    seat smallint NOT NULL CHECK (seat BETWEEN 1 AND 3),
    role text NOT NULL CHECK (role IN ('resident','visitor')),
    PRIMARY KEY (campaign,player),
    UNIQUE (campaign,seat)
);

-- Operators register dedicated backing worlds. A player session cannot
-- publish a directory entry or select the world administrator.
CREATE TABLE IF NOT EXISTS wb_world (
    campaign text PRIMARY KEY REFERENCES wb_home,
    issuer text NOT NULL,
    title text NOT NULL CHECK (length(btrim(title)) BETWEEN 1 AND 48),
    endpoint text NOT NULL CHECK (length(endpoint) BETWEEN 1 AND 255),
    listed boolean NOT NULL DEFAULT true,
    UNIQUE(issuer,title)
);
-- A first visit appends a resident. Only a permission change invalidates
-- the writer's roster. The listener acknowledges the prefix it can admit.
CREATE TABLE IF NOT EXISTS wb_world_resident (
    campaign text REFERENCES wb_world,
    player uuid REFERENCES wb_player,
    arrived_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(campaign,player),
    enrollment bigint NOT NULL DEFAULT 0
);

-- Optional public earthworks. Ordinary enrollment grants no edit rights
-- outside the operator's advertised work volume.
-- A singleton text range gives GiST exact world equality without an extension.
-- The two other ranges reserve the entire footprint, including during moves.
DO $$ BEGIN
    CREATE TYPE wb_world_range AS RANGE (subtype = text, collation = "C");
EXCEPTION WHEN duplicate_object THEN NULL;
END $$;
CREATE TABLE IF NOT EXISTS wb_workshop (
    campaign text NOT NULL REFERENCES wb_world ON DELETE CASCADE,
    east integer NOT NULL CHECK (east BETWEEN -160 AND 1887),
    south integer NOT NULL CHECK (south BETWEEN -1376 AND 671),
    level integer NOT NULL CHECK (level BETWEEN -1164 AND 3955),
    timber boolean NOT NULL DEFAULT false,
    grant_id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    PRIMARY KEY (campaign,east,south,level),
    EXCLUDE USING gist (
        wb_world_range(campaign,campaign,'[]') WITH &&,
        int4range(east-5,east+5,'[]') WITH &&,
        int4range(south-5,south+5,'[]') WITH &&
    )
);
-- Old offers must not become valid again after a withdrawal and regrant.
CREATE OR REPLACE FUNCTION wb_refresh_workshop_grant() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    NEW.grant_id := gen_random_uuid();
    RETURN NEW;
END $$;
CREATE OR REPLACE TRIGGER wb_refresh_workshop_grant BEFORE UPDATE ON wb_workshop
    FOR EACH ROW EXECUTE FUNCTION wb_refresh_workshop_grant();
CREATE TABLE IF NOT EXISTS wb_origin (
    asset uuid PRIMARY KEY,
    kind text NOT NULL CHECK(kind IN ('day','mist','egg','young','builder','ledge','wing','temper')),
    species text NOT NULL,
    issuer text NOT NULL REFERENCES wb_home,
    event text NOT NULL,
    rules integer NOT NULL CHECK(rules>0),
    lineage jsonb NOT NULL,
    commitment bytea NOT NULL CHECK(octet_length(commitment)=32),
    spore bytea UNIQUE,
    UNIQUE(issuer,event)
);
-- A single row owns all purposes. World eviction never frees an assignment.
-- An optional service can reserve deposited individuals. A held assignment
-- cannot enter a world, transit or another purpose.
CREATE TABLE IF NOT EXISTS wb_assignment (
    asset uuid PRIMARY KEY REFERENCES wb_origin,
    principal uuid NOT NULL REFERENCES wb_player,
    mode text NOT NULL DEFAULT 'registry' CHECK(mode='registry'),
    purpose text NOT NULL CHECK(purpose IN
        ('home','work','incubation','hatched','travel','stable','construction')),
    world text REFERENCES wb_home,
    epoch bigint,
    generation bigint NOT NULL CHECK(generation>0),
    revision bigint NOT NULL CHECK(revision>0),
    receipt text NOT NULL,
    state jsonb NOT NULL,
    CHECK ((world IS NULL)=(epoch IS NULL)),
    CHECK ((world IS NULL)=(purpose IN ('travel','stable','hatched'))),
    UNIQUE(asset,principal),
    reservation uuid
    CHECK (reservation IS NULL OR purpose='stable')
);
CREATE INDEX IF NOT EXISTS wb_assignment_world ON wb_assignment(world);
CREATE INDEX IF NOT EXISTS wb_assignment_principal ON wb_assignment(principal);
-- A completed ticket keeps its historical owner. Only an active trip
-- pins the current principal and blocks a title change.
CREATE TABLE IF NOT EXISTS wb_transfer (
    ticket uuid PRIMARY KEY,
    asset uuid NOT NULL,
    principal uuid NOT NULL,
    expected bigint NOT NULL CHECK(expected>0),
    source text REFERENCES wb_home,
    destination text REFERENCES wb_home,
    status text NOT NULL CHECK(status IN ('queued','transit','delivered','stable','rejected','cancelled')),
    departure bigint,
    arrival bigint,
    water_returned smallint NOT NULL DEFAULT 0 CHECK(water_returned BETWEEN 0 AND 2),
    reason text,
    requested_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    FOREIGN KEY(asset) REFERENCES wb_assignment(asset),
    FOREIGN KEY(principal) REFERENCES wb_player(id),
    CHECK (source IS DISTINCT FROM destination),
    CHECK (status<>'queued' OR source IS NOT NULL),
    CHECK (status<>'transit' OR destination IS NOT NULL),
    CHECK ((status='delivered')=(arrival IS NOT NULL)),
    active_principal uuid
    GENERATED ALWAYS AS (CASE WHEN status IN ('queued','transit') THEN principal END) STORED,
    CONSTRAINT wb_active_holder FOREIGN KEY(asset,active_principal) REFERENCES wb_assignment(asset,principal)
);
CREATE UNIQUE INDEX IF NOT EXISTS wb_one_move ON wb_transfer(asset) WHERE status IN ('queued','transit');
CREATE INDEX IF NOT EXISTS wb_transfer_history ON wb_transfer(asset,requested_at DESC,ticket DESC);
CREATE INDEX IF NOT EXISTS wb_departures ON wb_transfer(source) WHERE status='queued';
CREATE INDEX IF NOT EXISTS wb_arrivals ON wb_transfer(destination) WHERE status='transit';
