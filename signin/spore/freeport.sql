-- One entitlement per order. All ports consult this development schema.
CREATE TABLE wb_listing (
    id uuid PRIMARY KEY,
    asset uuid NOT NULL REFERENCES wb_pair,
    seller uuid NOT NULL REFERENCES wb_player,
    terms jsonb NOT NULL,
    expires timestamptz NOT NULL,
    version integer NOT NULL DEFAULT 1 CHECK (version>0),
    status text NOT NULL DEFAULT 'open' CHECK (status IN
        ('open','held','settling','sold','expired','cancelled','invalidated')),
    buyer uuid REFERENCES wb_player CHECK (buyer<>seller),
    wallet text,
    held_until timestamptz CHECK (held_until<=expires),
    funding text UNIQUE,
    unsigned jsonb,
    CHECK ((funding IS NULL)=(unsigned IS NULL)),
    settlement text UNIQUE REFERENCES wb_pair_step(txid),
    CHECK ((status IN ('held','settling','sold'))=(buyer IS NOT NULL)),
    CHECK ((buyer IS NULL)=(wallet IS NULL)),
    CHECK ((status='held')=(held_until IS NOT NULL)),
    CHECK ((status IN ('settling','sold'))=(funding IS NOT NULL)),
    CHECK ((status='sold')=(settlement IS NOT NULL))
);
CREATE UNIQUE INDEX wb_listing_active ON wb_listing(asset)
    WHERE status IN ('open','held','settling');

-- Retain the signed actions even if a hold lapses or the seller relists.
CREATE TABLE wb_listing_action (
    listing uuid NOT NULL REFERENCES wb_listing,
    version integer NOT NULL,
    digest text NOT NULL UNIQUE,
    message text NOT NULL,
    signature text NOT NULL,
    PRIMARY KEY(listing,version)
);
