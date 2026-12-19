-- Listed worlds share the native character transaction domain.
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
    suspended_at timestamptz,
    publisher text,
    official boolean NOT NULL DEFAULT false,
    home_tick_base bigint NOT NULL DEFAULT 0,
    yard text,
    hand_reserves text,
    drawing text,
    wedge_id text,
    spring_sill text,
    spring_away timestamptz,
    habitat text,
    dew text,
    carrier_manifest bytea,
    pulse_ms bigint NOT NULL DEFAULT 0,
    sight_ms bigint CHECK (sight_ms >= 0),
    answer_ms bigint CHECK (answer_ms >= 0),
    pump_since bigint NOT NULL DEFAULT 0,
    pump_stage text NOT NULL DEFAULT 'running',
    pump_notes integer NOT NULL DEFAULT 0,
    tank_full boolean NOT NULL DEFAULT false,
    tank_braced boolean NOT NULL DEFAULT false,
    chart text,
    director text
);
CREATE TABLE IF NOT EXISTS orun_range (
    campaign text NOT NULL REFERENCES orun_rooms(campaign) ON DELETE CASCADE,
    sector text NOT NULL,
    herd text NOT NULL,
    PRIMARY KEY (campaign,sector)
);
CREATE TABLE IF NOT EXISTS orun_edits (
    campaign text REFERENCES orun_rooms,
    revision bigint NOT NULL,
    resource text NOT NULL,
    actor text NOT NULL,
    command_id text NOT NULL,
    epoch bigint NOT NULL,
    PRIMARY KEY (campaign, revision),
    UNIQUE (campaign, actor, command_id),
    carrier_request text
);
-- Permanent outcomes at the Spring Cut joint. Keep work references even
-- after the crew leaves. The public report contains no account identifiers.
CREATE TABLE IF NOT EXISTS orun_spring_restoration (
    campaign text NOT NULL REFERENCES orun_rooms,
    incident bigint NOT NULL CHECK (incident > 0),
    outcome jsonb NOT NULL,
    lessons jsonb NOT NULL,
    support bigint, dredge bigint, siphon bigint,
    resolved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY(campaign,incident),
    FOREIGN KEY(campaign,support) REFERENCES orun_edits,
    FOREIGN KEY(campaign,dredge) REFERENCES orun_edits,
    FOREIGN KEY(campaign,siphon) REFERENCES orun_edits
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
    PRIMARY KEY (campaign, item),
    fill_limit bigint
    CHECK (fill_limit IS NULL OR (item='fill' AND quantity<=fill_limit)),
    passage_hold bigint NOT NULL DEFAULT 0
    CHECK (passage_hold >= 0 AND (passage_hold=0 OR item='fill')
           AND (fill_limit IS NULL OR passage_hold<=fill_limit-quantity))
);
CREATE TABLE IF NOT EXISTS orun_receipts (
    campaign text REFERENCES orun_rooms,
    actor text NOT NULL,
    command_id text NOT NULL,
    digest bytea NOT NULL,
    revision bigint NOT NULL,
    result text NOT NULL CHECK (result IN ('felled','stale','opened','closed','fitted','salvaged','pair_returned','arch_booked','need_timber','filled','spilled','watered','dug','backfilled','excavated','packed','founded','decked','built','pressed','split_tiles','harvest_logs','harvest_reeds','twisted','sawing','boards_ready','need_boards','need_cord','need_reeds','need_post','need_stair','working','collect_first','made_gutters','pressed_clay','charring','firing','charred','fired','need_gutter','need_sleeve','need_coal','need_clay','need_can','need_vent','open_top','smelting','smelted','bent_elbow','fitted_valve','opened_valve','closed_valve','need_ore','need_blank','need_elbow','queued','stocking','stopped','collected','order_active','priority_changed','reserves_changed','shutters_closed','shutters_open','need_spillway','need_dry_saw','saw_powered','plan_saved','plan_pinned','plan_lifted','refitted','need_brick','need_shingle','need_pier','need_span','need_roof_seat','need_base','need_loft','reclaimed','need_fill','ordered','store_full','tank_built','tank_lifted','tank_filled','tank_watered','tank_drained','tank_packed','sill_cleared','sill_paid','sill_tended')),
    PRIMARY KEY (campaign, actor, command_id)
);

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
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits,
    completed boolean NOT NULL DEFAULT false
);

-- The first full watering is still evidence after both beds dry.

-- Each set bit represents one removed block held beside its original cut.
-- Backfill only returns that block. No native inventory is issued.
CREATE TABLE IF NOT EXISTS orun_gallery (
    campaign text PRIMARY KEY,
    revision bigint NOT NULL,
    openings bigint NOT NULL CHECK (openings >= 0 AND openings < (1::bigint << 36)),
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits,
    mined bigint NOT NULL DEFAULT 0
    CHECK (mined >= 0 AND mined < (1::bigint << 36))
);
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
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits,
    brick_delta smallint NOT NULL DEFAULT 0,
    shingle_delta smallint NOT NULL DEFAULT 0,
    bill jsonb NOT NULL,
    recipe text,
    CONSTRAINT orun_work_bill CHECK (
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
)
);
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
    FOREIGN KEY (campaign,delivered) REFERENCES orun_edits,
    CONSTRAINT orun_freight_item_check CHECK (item IN ('board','charcoal','sleeve','blank','cord'))
);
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
    FOREIGN KEY (campaign,revision) REFERENCES orun_work ON DELETE CASCADE,
    service_revision bigint CHECK (service_revision > revision),
    FOREIGN KEY (campaign,service_revision) REFERENCES orun_edits,
    blocked boolean NOT NULL DEFAULT false,
    production text,
    mill smallint
    CHECK (mill IS NULL OR (mill BETWEEN 0 AND 3 AND recipe='split.v1' AND units>0))
);
CREATE INDEX IF NOT EXISTS orun_production ON orun_cycle(campaign,x,y,z)
    WHERE production IS NOT NULL;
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
        OR (origin IN ('pelagos','mordane') AND destination='orun' AND fare=0)),
    deck text NOT NULL DEFAULT 'none'
    CONSTRAINT orun_passage_deck CHECK (deck='none' OR (origin='orun' AND deck='packed')
           OR (origin='pelagos' AND deck IN ('unused','salvaged','left')))
);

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
    pack_animal uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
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
    FOREIGN KEY(campaign,town) REFERENCES orun_settlement,
    draw_until timestamptz
);
CREATE TABLE IF NOT EXISTS orun_mill_bin (
    campaign text NOT NULL,
    town integer NOT NULL CHECK (town > 0),
    keeper uuid NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    revision bigint NOT NULL DEFAULT 0,
    allowance integer NOT NULL DEFAULT 0 CHECK (allowance >= 0),
    PRIMARY KEY(campaign,town,keeper),
    FOREIGN KEY(campaign,town) REFERENCES orun_settlement
);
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
    entered integer NOT NULL,
    cut_from uuid,
    CHECK (cut_from IS NULL OR (boards AND cut_from <> lot)),
    FOREIGN KEY (campaign,cut_from) REFERENCES orun_mill_lot(campaign,lot),
    UNIQUE (campaign,cut_from),
    PRIMARY KEY(campaign,lot),
    UNIQUE(campaign,origin,piece),
    FOREIGN KEY(campaign,town,keeper) REFERENCES orun_mill_bin,
    FOREIGN KEY(campaign,origin) REFERENCES orun_mill_receipt(campaign,operation) DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY(campaign,spent_by) REFERENCES orun_mill_receipt(campaign,operation) DEFERRABLE INITIALLY DEFERRED
);
CREATE INDEX IF NOT EXISTS orun_mill_available ON orun_mill_lot(campaign,town,keeper,boards,lot)
    WHERE spent_by IS NULL;
-- Packing takes one lot out of circulation until that exact dispatch
-- returns. Repacking the same lot always issues another receipt.
CREATE TABLE IF NOT EXISTS orun_mill_shipment (
    campaign text NOT NULL,
    dispatch uuid NOT NULL,
    lot uuid NOT NULL,
    departure integer NOT NULL,
    arrival uuid,
    destination integer,
    PRIMARY KEY(campaign,dispatch),
    UNIQUE(campaign,arrival),
    CHECK ((arrival IS NULL) = (destination IS NULL)),
    FOREIGN KEY(campaign,lot) REFERENCES orun_mill_lot,
    FOREIGN KEY(campaign,dispatch) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY(campaign,arrival) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED
);
CREATE UNIQUE INDEX IF NOT EXISTS orun_mill_away ON orun_mill_shipment(campaign,lot)
    WHERE arrival IS NULL;
CREATE INDEX IF NOT EXISTS orun_mill_delivered ON orun_mill_shipment(campaign,lot)
    WHERE arrival IS NOT NULL;
-- A paid cut reserves the rack and destination through restart. Its
-- deadline is absolute. No per-observer simulation or second debit.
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
    FOREIGN KEY(campaign,town) REFERENCES orun_settlement,
    shop jsonb NOT NULL DEFAULT '{}',
    next_cut bigint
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
        DEFERRABLE INITIALLY DEFERRED,
    project uuid
);
-- Null project denotes a loose log. A dedicated kit can only be
-- returned to its own staging area or fitted to the reserved socket.
CREATE UNIQUE INDEX IF NOT EXISTS orun_parcel_kit ON orun_parcel_load(campaign,project)
    WHERE delivery IS NULL AND project IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS orun_parcel_carrying ON orun_parcel_load(campaign,carrier)
    WHERE delivery IS NULL;

-- A resident's delivered log backs one named roof panel. A new job
-- never inherits an old pledge. Unclaimed logs remain withdrawable.
CREATE TABLE IF NOT EXISTS orun_roof_bid (
    campaign text NOT NULL, ticket uuid NOT NULL, sponsor uuid NOT NULL,
    job uuid NOT NULL, roof jsonb NOT NULL,
    closed uuid, paid boolean NOT NULL DEFAULT false,
    PRIMARY KEY(campaign,ticket),
    UNIQUE(campaign,closed),
    FOREIGN KEY(campaign,ticket) REFERENCES orun_parcel_load(campaign,delivery),
    FOREIGN KEY(campaign,closed) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED,
    CHECK(NOT paid OR closed IS NOT NULL)
);
CREATE UNIQUE INDEX IF NOT EXISTS orun_roof_funding ON orun_roof_bid(campaign,job,(roof->>'bit'))
    WHERE closed IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS orun_roof_sponsor ON orun_roof_bid(campaign,sponsor)
    WHERE closed IS NULL;
-- The carrier retains their cord until the exchange succeeds. Other
-- carriers may still supply the same job if someone goes offline.
CREATE TABLE IF NOT EXISTS orun_roof_bundle (
    campaign text NOT NULL, pickup uuid NOT NULL, ticket uuid NOT NULL,
    PRIMARY KEY(campaign,pickup),
    FOREIGN KEY(campaign,pickup) REFERENCES orun_parcel_load,
    FOREIGN KEY(campaign,ticket) REFERENCES orun_roof_bid
);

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

-- Local successors, including excavated air, mask the public cell.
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
    item text NOT NULL CHECK(item IN ('log','pair','reeds','cord')),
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
CREATE INDEX IF NOT EXISTS orun_depot_demand
    ON orun_depot_order(campaign,source) WHERE closed IS NULL AND funding IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS orun_depot_inbound
    ON orun_depot_order(campaign,keeper) WHERE closed IS NULL;
CREATE INDEX IF NOT EXISTS orun_depot_station
    ON orun_depot_order(campaign,x,y,z) WHERE closed IS NULL;

-- Every world publishes its initial extent and current package together.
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
    permit text NOT NULL, trip text NOT NULL, manifest text NOT NULL,
    installed bigint, fitted_at timestamptz,
    refunded text CHECK(refunded IN ('recall','permit','assignment','salvage')),
    CHECK ((installed IS NULL)=(fitted_at IS NULL)),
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

-- A public tread returns either one common log or the specific shipment.
CREATE TABLE IF NOT EXISTS orun_plank (
    campaign text PRIMARY KEY,
    revision bigint NOT NULL,
    timber bigint NOT NULL,
    shipment uuid,
    CONSTRAINT orun_arch_material CHECK (
        (shipment IS NULL AND timber=1) OR (shipment IS NOT NULL AND timber=0)
    ),
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits,
    FOREIGN KEY (campaign,shipment) REFERENCES orun_arch_freight(campaign,operation)
);

-- One optional district water right, issued to three existing settlements.
-- A single wheel can consume the work of the same wash only once. Its
-- through-flow is still available to downstream habitat.
CREATE UNIQUE INDEX IF NOT EXISTS orun_mill_address ON orun_mill_site(campaign,site,town);
CREATE TABLE IF NOT EXISTS orun_spring_route (
    campaign text PRIMARY KEY,
    intake integer NOT NULL, mill integer NOT NULL, farms integer NOT NULL,
    wheel uuid NOT NULL, outfall uuid NOT NULL,
    CHECK(intake<>mill AND intake<>farms AND farms<>mill),
    UNIQUE(campaign,wheel,intake,farms),
    FOREIGN KEY(campaign,intake) REFERENCES orun_settlement,
    FOREIGN KEY(campaign,farms) REFERENCES orun_settlement,
    FOREIGN KEY(campaign,wheel,mill) REFERENCES orun_mill_site(campaign,site,town),
    FOREIGN KEY(campaign,outfall,farms) REFERENCES orun_mill_site(campaign,site,town)
);
CREATE UNIQUE INDEX IF NOT EXISTS orun_spring_site ON orun_spring_route(campaign,wheel);
-- Draft seats expire with their survey grant or after ten minutes. Once
-- all three stewards sign, closing the resident route clears its seats.
-- Operator routes have no live signatures.
CREATE TABLE IF NOT EXISTS orun_spring_signature (
    campaign text NOT NULL, bank smallint NOT NULL CHECK(bank BETWEEN 0 AND 2),
    site uuid NOT NULL, operation uuid NOT NULL, grant_id uuid NOT NULL,
    expires_at timestamptz NOT NULL DEFAULT (clock_timestamp() + interval '10 minutes'),
    live_wheel uuid,
    PRIMARY KEY(campaign,bank),
    UNIQUE(campaign,site),
    UNIQUE(campaign,operation),
    FOREIGN KEY(campaign,site) REFERENCES orun_timber_plot,
    FOREIGN KEY(campaign,operation) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY(campaign,live_wheel) REFERENCES orun_spring_route(campaign,wheel) ON DELETE CASCADE
);
-- Collect the active batch before changing the right.
CREATE TABLE IF NOT EXISTS orun_mill_cut (
    campaign text NOT NULL, site uuid NOT NULL, town integer NOT NULL,
    keeper uuid NOT NULL, operation uuid NOT NULL,
    -- A meter drives the wheel until an explicit handoff. Its original
    -- target stays attached to the paid batch through collection.
    cycle jsonb, river_end bigint CHECK(river_end>0),
    uncoupled_by uuid, stopped_at bigint,
    CHECK((river_end IS NULL AND cycle IS NOT NULL AND uncoupled_by IS NULL)
       OR (river_end IS NOT NULL AND ((cycle IS NULL) = (uncoupled_by IS NULL)))),
    CHECK((uncoupled_by IS NULL) = (stopped_at IS NULL)),
    CHECK(stopped_at IS NULL OR (stopped_at >= 0 AND stopped_at < river_end)),
    FOREIGN KEY(campaign,uncoupled_by) REFERENCES orun_mill_receipt(campaign,operation)
        DEFERRABLE INITIALLY DEFERRED,
    river_site uuid GENERATED ALWAYS AS (CASE WHEN river_end IS NOT NULL THEN site END) STORED,
    PRIMARY KEY(campaign,site),
    FOREIGN KEY(campaign,site) REFERENCES orun_mill_site,
    FOREIGN KEY(campaign,town,keeper) REFERENCES orun_mill_bin,
    FOREIGN KEY(campaign,operation) REFERENCES orun_mill_receipt(campaign,operation) DEFERRABLE INITIALLY DEFERRED,
    CONSTRAINT orun_river_reservation FOREIGN KEY (campaign,river_site) REFERENCES orun_spring_route(campaign,wheel)
);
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

-- A finished public river cut creates one sale opportunity for its exact pair.
-- Keep the original reach even if operators later move the water right.
CREATE TABLE IF NOT EXISTS orun_spring_batch (
    campaign text NOT NULL, cut uuid NOT NULL, boards uuid NOT NULL,
    intake integer NOT NULL, farms integer NOT NULL, wheel uuid NOT NULL,
    collected_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY(campaign,cut),
    UNIQUE(campaign,boards),
    FOREIGN KEY(campaign,cut) REFERENCES orun_mill_receipt(campaign,operation),
    FOREIGN KEY(campaign,boards) REFERENCES orun_mill_lot,
    FOREIGN KEY(campaign,intake) REFERENCES orun_settlement,
    FOREIGN KEY(campaign,farms) REFERENCES orun_settlement,
    FOREIGN KEY(campaign,wheel) REFERENCES orun_mill_site
);
CREATE INDEX IF NOT EXISTS orun_spring_ready ON orun_spring_batch
    (campaign,wheel,intake,farms,collected_at,cut);

-- The farm buys a pair at the wheel or upstream. Demand refers to the
-- original cut or to the purchase receipt for the installed bridge pair.
-- One to three logs and a pair are sealed with the charter receipt until handoff.
-- Only a live journey holds the route. A recall leaves the history intact.
CREATE TABLE IF NOT EXISTS orun_spring_freight (
    campaign text NOT NULL, operation uuid NOT NULL, demand uuid NOT NULL,
    wheel uuid NOT NULL, intake integer NOT NULL, farms integer NOT NULL,
    supplier integer NOT NULL, source uuid NOT NULL, destination uuid NOT NULL,
    log_a uuid NOT NULL, log_b uuid, log_c uuid, boards uuid NOT NULL,
    journey jsonb NOT NULL,
    booked_ms bigint NOT NULL, step_ms bigint NOT NULL,
    loaded_ms bigint, traded_ms bigint, closed_ms bigint,
    live_wheel uuid GENERATED ALWAYS AS (CASE WHEN closed_ms IS NULL THEN wheel END) STORED,
    PRIMARY KEY(campaign,operation),
    CHECK(log_c IS NULL OR log_b IS NOT NULL),
    CHECK(log_a<>log_b AND log_a<>log_c AND log_b<>log_c),
    CHECK(log_a<>boards AND log_b<>boards AND log_c<>boards),
    CHECK(step_ms>=booked_ms AND (loaded_ms IS NULL OR loaded_ms BETWEEN booked_ms AND step_ms)),
    CHECK(traded_ms IS NULL OR (loaded_ms IS NOT NULL AND traded_ms BETWEEN loaded_ms AND step_ms)),
    CHECK(closed_ms IS NULL OR closed_ms=step_ms),
    FOREIGN KEY(campaign,operation) REFERENCES orun_mill_receipt(campaign,operation) DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY(campaign,demand) REFERENCES orun_mill_receipt(campaign,operation),
    FOREIGN KEY(campaign,live_wheel,intake,farms) REFERENCES orun_spring_route(campaign,wheel,intake,farms),
    CHECK ((supplier=intake AND source<>wheel) OR (supplier<>intake AND source=wheel)),
    FOREIGN KEY(campaign,source,supplier) REFERENCES orun_mill_site(campaign,site,town),
    FOREIGN KEY(campaign,destination,farms) REFERENCES orun_mill_site(campaign,site,town),
    FOREIGN KEY(campaign,log_a) REFERENCES orun_mill_lot,
    FOREIGN KEY(campaign,log_b) REFERENCES orun_mill_lot,
    FOREIGN KEY(campaign,log_c) REFERENCES orun_mill_lot,
    FOREIGN KEY(campaign,boards) REFERENCES orun_mill_lot
);
CREATE UNIQUE INDEX IF NOT EXISTS orun_spring_away ON orun_spring_freight(campaign)
    WHERE closed_ms IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS orun_spring_purchase ON orun_spring_freight(campaign,demand)
    WHERE traded_ms IS NOT NULL;

-- One repair payment per interrupted order, even if a recalled charter is reissued.
-- Keep the two public edits and the actual log, independent of later salvage.
CREATE TABLE IF NOT EXISTS orun_spring_repair (
    campaign text NOT NULL, operation uuid NOT NULL, demand uuid NOT NULL,
    damage bigint NOT NULL, revision bigint NOT NULL CHECK(revision>damage),
    keeper uuid NOT NULL, town integer NOT NULL, lot uuid NOT NULL,
    PRIMARY KEY(campaign,demand),
    UNIQUE(campaign,operation),
    UNIQUE(campaign,revision),
    FOREIGN KEY(campaign,operation) REFERENCES orun_spring_freight,
    FOREIGN KEY(campaign,demand) REFERENCES orun_mill_receipt(campaign,operation),
    FOREIGN KEY(campaign,damage) REFERENCES orun_work,
    FOREIGN KEY(campaign,revision) REFERENCES orun_work,
    FOREIGN KEY(campaign,town,keeper) REFERENCES orun_mill_bin,
    FOREIGN KEY(campaign,lot) REFERENCES orun_mill_lot
);

-- One purchase per original receipt (wheel cut or sale of a fitted pair), whether a resident
-- brought the boards or the settlement sent its carrier. Keep the actual
-- pair so a later contribution can be distinguished from reserved stock.
CREATE TABLE IF NOT EXISTS orun_spring_sale (
    campaign text NOT NULL, demand uuid NOT NULL, operation uuid NOT NULL,
    intake integer NOT NULL, farms integer NOT NULL, wheel uuid NOT NULL,
    boards uuid NOT NULL, price smallint NOT NULL CHECK (price BETWEEN 1 AND 3),
    delivered_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY(campaign,demand),
    UNIQUE(campaign,operation),
    FOREIGN KEY(campaign,demand) REFERENCES orun_mill_receipt(campaign,operation),
    FOREIGN KEY(campaign,operation) REFERENCES orun_mill_receipt(campaign,operation) DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY(campaign,boards) REFERENCES orun_mill_lot,
    FOREIGN KEY(campaign,farms) REFERENCES orun_settlement,
    FOREIGN KEY(campaign,intake) REFERENCES orun_settlement,
    FOREIGN KEY(campaign,wheel) REFERENCES orun_mill_site
);
CREATE INDEX IF NOT EXISTS orun_spring_deliveries ON orun_spring_sale
    (campaign,wheel,intake,farms,delivered_at DESC);

-- Only changes at the living joint enter the rescue ledger. Account and
-- keeper identities remain server side. Edit numbers are causal witnesses.
CREATE TABLE IF NOT EXISTS orun_spring_effort (
    campaign text NOT NULL, revision bigint NOT NULL,
    incident bigint NOT NULL, player uuid NOT NULL, keeper bigint,
    harm boolean NOT NULL,
    PRIMARY KEY (campaign,revision),
    FOREIGN KEY (campaign,revision) REFERENCES orun_edits
);
CREATE INDEX IF NOT EXISTS orun_spring_harm ON orun_spring_effort(campaign,incident,player)
    WHERE harm;

-- The three measured methods bound the number of intents to three per
-- incident. Each component uses (grant_id, component) as its durable key.
CREATE TABLE IF NOT EXISTS orun_rescue_grant (
    campaign text NOT NULL, incident bigint NOT NULL, player uuid NOT NULL,
    family text NOT NULL, body text NOT NULL, policy integer NOT NULL,
    keeper bigint NOT NULL, grant_id uuid NOT NULL DEFAULT gen_random_uuid(),
    work bigint NOT NULL, method text NOT NULL CHECK(method IN ('support','dredge','siphon')),
    xp integer NOT NULL CHECK(xp > 0), xp_at timestamptz,
    stamp_at timestamptz NOT NULL, supplies text NOT NULL, consumed bigint,
    cue text NOT NULL, activated boolean NOT NULL DEFAULT false,
    PRIMARY KEY(campaign,incident,player,family),
    UNIQUE(campaign,grant_id), UNIQUE(campaign,consumed),
    FOREIGN KEY(campaign,incident) REFERENCES orun_spring_restoration,
    FOREIGN KEY(campaign,work) REFERENCES orun_spring_effort,
    FOREIGN KEY(campaign,consumed) REFERENCES orun_edits DEFERRABLE INITIALLY DEFERRED
);
CREATE INDEX IF NOT EXISTS orun_rescue_keeper ON orun_rescue_grant(campaign,keeper,incident);
CREATE INDEX IF NOT EXISTS orun_rescue_waiting ON orun_rescue_grant(campaign,keeper,incident)
    WHERE xp_at IS NULL;

-- At most one clock per account and effect. Only its named keeper gets the
-- response. Reaping this index never reopens a paid incident.
CREATE TABLE IF NOT EXISTS orun_response (
    campaign text NOT NULL, body text NOT NULL, cue text NOT NULL,
    player uuid NOT NULL, keeper bigint NOT NULL, grant_id uuid NOT NULL,
    starts timestamptz NOT NULL, expires timestamptz NOT NULL,
    PRIMARY KEY(campaign,body,cue,player),
    FOREIGN KEY(campaign,grant_id) REFERENCES orun_rescue_grant(campaign,grant_id),
    CHECK(expires - starts = interval '604800 seconds')
);
CREATE INDEX IF NOT EXISTS orun_response_expiry ON orun_response(campaign,expires);
