-- Separate opt-in devnet ledger. Authentication and free worlds never install it.
-- The worker owns the channel configuration, including its price and peer binding.
CREATE TABLE IF NOT EXISTS wb_station_channel (
    context text PRIMARY KEY,
    channel text NOT NULL,
    genesis text NOT NULL,
    payer uuid NOT NULL REFERENCES wb_player,
    recipient text NOT NULL,
    issuer text NOT NULL,
    wallet text NOT NULL,
    peer text NOT NULL,
    price bigint NOT NULL CHECK (price>0),
    available bigint NOT NULL CHECK (available>=0),
    state_number bigint NOT NULL CHECK (state_number>=1),
    previous text NOT NULL,
    ready_until timestamptz NOT NULL,
    disputed boolean NOT NULL DEFAULT false,
    UNIQUE(context,payer)
);
-- Separate pantry and slot. Pods already in the free garden are never pledged.
CREATE TABLE IF NOT EXISTS wb_station_stock (
    campaign text PRIMARY KEY REFERENCES wb_home,
    pods integer NOT NULL CHECK (pods>=0),
    held integer NOT NULL DEFAULT 0 CHECK (held>=0 AND held<=pods),
    revision bigint NOT NULL DEFAULT 1 CHECK (revision>0)
);
CREATE TABLE IF NOT EXISTS wb_station_order (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    payer uuid NOT NULL,
    campaign text NOT NULL REFERENCES wb_station_stock,
    request uuid NOT NULL,
    digest text NOT NULL CHECK (length(digest)=64),
    context text NOT NULL,
    terms jsonb NOT NULL,
    shannons bigint NOT NULL CHECK (shannons>0),
    created timestamptz NOT NULL DEFAULT clock_timestamp(),
    phase text NOT NULL DEFAULT 'creating'
        CHECK (phase IN ('creating','quoted','pending','unresolved','released',
                         'credited','obligation','delivered','refunding','refunded')),
    invoice text UNIQUE,
    payment_hash text UNIQUE,
    approved timestamptz,
    reason text,
    UNIQUE(payer,request),
    UNIQUE(id,campaign),
    UNIQUE(id,invoice),
    FOREIGN KEY(context,payer) REFERENCES wb_station_channel(context,payer),
    CHECK ((invoice IS NULL)=(payment_hash IS NULL)),
    CHECK (approved IS NULL OR (invoice IS NOT NULL AND approved>=created
                                  AND approved<created+interval '180 seconds'))
);
CREATE UNIQUE INDEX IF NOT EXISTS wb_station_one_payer ON wb_station_order(payer)
    WHERE phase IN ('creating','quoted','pending','unresolved','credited');
CREATE UNIQUE INDEX IF NOT EXISTS wb_station_one_home ON wb_station_order(campaign)
    WHERE phase IN ('creating','quoted','pending','unresolved','credited');
CREATE INDEX IF NOT EXISTS wb_station_history ON wb_station_order(payer,created);
CREATE TABLE IF NOT EXISTS wb_station_hold (
    id uuid PRIMARY KEY REFERENCES wb_station_order,
    day_parent uuid NOT NULL REFERENCES wb_assignment,
    mist_parent uuid NOT NULL REFERENCES wb_assignment,
    day_revision bigint NOT NULL,
    mist_revision bigint NOT NULL,
    stock_revision bigint NOT NULL,
    pods smallint NOT NULL CHECK (pods=2),
    version bigint NOT NULL DEFAULT 1 CHECK (version>0),
    status text NOT NULL DEFAULT 'held' CHECK (status IN ('held','consumed','released')),
    CHECK (day_parent<>mist_parent)
);
-- A payment event can be observed many times. A signed transition can pay for
-- only one order, even if another invoice has the same recipient and price.
CREATE TABLE IF NOT EXISTS wb_station_event (
    event text PRIMARY KEY,
    id uuid NOT NULL,
    invoice text NOT NULL,
    source text NOT NULL,
    revision bigint NOT NULL CHECK (revision>0),
    cursor_id text NOT NULL,
    UNIQUE(source,cursor_id),
    FOREIGN KEY(id,invoice) REFERENCES wb_station_order(id,invoice)
);
CREATE TABLE IF NOT EXISTS wb_station_credit (
    id uuid PRIMARY KEY REFERENCES wb_station_order,
    event text NOT NULL UNIQUE REFERENCES wb_station_event,
    evidence text NOT NULL UNIQUE,
    context text NOT NULL REFERENCES wb_station_channel,
    state_number bigint NOT NULL,
    received timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE(context,state_number)
);
CREATE TABLE IF NOT EXISTS wb_station_job (
    id uuid PRIMARY KEY REFERENCES wb_station_credit,
    campaign text NOT NULL,
    seed uuid NOT NULL DEFAULT gen_random_uuid(),
    started timestamptz NOT NULL,
    finish timestamptz NOT NULL CHECK(finish>started),
    child uuid UNIQUE REFERENCES wb_origin,
    failure text,
    FOREIGN KEY(id,campaign) REFERENCES wb_station_order(id,campaign),
    CHECK (failure IS NULL OR child IS NULL)
);
CREATE UNIQUE INDEX IF NOT EXISTS wb_station_slot ON wb_station_job(campaign)
    WHERE child IS NULL AND failure IS NULL;
CREATE TABLE IF NOT EXISTS wb_station_refund (
    id uuid PRIMARY KEY REFERENCES wb_station_credit,
    failed_job uuid REFERENCES wb_station_job,
    approval_ref text NOT NULL UNIQUE,
    requested timestamptz NOT NULL DEFAULT clock_timestamp(),
    reverse_evidence text UNIQUE,
    confirmed timestamptz,
    CHECK (failed_job IS NULL OR failed_job=id),
    CHECK ((reverse_evidence IS NULL)=(confirmed IS NULL))
);

CREATE TABLE IF NOT EXISTS wb_station_outbox (
    ticket uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    id uuid NOT NULL REFERENCES wb_station_order,
    action text NOT NULL,
    enqueued timestamptz NOT NULL DEFAULT clock_timestamp(),
    claim uuid,
    until_at timestamptz,
    done timestamptz,
    UNIQUE(id,action)
);
CREATE INDEX IF NOT EXISTS wb_station_work ON wb_station_outbox(enqueued) WHERE done IS NULL;
CREATE OR REPLACE FUNCTION wb_station_wake() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM pg_notify('wb_station_wake',NEW.ticket::text);
    RETURN NEW;
END
$$;
CREATE OR REPLACE TRIGGER wb_station_notification AFTER INSERT ON wb_station_outbox
    FOR EACH ROW EXECUTE FUNCTION wb_station_wake();

-- All amounts are shannons. Liquidity is the independent balance observation in
-- wb_station_channel. Reversed services stay in the original credit-day cohort.
CREATE OR REPLACE VIEW wb_station_reconciliation AS
SELECT (c.received AT TIME ZONE 'UTC')::date AS day,o.context,'ckb'::text AS asset,
    sum(o.shannons) AS incoming,
    sum(CASE WHEN j.id IS NOT NULL AND j.failure IS NULL THEN o.shannons ELSE 0 END) AS earned,
    sum(CASE WHEN r.confirmed IS NOT NULL THEN o.shannons ELSE 0 END) AS reversed,
    sum(CASE WHEN (j.id IS NULL OR j.failure IS NOT NULL) AND r.confirmed IS NULL
        THEN o.shannons ELSE 0 END) AS outstanding
FROM wb_station_credit c JOIN wb_station_order o USING(id)
LEFT JOIN wb_station_job j USING(id) LEFT JOIN wb_station_refund r USING(id)
GROUP BY 1,2;
