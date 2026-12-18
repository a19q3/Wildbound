-- Input choices are not signatures. Keep the selected outpoints bound to
-- one hold until it lapses, or to the one spend pinned for that hold.
CREATE TABLE wb_wallet_input (
    listing uuid NOT NULL REFERENCES wb_listing,
    match text NOT NULL REFERENCES wb_listing_action(digest),
    player uuid NOT NULL REFERENCES wb_player,
    kind text NOT NULL CHECK (kind IN ('deposit','fund_fee','close_fee')),
    point jsonb NOT NULL UNIQUE,
    capacity bigint NOT NULL CHECK (capacity >= 6301000000),
    PRIMARY KEY(match,player,kind)
);
