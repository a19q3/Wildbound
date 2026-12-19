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
CREATE TABLE IF NOT EXISTS orun_range (
    campaign text NOT NULL REFERENCES orun_rooms(campaign) ON DELETE CASCADE,
    sector text NOT NULL,
    herd text NOT NULL,
    PRIMARY KEY (campaign,sector)
);
-- A grace reconnect keeps its epoch. The server incarnation also has to
-- match so a previous process cannot return after a different server ran.
ALTER TABLE orun_rooms ADD COLUMN IF NOT EXISTS publisher text;
-- Retain the last active beat across a host restart. The stage changes
-- and its matching room event commit in the same transaction.
ALTER TABLE orun_rooms
    ADD COLUMN IF NOT EXISTS official boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS home_tick_base bigint NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS yard text,
    ADD COLUMN IF NOT EXISTS hand_reserves text,
    ADD COLUMN IF NOT EXISTS drawing text,
    ADD COLUMN IF NOT EXISTS wedge_id text,
    ADD COLUMN IF NOT EXISTS spring_sill text,
    ADD COLUMN IF NOT EXISTS spring_away timestamptz,
    ADD COLUMN IF NOT EXISTS habitat text,
    ADD COLUMN IF NOT EXISTS dew text,
    ADD COLUMN IF NOT EXISTS carrier_manifest bytea,
    ADD COLUMN IF NOT EXISTS pulse_ms bigint NOT NULL DEFAULT 0,
    -- A pre-survey sighting keeps its edit revision and an unknown date.
    ADD COLUMN IF NOT EXISTS sight_ms bigint CHECK (sight_ms >= 0),
    ADD COLUMN IF NOT EXISTS answer_ms bigint CHECK (answer_ms >= 0),
    ADD COLUMN IF NOT EXISTS pump_since bigint NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS pump_stage text NOT NULL DEFAULT 'running',
    ADD COLUMN IF NOT EXISTS pump_notes integer NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS tank_full boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS tank_braced boolean NOT NULL DEFAULT false;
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
-- One observation per committed edit. The home owns this evidence even
-- after the individual and its current assignment have left the room.
CREATE TABLE IF NOT EXISTS orun_companion_work (
    campaign text NOT NULL,
    revision bigint NOT NULL,
    individual uuid NOT NULL,
    deliveries bigint NOT NULL CHECK (deliveries BETWEEN 0 AND 4294967295),
    watered smallint NOT NULL CHECK (watered BETWEEN 0 AND 2),
    planked boolean NOT NULL,
    PRIMARY KEY (campaign, revision),
    FOREIGN KEY (campaign, revision) REFERENCES orun_edits ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS orun_work_by_individual
    ON orun_companion_work(individual, deliveries);
-- One open window spans grace, suspension and all intermediate wakes.
-- cursor_ms includes time after the cap. Only the first eight hours after
-- suspended_ms can contribute work. An early clean drain can shorten grace.
CREATE TABLE IF NOT EXISTS orun_absences (
    campaign text REFERENCES orun_rooms,
    absence text NOT NULL,
    start_ms bigint NOT NULL,
    suspended_ms bigint NOT NULL,
    cutoff_ms bigint GENERATED ALWAYS AS (suspended_ms + 28800000) STORED,
    cursor_ms bigint NOT NULL CHECK(cursor_ms >= start_ms),
    returned boolean NOT NULL DEFAULT false,
    PRIMARY KEY(campaign,absence),
    CHECK(suspended_ms BETWEEN start_ms AND start_ms + 90000)
);
CREATE UNIQUE INDEX IF NOT EXISTS orun_open_absence ON orun_absences(campaign) WHERE NOT returned;
CREATE TABLE IF NOT EXISTS orun_absence_events (
    campaign text NOT NULL,
    absence text NOT NULL,
    revision bigint NOT NULL,
    due_ms bigint NOT NULL,
    PRIMARY KEY(campaign,revision),
    FOREIGN KEY(campaign,absence) REFERENCES orun_absences,
    FOREIGN KEY(campaign,revision) REFERENCES orun_edits
);
-- The unique (campaign, actor, command_id) edit is also the carrier
-- receipt. Its resource and revision are the original accepted outcome.
ALTER TABLE orun_edits ADD COLUMN IF NOT EXISTS carrier_request text;
-- An autonomous receipt follows the campaign even if a different
-- keeper owns the next shift. Existing UUID receipts remain valid.
CREATE INDEX IF NOT EXISTS orun_resource_history ON orun_edits(campaign,resource,revision);
CREATE UNIQUE INDEX IF NOT EXISTS orun_carrier_event ON orun_edits(campaign,command_id)
    WHERE command_id LIKE 'carrier:%';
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
-- Unbounded community stores retain their existing behaviour. A finite
-- soil store must fit an entire bill before a return can settle.
ALTER TABLE orun_stock ADD COLUMN IF NOT EXISTS fill_limit bigint
    CHECK (fill_limit IS NULL OR (item='fill' AND quantity<=fill_limit));
-- Reserve the space for returning ballast, even when home jobs keep running.
ALTER TABLE orun_stock ADD COLUMN IF NOT EXISTS passage_hold bigint NOT NULL DEFAULT 0
    CHECK (passage_hold >= 0 AND (passage_hold=0 OR item='fill')
           AND (fill_limit IS NULL OR passage_hold<=fill_limit-quantity));
CREATE TABLE IF NOT EXISTS orun_receipts (
    campaign text REFERENCES orun_rooms,
    actor text NOT NULL,
    command_id text NOT NULL,
    digest bytea NOT NULL,
    revision bigint NOT NULL,
    result text NOT NULL CHECK (result IN ('felled','stale','opened','closed','fitted','salvaged','pair_returned','arch_booked','need_timber','filled','spilled','watered','dug','backfilled','excavated','packed','founded','decked','built','pressed','split_tiles','harvest_logs','harvest_reeds','twisted','sawing','boards_ready','need_boards','need_cord','need_reeds','need_post','need_stair','working','collect_first','made_gutters','pressed_clay','charring','firing','charred','fired','need_gutter','need_sleeve','need_coal','need_clay','need_can','need_vent','open_top','smelting','smelted','bent_elbow','fitted_valve','opened_valve','closed_valve','need_ore','need_blank','need_elbow','queued','stocking','stopped','collected','order_active','priority_changed','reserves_changed','shutters_closed','shutters_open','need_spillway','need_dry_saw','saw_powered','plan_saved','plan_pinned','plan_lifted','refitted','need_brick','need_shingle','need_pier','need_span','need_roof_seat','need_base','need_loft','reclaimed','need_fill','ordered','store_full','tank_built','tank_lifted','tank_filled','tank_watered','tank_drained','tank_packed','sill_cleared','sill_paid','sill_tended')),
    PRIMARY KEY (campaign, actor, command_id)
);

-- Retain old receipts when the installation already has an older campaign.
DO $$ BEGIN
    IF EXISTS (SELECT FROM pg_constraint WHERE conrelid='orun_receipts'::regclass
          AND conname='orun_receipts_result_check'
          AND position('sill_paid' in pg_get_constraintdef(oid))=0) THEN
        ALTER TABLE orun_receipts DROP CONSTRAINT orun_receipts_result_check,
            ADD CONSTRAINT orun_receipts_result_check CHECK (result IN ('felled','stale','opened','closed','fitted','salvaged','pair_returned','arch_booked','need_timber','filled','spilled','watered','dug','backfilled','excavated','packed','founded','decked','built','pressed','split_tiles','harvest_logs','harvest_reeds','twisted','sawing','boards_ready','need_boards','need_cord','need_reeds','need_post','need_stair','working','collect_first','made_gutters','pressed_clay','charring','firing','charred','fired','need_gutter','need_sleeve','need_coal','need_clay','need_can','need_vent','open_top','smelting','smelted','bent_elbow','fitted_valve','opened_valve','closed_valve','need_ore','need_blank','need_elbow','queued','stocking','stopped','collected','order_active','priority_changed','reserves_changed','shutters_closed','shutters_open','need_spillway','need_dry_saw','saw_powered','plan_saved','plan_pinned','plan_lifted','refitted','need_brick','need_shingle','need_pier','need_span','need_roof_seat','need_base','need_loft','reclaimed','need_fill','ordered','store_full','tank_built','tank_lifted','tank_filled','tank_watered','tank_drained','tank_packed','sill_cleared','sill_paid','sill_tended'));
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

-- Salvage consumes this row. The freight migration below distinguishes
-- a hand installation from a shipped pair on both new and existing worlds.
CREATE TABLE IF NOT EXISTS orun_plank (
    campaign text PRIMARY KEY,
    revision bigint NOT NULL,
    timber bigint NOT NULL CHECK (timber = 1),
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits
);

-- Finite reed-pool reserve for one upper-bed recovery. No spring flow credit.
CREATE TABLE IF NOT EXISTS orun_jug (
    campaign text PRIMARY KEY,
    revision bigint NOT NULL,
    remaining smallint NOT NULL CHECK (remaining BETWEEN 0 AND 3),
    carried smallint NOT NULL CHECK (carried BETWEEN 0 AND 2),
    watered smallint NOT NULL CHECK (watered BETWEEN 0 AND 2),
    spilled smallint NOT NULL CHECK (spilled BETWEEN 0 AND 1),
    CHECK (remaining + carried + watered + spilled = 3),
    CHECK (carried + watered <= 2),
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits
);

-- The first full watering is still evidence after both beds dry.
ALTER TABLE orun_jug ADD COLUMN IF NOT EXISTS completed boolean NOT NULL DEFAULT false;

-- Each set bit represents one removed block held beside its original cut.
-- Backfill only returns that block. No native inventory is issued.
CREATE TABLE IF NOT EXISTS orun_gallery (
    campaign text PRIMARY KEY,
    revision bigint NOT NULL,
    openings bigint NOT NULL CHECK (openings >= 0 AND openings < (1::bigint << 36)),
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits
);
-- Backfill never resets the first extraction bit.
ALTER TABLE orun_gallery ADD COLUMN IF NOT EXISTS mined bigint NOT NULL DEFAULT 0
    CHECK (mined >= 0 AND mined < (1::bigint << 36));
CREATE TABLE IF NOT EXISTS orun_gallery_edits (
    campaign text NOT NULL,
    revision bigint NOT NULL,
    cell smallint NOT NULL CHECK (cell BETWEEN 0 AND 35),
    dig boolean NOT NULL,
    PRIMARY KEY (campaign,revision),
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits
);

-- A cut is durable air even after an installed unit is dismantled.
-- Keep the original debit/return with each edit so it can be audited.
CREATE TABLE IF NOT EXISTS orun_work (
    campaign text NOT NULL,
    revision bigint NOT NULL,
    x integer NOT NULL, y integer NOT NULL, z integer NOT NULL,
    tile smallint NOT NULL,
    fill_delta smallint NOT NULL,
    log_delta smallint NOT NULL,
    PRIMARY KEY (campaign,revision),
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits
);
ALTER TABLE orun_work
    ADD COLUMN IF NOT EXISTS brick_delta smallint NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS shingle_delta smallint NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS bill jsonb,
    ADD COLUMN IF NOT EXISTS recipe text,
    DROP CONSTRAINT IF EXISTS orun_work_tile_check,
    DROP CONSTRAINT IF EXISTS orun_work_check,
    DROP CONSTRAINT IF EXISTS orun_work_bill;
-- Older receipts have four signed deltas. Keep those columns available to
-- old readers and migrate their sparse bills once, including salvaged parts.
UPDATE orun_work SET bill=jsonb_strip_nulls(jsonb_build_object(
    'fill', NULLIF(fill_delta,0), 'log', NULLIF(log_delta,0),
    'brick', NULLIF(brick_delta,0), 'shingle', NULLIF(shingle_delta,0)
)) WHERE bill IS NULL;
ALTER TABLE orun_work ALTER COLUMN bill SET NOT NULL;
-- Cargo has left its rack but remains outside stock until the same
-- worker reaches the flag or transfers it directly to the keeper.
CREATE TABLE IF NOT EXISTS orun_freight (
    campaign text NOT NULL REFERENCES orun_rooms,
    job uuid NOT NULL,
    worker uuid NOT NULL,
    trip smallint NOT NULL CHECK (trip IN (1,2)),
    item text NOT NULL,
    picked bigint NOT NULL,
    delivered bigint CHECK (delivered > picked),
    PRIMARY KEY (campaign,job,trip),
    UNIQUE (campaign,picked),
    UNIQUE (campaign,delivered),
    FOREIGN KEY (campaign,picked) REFERENCES orun_work,
    FOREIGN KEY (campaign,delivered) REFERENCES orun_edits
);
ALTER TABLE orun_freight DROP CONSTRAINT IF EXISTS orun_freight_item_check;
ALTER TABLE orun_freight ADD CONSTRAINT orun_freight_item_check
    CHECK (item IN ('board','charcoal','sleeve','blank','cord'));
CREATE UNIQUE INDEX IF NOT EXISTS orun_freight_loaded ON orun_freight(campaign,worker)
    WHERE delivered IS NULL;
CREATE OR REPLACE VIEW orun_work_line AS
    SELECT campaign,revision,recipe,entry.key AS item,entry.value::bigint AS quantity
    FROM orun_work CROSS JOIN LATERAL jsonb_each_text(bill) entry
    UNION ALL
    SELECT campaign, delivered, 'freight.v1', item, 2::bigint FROM orun_freight
    WHERE delivered IS NOT NULL;
CREATE TABLE IF NOT EXISTS orun_cycle (
    campaign text NOT NULL,
    x integer NOT NULL, y integer NOT NULL, z integer NOT NULL,
    revision bigint NOT NULL,
    recipe text NOT NULL,
    at_ms bigint NOT NULL CHECK (at_ms >= 0),
    units bigint NOT NULL CHECK (units >= 0),
    sheltered boolean NOT NULL,
    PRIMARY KEY (campaign,x,y,z),
    FOREIGN KEY (campaign,revision) REFERENCES orun_work ON DELETE CASCADE
);
ALTER TABLE orun_cycle ADD COLUMN IF NOT EXISTS blocked boolean NOT NULL DEFAULT false;
ALTER TABLE orun_cycle ADD COLUMN IF NOT EXISTS production text;
ALTER TABLE orun_cycle ADD COLUMN IF NOT EXISTS mill smallint
    CHECK (mill IS NULL OR (mill BETWEEN 0 AND 3 AND recipe='split.v1' AND units>0));
-- A removable cistern changes nearby clocks without making another
-- workshop purchase. Keep the paid work reference across these edits.
DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM pg_attribute WHERE attrelid='orun_cycle'::regclass
                   AND attname='service_revision' AND NOT attisdropped) THEN
        ALTER TABLE orun_cycle
            ADD COLUMN service_revision bigint CHECK (service_revision > revision),
            ADD FOREIGN KEY (campaign,service_revision) REFERENCES orun_edits;
    END IF;
END $$;
CREATE INDEX IF NOT EXISTS orun_production ON orun_cycle(campaign,x,y,z)
    WHERE production IS NOT NULL;
-- The tile remains in place during processing. Each use has its own
-- revision and signed material deltas, including the finished batch.
ALTER TABLE orun_work ADD CONSTRAINT orun_work_bill CHECK (
    jsonb_typeof(bill)='object'
    AND COALESCE((bill->>'fill')::bigint,0)=fill_delta
    AND COALESCE((bill->>'log')::bigint,0)=log_delta
    AND COALESCE((bill->>'brick')::bigint,0)=brick_delta
    AND COALESCE((bill->>'shingle')::bigint,0)=shingle_delta
    -- A refit exchanges the previous component for the new one in place.
    -- Accept only the signed difference for a compatible source. A stair
    -- and a floor share a board. A pier and a lintel share a brick.
    AND CASE WHEN tile=24 THEN
        (recipe IS NOT DISTINCT FROM 'drying.v1' AND bill='{"board":-1,"cord":-1}'::jsonb)
        OR (recipe IS NOT DISTINCT FROM 'order.v1' AND bill IN
            ('{}'::jsonb,'{"reed":-3}'::jsonb,'{"cord":2}'::jsonb,'{"cord":4}'::jsonb))
    WHEN recipe='refit.v1' THEN
        (tile=1 AND bill='{"fill":1}'::jsonb)
        OR (tile=2 AND bill='{"fill":-1}'::jsonb)
        OR (tile=3 AND bill='{"board":1,"log":-1}'::jsonb)
        OR (tile IN (16,17) AND bill IN ('{}'::jsonb,'{"log":1,"board":-1}'::jsonb))
        OR (tile=13 AND bill IN ('{"board":1}'::jsonb,'{"brick":1,"board":-1}'::jsonb))
        OR (tile=23 AND bill IN ('{"board":-1}'::jsonb,'{"brick":1,"board":-2}'::jsonb))
        OR (tile IN (5,6) AND bill IN ('{}'::jsonb,'{"board":1,"brick":-1}'::jsonb,'{"board":2,"brick":-1}'::jsonb))
        OR (tile=8 AND bill='{"board":1,"cord":1,"shingle":-1}'::jsonb)
        OR (tile=19 AND bill IN ('{"sleeve":1,"gutter":-1}'::jsonb,
                                  '{"sleeve":1,"blank":1,"gutter":-1}'::jsonb))
        OR (tile=20 AND bill IN ('{"gutter":1,"sleeve":-1}'::jsonb,'{"blank":1}'::jsonb))
        OR (tile IN (21,22) AND bill IN ('{"blank":-1}'::jsonb,
                                         '{"gutter":1,"blank":-1,"sleeve":-1}'::jsonb))
        OR (tile=14 AND bill='{"board":-1,"cord":-1,"shingle":1}'::jsonb)
    ELSE (bill <> '{}'::jsonb
        OR (tile IN (15,18) AND recipe IS NOT DISTINCT FROM 'order.v1')
        OR (tile IN (21,22) AND recipe IS NOT DISTINCT FROM 'turn-valve.v1'))
    AND (tile BETWEEN 9 AND 22
        OR (tile=23 AND recipe IS NOT DISTINCT FROM 'beam.v1' AND bill='{"board":-2}'::jsonb)
        OR (tile=0 AND bill ?| ARRAY['board','clay','gutter','sleeve'])
        OR (tile=4 AND recipe IS NOT DISTINCT FROM 'clay.v1' AND bill='{"fill":-2,"clay":2}'::jsonb)
        OR (tile,fill_delta,log_delta,brick_delta,shingle_delta) IN (
        (0,1,0,0,0),(0,2,0,0,0),(0,0,1,0,0),(0,0,0,1,0),(0,0,0,3,0),(0,0,0,0,1),
        (1,-1,0,0,0),(2,-2,0,0,0),(3,0,-1,0,0),
        (4,-2,0,0,0),(4,-2,0,4,0),(5,0,0,-1,0),(6,0,0,-1,0),
        (7,0,0,-3,0),(7,0,0,-1,3),(8,0,0,0,-1)
    )) END
);
CREATE INDEX IF NOT EXISTS orun_work_cell ON orun_work (campaign,x,y,z,revision DESC);

-- The ordinary pump-house nursery has one cup. Keep the original seed
-- and recipe private even after the keeper has taken the hatchling home.
CREATE TABLE IF NOT EXISTS orun_incubations (
    campaign text NOT NULL REFERENCES orun_rooms,
    job text NOT NULL UNIQUE,
    owner_id text NOT NULL,
    seed text NOT NULL,
    egg text NOT NULL,
    rules smallint NOT NULL CHECK (rules > 0),
    start_ms bigint NOT NULL,
    finish_ms bigint NOT NULL CHECK (finish_ms > start_ms),
    pods smallint NOT NULL CHECK (pods > 0),
    revision bigint NOT NULL,
    PRIMARY KEY (campaign,job),
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits
);
CREATE TABLE IF NOT EXISTS orun_nursery_parents (
    campaign text NOT NULL,
    job text NOT NULL,
    individual text NOT NULL,
    state_revision bigint NOT NULL CHECK (state_revision >= 0),
    PRIMARY KEY (campaign,individual),
    FOREIGN KEY (campaign,job) REFERENCES orun_incubations
);
CREATE TABLE IF NOT EXISTS orun_births (
    campaign text NOT NULL,
    job text NOT NULL,
    individual text NOT NULL UNIQUE,
    revision bigint NOT NULL,
    birth text NOT NULL,
    PRIMARY KEY (campaign,job),
    FOREIGN KEY (campaign,job) REFERENCES orun_incubations,
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits
);

-- A work order has one prepayment and one terminal ledger entry. Its
-- pickup moves the same material into cargo held by the worker.
CREATE TABLE IF NOT EXISTS orun_braces (
    campaign text NOT NULL REFERENCES orun_rooms,
    unit text NOT NULL,
    worker text NOT NULL,
    ordered bigint NOT NULL,
    picked_up boolean NOT NULL DEFAULT false,
    settled bigint,
    installed boolean,
    PRIMARY KEY (campaign,unit),
    UNIQUE (campaign,ordered),
    UNIQUE (campaign,settled),
    FOREIGN KEY (campaign,ordered) REFERENCES orun_edits,
    FOREIGN KEY (campaign,settled) REFERENCES orun_edits,
    CHECK ((settled IS NULL) = (installed IS NULL)),
    CHECK (installed IS NOT TRUE OR picked_up)
);
CREATE UNIQUE INDEX IF NOT EXISTS orun_active_brace ON orun_braces (campaign) WHERE settled IS NULL;

-- One copper kit per room. Retired units retain their final water balance.
CREATE TABLE IF NOT EXISTS orun_tanks (
    campaign text NOT NULL REFERENCES orun_rooms,
    unit text NOT NULL,
    built bigint NOT NULL,
    revision bigint NOT NULL CHECK(revision >= built),
    balance text NOT NULL,
    packed boolean NOT NULL DEFAULT false,
    PRIMARY KEY (campaign,unit),
    FOREIGN KEY (campaign,built) REFERENCES orun_edits,
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits
);
CREATE UNIQUE INDEX IF NOT EXISTS orun_fitted_tank ON orun_tanks(campaign) WHERE NOT packed;

-- An expedition has a single authoritative shore. Personal survey kits
-- are campaign property separate from SQLite equipment and normal stock.
ALTER TABLE orun_rooms ADD COLUMN IF NOT EXISTS chart text;
CREATE TABLE IF NOT EXISTS orun_kits (
    campaign text REFERENCES orun_rooms,
    keeper text NOT NULL,
    serial text NOT NULL UNIQUE,
    place text NOT NULL CONSTRAINT orun_kit_port CHECK(place IN ('orun','pelagos','mordane')),
    held text,
    PRIMARY KEY(campaign,keeper),
    CHECK(held IS NULL OR place='orun')
);
-- One physical site per destination. Only active manifests live here.
-- Committed legs and individual cargo serials outlive these rows.
CREATE TABLE IF NOT EXISTS orun_sailings (
    campaign text NOT NULL REFERENCES orun_rooms ON DELETE CASCADE,
    destination text NOT NULL CHECK (destination IN ('pelagos','mordane')),
    voyage text NOT NULL,
    sailing text NOT NULL,
    PRIMARY KEY(campaign,destination),
    UNIQUE(campaign,voyage)
);

CREATE TABLE IF NOT EXISTS orun_passages (
    campaign text NOT NULL,
    voyage text NOT NULL,
    encounter bigint NOT NULL,
    origin text NOT NULL,
    destination text NOT NULL,
    manifest text NOT NULL,
    revision bigint NOT NULL,
    fare integer NOT NULL,
    sample_case text REFERENCES orun_kits(serial),
    active_ms bigint NOT NULL,
    PRIMARY KEY(campaign,voyage,origin),
    FOREIGN KEY(campaign,revision) REFERENCES orun_edits,
    CONSTRAINT orun_leg_ports CHECK ((origin='orun' AND destination IN ('pelagos','mordane') AND fare=1)
        OR (origin IN ('pelagos','mordane') AND destination='orun' AND fare=0))
);

-- Upgrade the two original inline constraints in place. Held kits and
-- accepted voyages keep their serials, ports, fares and manifest bytes.
DO $ports$
BEGIN
    IF EXISTS (SELECT FROM pg_constraint WHERE conrelid='orun_kits'::regclass
               AND conname='orun_kits_place_check') THEN
        ALTER TABLE orun_kits DROP CONSTRAINT orun_kits_place_check,
            ADD CONSTRAINT orun_kit_port CHECK(place IN ('orun','pelagos','mordane'));
    END IF;
    -- PostgreSQL can reuse the old auto-generated name for the deck
    -- constraint. Only the original route check references the fare.
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='orun_passages'::regclass
                   AND conname='orun_leg_ports')
       AND EXISTS (SELECT FROM pg_constraint c JOIN pg_attribute a
                   ON a.attrelid=c.conrelid AND a.attnum=ANY(c.conkey)
                   WHERE c.conrelid='orun_passages'::regclass AND c.conname='orun_passages_check'
                   AND a.attname='fare') THEN
        ALTER TABLE orun_passages DROP CONSTRAINT orun_passages_check,
            ADD CONSTRAINT orun_leg_ports CHECK ((origin='orun' AND destination IN ('pelagos','mordane') AND fare=1)
                OR (origin IN ('pelagos','mordane') AND destination='orun' AND fare=0));
    END IF;
END
$ports$;

CREATE TABLE IF NOT EXISTS orun_furnace (
    campaign text NOT NULL,
    voyage text NOT NULL,
    encounter bigint NOT NULL,
    chip bigint NOT NULL,
    started bigint NOT NULL,
    finish bigint,
    finished bigint,
    PRIMARY KEY (campaign,voyage),
    FOREIGN KEY (campaign,chip) REFERENCES orun_edits ON DELETE CASCADE,
    FOREIGN KEY (campaign,finish) REFERENCES orun_edits ON DELETE CASCADE,
    CHECK ((finish IS NULL) = (finished IS NULL)),
    CHECK (finish > chip AND finished >= started)
);
CREATE UNIQUE INDEX IF NOT EXISTS orun_one_seam ON orun_furnace(campaign,encounter) WHERE finish IS NOT NULL;
ALTER TABLE orun_passages ADD COLUMN IF NOT EXISTS deck text NOT NULL DEFAULT 'none'
    CONSTRAINT orun_passage_deck CHECK (deck='none' OR (origin='orun' AND deck='packed')
           OR (origin='pelagos' AND deck IN ('unused','salvaged','left')));

-- A second sailing within this same ebb cannot collect a second draw.
CREATE TABLE IF NOT EXISTS orun_intakes (
    campaign text NOT NULL,
    encounter bigint NOT NULL,
    revision bigint NOT NULL,
    sounding text NOT NULL,
    PRIMARY KEY (campaign, encounter),
    FOREIGN KEY (campaign, revision) REFERENCES orun_edits ON DELETE CASCADE
);

-- A shared observation and its per-cause cooldown use active room time.
ALTER TABLE orun_rooms ADD COLUMN IF NOT EXISTS director text;

-- A voyage can leave a partial line. Only a joined pair teaches the east pull.
CREATE TABLE IF NOT EXISTS orun_shore (
    campaign text NOT NULL,
    voyage text NOT NULL,
    west bigint NOT NULL,
    started bigint NOT NULL,
    east bigint,
    finished bigint,
    span smallint CHECK (span BETWEEN 1 AND 255),
    drop_m smallint CHECK (drop_m BETWEEN 1 AND 255),
    PRIMARY KEY(campaign, voyage),
    FOREIGN KEY(campaign,west) REFERENCES orun_edits ON DELETE CASCADE,
    FOREIGN KEY(campaign,east) REFERENCES orun_edits ON DELETE CASCADE,
    CHECK (num_nonnulls(east, finished, span, drop_m) IN (0, 4)),
    CHECK (east > west AND finished > started)
);
CREATE UNIQUE INDEX IF NOT EXISTS orun_east_pull ON orun_shore(campaign) WHERE east IS NOT NULL;

-- One jawful per contact. The cutting has to come back on the same boat.
CREATE TABLE IF NOT EXISTS orun_salt (
    campaign text NOT NULL,
    encounter bigint NOT NULL,
    voyage text NOT NULL,
    revision bigint NOT NULL,
    active_ms bigint NOT NULL,
    PRIMARY KEY(campaign, encounter),
    FOREIGN KEY(campaign, revision) REFERENCES orun_edits ON DELETE CASCADE
);

-- Stable addresses and parent rows for settlement inventory. Opening a
-- personal bin must never request a key-share lock on the whole world.
CREATE TABLE IF NOT EXISTS orun_settlement (
    campaign text NOT NULL REFERENCES orun_rooms,
    town integer NOT NULL CHECK (town>0),
    settlement uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    PRIMARY KEY(campaign,town)
);

-- Registered saws occupy a particular installed bench. A district may
-- operate multiple sites drawing on the same town depot. No registration
-- creates goods. The nil owner is the common bin for this settlement.
CREATE TABLE IF NOT EXISTS orun_mill_site (
    campaign text NOT NULL,
    site uuid NOT NULL DEFAULT gen_random_uuid(),
    town integer NOT NULL CHECK (town > 0),
    x integer NOT NULL, y integer NOT NULL, z integer NOT NULL,
    revision bigint NOT NULL DEFAULT 0,
    commissioning boolean NOT NULL DEFAULT true,
    collection boolean NOT NULL DEFAULT true,
    contribution boolean NOT NULL DEFAULT false,
    outlet uuid,
    draws integer NOT NULL DEFAULT 0 CHECK (draws >= 0),
    reserve integer NOT NULL DEFAULT 1 CHECK (reserve >= 0),
    PRIMARY KEY(campaign,site),
    UNIQUE(campaign,x,y,z),
    FOREIGN KEY(campaign,town) REFERENCES orun_settlement
);
ALTER TABLE orun_mill_site ADD COLUMN IF NOT EXISTS draw_until timestamptz;
CREATE TABLE IF NOT EXISTS orun_mill_bin (
    campaign text NOT NULL,
    town integer NOT NULL CHECK (town > 0),
    keeper uuid NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    revision bigint NOT NULL DEFAULT 0,
    allowance integer NOT NULL DEFAULT 0 CHECK (allowance >= 0),
    PRIMARY KEY(campaign,town,keeper),
    FOREIGN KEY(campaign,town) REFERENCES orun_settlement
);
-- Protocol 61 allowed an operator to provision stores ahead of stations.
DO $$ BEGIN
    IF EXISTS (SELECT FROM pg_constraint WHERE conrelid='orun_mill_bin'::regclass
               AND conname='orun_mill_bin_campaign_fkey') THEN
        INSERT INTO orun_settlement(campaign,town)
            SELECT campaign,town FROM orun_mill_site UNION SELECT campaign,town FROM orun_mill_bin
            ON CONFLICT DO NOTHING;
        ALTER TABLE orun_mill_bin DROP CONSTRAINT orun_mill_bin_campaign_fkey,
            ADD FOREIGN KEY (campaign,town) REFERENCES orun_settlement;
        ALTER TABLE orun_mill_site DROP CONSTRAINT orun_mill_site_campaign_fkey,
            ADD FOREIGN KEY (campaign,town) REFERENCES orun_settlement;
    END IF;
END $$;
CREATE OR REPLACE FUNCTION orun_register_settlement() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO orun_settlement(campaign,town) VALUES(NEW.campaign,NEW.town) ON CONFLICT DO NOTHING;
    RETURN NEW;
END $$;
CREATE OR REPLACE TRIGGER orun_register_settlement BEFORE INSERT ON orun_mill_site
    FOR EACH ROW EXECUTE FUNCTION orun_register_settlement();

-- A changed grant must invalidate outstanding quotes, even if a later
-- operator edit restores the same values.
CREATE OR REPLACE FUNCTION orun_mill_revision() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.campaign <> OLD.campaign OR NEW.town <> OLD.town THEN
        RAISE EXCEPTION 'A registered mill cannot move between settlements';
    END IF;
    IF TG_TABLE_NAME = 'orun_mill_site' THEN
        IF (NEW.site,NEW.x,NEW.y,NEW.z) IS DISTINCT FROM (OLD.site,OLD.x,OLD.y,OLD.z) THEN
            RAISE EXCEPTION 'A registered mill has a fixed address';
        END IF;
    ELSIF NEW.keeper <> OLD.keeper THEN
        RAISE EXCEPTION 'A mill bin cannot change owner';
    END IF;
    NEW.revision := OLD.revision + 1;
    RETURN NEW;
END $$;
CREATE OR REPLACE TRIGGER orun_mill_site_revision BEFORE UPDATE ON orun_mill_site
    FOR EACH ROW EXECUTE FUNCTION orun_mill_revision();
CREATE OR REPLACE TRIGGER orun_mill_bin_revision BEFORE UPDATE ON orun_mill_bin
    FOR EACH ROW EXECUTE FUNCTION orun_mill_revision();
CREATE TABLE IF NOT EXISTS orun_mill_receipt (
    campaign text NOT NULL,
    actor uuid NOT NULL, command_id uuid NOT NULL,
    operation uuid NOT NULL DEFAULT gen_random_uuid(),
    generation bigint NOT NULL, request jsonb NOT NULL, result jsonb NOT NULL,
    lot uuid, log_delta smallint NOT NULL, board_delta smallint NOT NULL,
    water_delta smallint NOT NULL, common_revision bigint,
    committed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY(campaign,actor,command_id),
    UNIQUE(campaign,operation),
    FOREIGN KEY(campaign,common_revision) REFERENCES orun_edits
);
-- Logs and finished pairs each have a single provenance and spend.
CREATE TABLE IF NOT EXISTS orun_mill_lot (
    campaign text NOT NULL, town integer NOT NULL, keeper uuid NOT NULL,
    lot uuid NOT NULL, boards boolean NOT NULL, spent_by uuid,
    origin uuid NOT NULL, piece smallint NOT NULL DEFAULT 0 CHECK(piece >= 0),
    PRIMARY KEY(campaign,lot),
    UNIQUE(campaign,origin,piece),
    FOREIGN KEY(campaign,town,keeper) REFERENCES orun_mill_bin,
    FOREIGN KEY(campaign,origin) REFERENCES orun_mill_receipt(campaign,operation) DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY(campaign,spent_by) REFERENCES orun_mill_receipt(campaign,operation) DEFERRABLE INITIALLY DEFERRED
);
CREATE INDEX IF NOT EXISTS orun_mill_available ON orun_mill_lot(campaign,town,keeper,boards,lot)
    WHERE spent_by IS NULL;
-- A paid cut reserves the rack and destination through restart. Its
-- deadline is absolute. No per-observer simulation or second debit.
CREATE TABLE IF NOT EXISTS orun_mill_cut (
    campaign text NOT NULL, site uuid NOT NULL, town integer NOT NULL,
    keeper uuid NOT NULL, operation uuid NOT NULL, ready_at timestamptz NOT NULL,
    PRIMARY KEY(campaign,site),
    FOREIGN KEY(campaign,site) REFERENCES orun_mill_site,
    FOREIGN KEY(campaign,town,keeper) REFERENCES orun_mill_bin,
    FOREIGN KEY(campaign,operation) REFERENCES orun_mill_receipt(campaign,operation) DEFERRABLE INITIALLY DEFERRED
);

-- Prior imports and deliveries issued one lot per operation. Give that
-- lot piece zero and retain every existing spend reference during upgrade.
DO $$ BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid='orun_mill_lot'::regclass
                   AND attname='origin' AND NOT attisdropped) THEN
        ALTER TABLE orun_mill_lot ADD COLUMN origin uuid,
            ADD COLUMN piece smallint NOT NULL DEFAULT 0 CHECK (piece >= 0);
        UPDATE orun_mill_lot SET origin=lot;
        ALTER TABLE orun_mill_lot ALTER COLUMN origin SET NOT NULL,
            ADD UNIQUE (campaign,origin,piece),
            ADD FOREIGN KEY (campaign,origin) REFERENCES orun_mill_receipt(campaign,operation)
                DEFERRABLE INITIALLY DEFERRED,
            DROP CONSTRAINT orun_mill_lot_campaign_lot_fkey;
    END IF;
END $$;

-- A timber plot grants use of two existing installations only. The saw
-- owns the station and bin revisions. The tree has a single growth clock.
CREATE TABLE IF NOT EXISTS orun_timber_plot (
    campaign text NOT NULL,
    site uuid NOT NULL,
    x integer NOT NULL, y integer NOT NULL, z integer NOT NULL,
    east integer NOT NULL, south integer NOT NULL, level integer NOT NULL,
    steward uuid NOT NULL,
    registered uuid NOT NULL,
    ready_at timestamptz NOT NULL,
    private_grant uuid,
    PRIMARY KEY(campaign,site),
    UNIQUE(campaign,x,y,z),
    FOREIGN KEY(campaign,site) REFERENCES orun_mill_site,
    FOREIGN KEY(campaign,registered) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED
);

-- A district budgets occupied cells. The surrounding lane confers no
-- construction rights. A whole column is reserved against stacked claims.
CREATE TABLE IF NOT EXISTS orun_parcel (
    campaign text NOT NULL, town integer NOT NULL, parcel uuid NOT NULL DEFAULT gen_random_uuid(),
    keeper uuid NOT NULL, revision bigint NOT NULL DEFAULT 1,
    x integer NOT NULL, y integer NOT NULL, z integer NOT NULL,
    district_x integer NOT NULL, district_y integer NOT NULL,
    radius integer NOT NULL CHECK(radius IN (2,3)),
    height integer NOT NULL CHECK(height IN (6,9)),
    helpers integer NOT NULL DEFAULT 0 CHECK (helpers BETWEEN 0 AND 4),
    stock jsonb NOT NULL DEFAULT '{}',
    PRIMARY KEY(campaign,parcel),
    UNIQUE(campaign,keeper),
    UNIQUE(campaign,town),
    FOREIGN KEY(campaign,town) REFERENCES orun_settlement
);
CREATE INDEX IF NOT EXISTS orun_parcel_district ON orun_parcel(campaign,district_x,district_y);
CREATE TABLE IF NOT EXISTS orun_parcel_column (
    campaign text NOT NULL, x integer NOT NULL, y integer NOT NULL, parcel uuid NOT NULL,
    PRIMARY KEY(campaign,x,y),
    FOREIGN KEY(campaign,parcel) REFERENCES orun_parcel
);
-- Link local charges and public construction to one durable command.
CREATE TABLE IF NOT EXISTS orun_parcel_event (
    campaign text NOT NULL, parcel uuid NOT NULL, revision bigint NOT NULL,
    operation uuid NOT NULL, delta jsonb NOT NULL,
    PRIMARY KEY(campaign,parcel,revision),
    FOREIGN KEY(campaign,parcel) REFERENCES orun_parcel,
    FOREIGN KEY(campaign,operation) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED
);

-- Personal workshops debit only the next runnable batch. The partial index
-- keeps an idle settlement out of the clock worker's scan.
ALTER TABLE orun_parcel ADD COLUMN IF NOT EXISTS shop jsonb NOT NULL DEFAULT '{}';
ALTER TABLE orun_parcel ADD COLUMN IF NOT EXISTS next_cut bigint;
CREATE INDEX IF NOT EXISTS orun_parcel_due ON orun_parcel(campaign,next_cut)
    WHERE next_cut IS NOT NULL;

-- A cut spends exactly one log under the original request. A standing order
-- can pay for more pairs later, each with its own generation-independent key.
CREATE TABLE IF NOT EXISTS orun_parcel_batch (
    campaign text NOT NULL, parcel uuid NOT NULL, ticket uuid NOT NULL,
    batch bigint NOT NULL CHECK(batch>0), started_ms bigint NOT NULL,
    PRIMARY KEY(campaign,ticket,batch),
    FOREIGN KEY(campaign,parcel) REFERENCES orun_parcel,
    FOREIGN KEY(campaign,ticket) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED
);

-- Pickup and delivery both reference the resident's durable receipts.
CREATE TABLE IF NOT EXISTS orun_parcel_load (
    campaign text NOT NULL, carrier uuid NOT NULL, pickup uuid NOT NULL,
    delivery uuid,
    PRIMARY KEY(campaign,pickup),
    UNIQUE(campaign,delivery),
    FOREIGN KEY(campaign,pickup) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY(campaign,delivery) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED
);
-- Null project denotes a loose log. A dedicated kit can only be
-- returned to its own staging area or fitted to the reserved socket.
ALTER TABLE orun_parcel_load ADD COLUMN IF NOT EXISTS project uuid;
CREATE UNIQUE INDEX IF NOT EXISTS orun_parcel_kit ON orun_parcel_load(campaign,project)
    WHERE delivery IS NULL AND project IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS orun_parcel_carrying ON orun_parcel_load(campaign,carrier)
    WHERE delivery IS NULL;

-- Current private terrain. A parcel revision is meaningful only within
-- its own holding. The corresponding event links to the immutable command,
-- issuer, outcome and stock delta in the same transaction.
CREATE TABLE IF NOT EXISTS orun_parcel_cell (
    campaign text NOT NULL, parcel uuid NOT NULL, revision bigint NOT NULL,
    x integer NOT NULL, y integer NOT NULL, z integer NOT NULL,
    tile smallint NOT NULL, cycle jsonb,
    PRIMARY KEY(campaign,x,y,z),
    FOREIGN KEY(campaign,parcel,revision) REFERENCES orun_parcel_event
        DEFERRABLE INITIALLY DEFERRED
);
CREATE INDEX IF NOT EXISTS orun_parcel_cells ON orun_parcel_cell(campaign,parcel);

-- Old campaigns keep their original receipts and work records. Once a
-- private cell has a local successor, even excavated air masks its history.
CREATE OR REPLACE VIEW orun_visible_work AS
    SELECT w.campaign,w.x,w.y,w.z,w.tile,w.revision,NULL::uuid AS parcel FROM orun_work w
    WHERE NOT EXISTS (SELECT FROM orun_parcel_cell c WHERE c.campaign=w.campaign
        AND c.x=w.x AND c.y=w.y AND c.z=w.z)
    UNION ALL
    SELECT campaign,x,y,z,tile,revision,parcel FROM orun_parcel_cell;

-- A request names one receiving holding. Only funding moves stock into
-- escrow. The ticket also identifies the project in the shared load slot.
CREATE TABLE IF NOT EXISTS orun_depot_order (
    campaign text NOT NULL, ticket uuid NOT NULL,
    source uuid NOT NULL, x integer NOT NULL, y integer NOT NULL, z integer NOT NULL,
    destination uuid NOT NULL, keeper uuid NOT NULL, enrollment bigint NOT NULL,
    timber text NOT NULL CHECK(timber IN ('log','pair')),
    funding uuid, pickup uuid, closed uuid, delivered boolean NOT NULL DEFAULT false,
    PRIMARY KEY(campaign,ticket),
    FOREIGN KEY(campaign,source) REFERENCES orun_parcel,
    FOREIGN KEY(campaign,destination) REFERENCES orun_parcel,
    FOREIGN KEY(campaign,ticket) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY(campaign,funding) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY(campaign,pickup) REFERENCES orun_parcel_load(campaign,pickup),
    FOREIGN KEY(campaign,closed) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED,
    CHECK(source<>destination),
    CHECK(pickup IS NULL OR funding IS NOT NULL),
    CHECK(NOT delivered OR (pickup IS NOT NULL AND closed IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS orun_depot_inbound
    ON orun_depot_order(campaign,keeper) WHERE closed IS NULL;
CREATE INDEX IF NOT EXISTS orun_depot_saw
    ON orun_depot_order(campaign,x,y,z) WHERE closed IS NULL;

-- Publication records are independent of terrain identity. No record on
-- a pre-70 save means that only the original inlet has been published.
CREATE TABLE IF NOT EXISTS orun_publication (
    campaign text NOT NULL REFERENCES orun_rooms(campaign) ON DELETE CASCADE,
    body text NOT NULL,
    revision integer NOT NULL,
    expansion uuid NOT NULL UNIQUE,
    package bytea NOT NULL,
    definition jsonb NOT NULL,
    prior_epoch bigint NOT NULL,
    prior_edit bigint NOT NULL,
    prior_tick bigint NOT NULL,
    published_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (campaign,body,revision)
);

-- One public tread, one transport slot. A finished trip retains the source
-- lot and installation revision so later salvage can return that exact pair.
CREATE TABLE IF NOT EXISTS orun_arch_freight (
    campaign text NOT NULL, operation uuid NOT NULL,
    site uuid NOT NULL, town integer NOT NULL, lot uuid NOT NULL,
    permit text NOT NULL, trip text NOT NULL,
    installed bigint, refunded text CHECK(refunded IN ('recall','permit','assignment','salvage')),
    finished boolean NOT NULL DEFAULT false,
    PRIMARY KEY (campaign,operation),
    UNIQUE (campaign,installed),
    FOREIGN KEY (campaign,operation) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY (campaign,lot) REFERENCES orun_mill_lot(campaign,lot),
    FOREIGN KEY (campaign,site) REFERENCES orun_mill_site(campaign,site),
    FOREIGN KEY (campaign,installed) REFERENCES orun_edits(campaign,revision),
    CHECK (NOT finished OR installed IS NOT NULL OR refunded IS NOT NULL),
    CHECK (refunded IS NULL OR (refunded='salvage')=(installed IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS orun_arch_trip ON orun_arch_freight(campaign) WHERE NOT finished;

-- Historical installations cost one common log. New ones may instead
-- reference one settlement shipment, with zero common timber recoverable.
DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='orun_plank'::regclass
                   AND conname='orun_arch_material') THEN
        ALTER TABLE orun_plank ADD COLUMN shipment uuid,
            DROP CONSTRAINT orun_plank_timber_check,
            ADD CONSTRAINT orun_arch_material CHECK (
                (shipment IS NULL AND timber=1) OR (shipment IS NOT NULL AND timber=0)
            ),
            ADD FOREIGN KEY (campaign,shipment) REFERENCES orun_arch_freight(campaign,operation);
    END IF;
END $$;

-- One optional district water right, issued to three existing settlements.
-- A single wheel can consume the work of the same wash only once. Its
-- through-flow is still available to downstream habitat.
CREATE UNIQUE INDEX IF NOT EXISTS orun_mill_address ON orun_mill_site(campaign,site,town);
CREATE TABLE IF NOT EXISTS orun_spring_route (
    campaign text PRIMARY KEY,
    intake integer NOT NULL, mill integer NOT NULL, farms integer NOT NULL,
    wheel uuid NOT NULL,
    CHECK(intake<>mill AND intake<>farms AND farms<>mill),
    FOREIGN KEY(campaign,intake) REFERENCES orun_settlement,
    FOREIGN KEY(campaign,farms) REFERENCES orun_settlement,
    FOREIGN KEY(campaign,wheel,mill) REFERENCES orun_mill_site(campaign,site,town)
);
ALTER TABLE orun_mill_cut ADD COLUMN IF NOT EXISTS river_end bigint CHECK(river_end>0);
-- Reassign the water right only after collecting the current batch.
CREATE UNIQUE INDEX IF NOT EXISTS orun_spring_site ON orun_spring_route(campaign,wheel);
ALTER TABLE orun_mill_cut ADD COLUMN IF NOT EXISTS river_site uuid
    GENERATED ALWAYS AS (CASE WHEN river_end IS NOT NULL THEN site END) STORED;
DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid='orun_mill_cut'::regclass
                   AND conname='orun_river_reservation') THEN
        ALTER TABLE orun_mill_cut ADD CONSTRAINT orun_river_reservation
            FOREIGN KEY (campaign,river_site) REFERENCES orun_spring_route(campaign,wheel);
    END IF;
END $$;
CREATE UNIQUE INDEX IF NOT EXISTS orun_spring_cut ON orun_mill_cut(campaign)
    WHERE river_end IS NOT NULL;
CREATE TABLE IF NOT EXISTS orun_spring_relief (
    campaign text NOT NULL, operation uuid NOT NULL, revision bigint NOT NULL,
    keeper uuid NOT NULL, lot uuid NOT NULL, town integer NOT NULL,
    PRIMARY KEY(campaign,operation),
    UNIQUE(campaign,revision),
    FOREIGN KEY(campaign,revision) REFERENCES orun_edits,
    FOREIGN KEY(campaign,operation) REFERENCES orun_mill_receipt(campaign,operation),
    FOREIGN KEY(campaign,town,keeper) REFERENCES orun_mill_bin,
    FOREIGN KEY(campaign,lot) REFERENCES orun_mill_lot
);
