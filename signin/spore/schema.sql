-- Installed only in the operator's disposable development schema.
-- The permanent UUID and the unique native Type are different namespaces.
CREATE TABLE wb_pair (
    asset uuid PRIMARY KEY REFERENCES wb_assignment,
    nonce uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    genesis text NOT NULL,
    contracts jsonb NOT NULL,
    birth jsonb NOT NULL,
    players uuid[] NOT NULL,
    wallets text[] NOT NULL,
    CHECK (cardinality(players)=cardinality(wallets) AND array_position(players,NULL) IS NULL
        AND array_position(wallets,NULL) IS NULL AND
        ((cardinality(players)=1 AND contracts->>'profile'='MORPHMX2' AND head<=0)
         OR (cardinality(players)=2 AND players[1]<>players[2] AND wallets[1]<>wallets[2]))),
    head integer NOT NULL DEFAULT -1 CHECK (head BETWEEN -1 AND 3),
    cycle integer NOT NULL DEFAULT 0 CHECK (cycle>=0),
    resume jsonb,
    CHECK ((cycle=0)=(resume IS NULL)),
    quarantined boolean NOT NULL DEFAULT false,
    agreement jsonb,
    work jsonb,
    shift jsonb,
    progress jsonb
);

-- Write the signed body before the first broadcast. A timeout never
-- releases the reservation or authorises a different mint.
CREATE TABLE wb_pair_step (
    asset uuid NOT NULL REFERENCES wb_pair,
    cycle integer NOT NULL DEFAULT 0 CHECK (cycle>=0),
    CHECK (cycle=0 OR seq>0),
    seq integer NOT NULL CHECK (seq BETWEEN 0 AND 3),
    txid text NOT NULL UNIQUE,
    body jsonb NOT NULL,
    terms text NOT NULL,
    signatures jsonb NOT NULL,
    resolved jsonb,
    block_hash text,
    height bigint,
    agreement jsonb,
    PRIMARY KEY(asset,cycle,seq),
    CHECK ((block_hash IS NULL)=(height IS NULL))
);
CREATE TABLE wb_pair_orphan (
    txid text NOT NULL REFERENCES wb_pair_step(txid),
    block_hash text NOT NULL,
    height bigint NOT NULL,
    PRIMARY KEY(txid,block_hash)
);
