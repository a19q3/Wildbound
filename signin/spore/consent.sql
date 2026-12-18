-- The issuer may review pending requests, but only the local operator
-- creates them from resolved transactions. Never accept a browser quote.
CREATE TABLE IF NOT EXISTS wb_pair_consent (
    request bytea PRIMARY KEY CHECK (octet_length(request)=32),
    issuer text NOT NULL,
    session_digest bytea NOT NULL,
    player uuid NOT NULL REFERENCES wb_player,
    asset uuid NOT NULL REFERENCES wb_assignment,
    generation bigint NOT NULL,
    revision bigint NOT NULL,
    terms_digest bytea NOT NULL CHECK (octet_length(terms_digest)=32),
    challenge text NOT NULL,
    expires timestamptz NOT NULL,
    approved_at timestamptz,
    consumed_by text,
    CHECK (consumed_by IS NULL OR approved_at IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS wb_pair_consent_expiry ON wb_pair_consent(expires) WHERE consumed_by IS NULL;

-- The operator can request one main-key witness. A message proof and
-- a transaction signature have separate verification and consumption.
ALTER TABLE wb_pair_consent ADD COLUMN IF NOT EXISTS packet jsonb;
ALTER TABLE wb_pair_consent ADD COLUMN IF NOT EXISTS witness text
    CHECK (witness IS NULL OR (packet IS NOT NULL AND approved_at IS NOT NULL));
-- Recreate the order from server terms after the external approval. No
-- bearer, browser request handle or client-supplied transaction is stored.
ALTER TABLE wb_pair_consent ADD COLUMN IF NOT EXISTS order_message text
    CHECK (order_message IS NULL OR packet IS NULL);
ALTER TABLE wb_pair_consent ADD COLUMN IF NOT EXISTS channel jsonb
    CHECK (channel IS NULL OR (order_message IS NULL AND
        (channel->>'phase' IN ('deposit','fee'))=(packet IS NOT NULL)));
