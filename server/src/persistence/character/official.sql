-- These keys use the same persistent world as the material ledger. A
-- process, address or work queue is never part of an item's identity.
CREATE TABLE IF NOT EXISTS wb_keeper_store (
    campaign text PRIMARY KEY REFERENCES orun_rooms,
    next_entity bigint NOT NULL CHECK (next_entity > 1),
    source_version integer,
    imported_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE TABLE IF NOT EXISTS wb_keeper_import (
    campaign text REFERENCES wb_keeper_store,
    character_id bigint NOT NULL,
    player uuid NOT NULL,
    item_count bigint NOT NULL,
    units bigint NOT NULL,
    PRIMARY KEY (campaign, character_id)
);
CREATE TABLE IF NOT EXISTS wb_keeper_prior (
    campaign text REFERENCES wb_keeper_store,
    player uuid NOT NULL,
    PRIMARY KEY (campaign, player)
);
-- Registration and issue receipts survive retirement.
CREATE TABLE IF NOT EXISTS wb_keeper_register (
    campaign text REFERENCES wb_keeper_store,
    player uuid NOT NULL,
    request uuid NOT NULL,
    character_id bigint NOT NULL,
    application text NOT NULL,
    starter boolean NOT NULL,
    PRIMARY KEY (campaign, player, request),
    UNIQUE (campaign, character_id)
);
CREATE UNIQUE INDEX IF NOT EXISTS wb_keeper_first_issue
    ON wb_keeper_register (campaign, player) WHERE starter;
CREATE TABLE IF NOT EXISTS wb_keeper (
    campaign text REFERENCES wb_keeper_store,
    character_id bigint NOT NULL,
    player uuid NOT NULL,
    revision bigint NOT NULL DEFAULT 0,
    generation bigint NOT NULL,
    header jsonb NOT NULL,
    PRIMARY KEY (campaign, character_id),
    CHECK ((header->'character'->>'character_id')::bigint = character_id),
    CHECK ((header->'character'->>'player_uuid')::uuid = player)
);
CREATE INDEX IF NOT EXISTS wb_keeper_list ON wb_keeper(campaign,player,character_id);
-- A barter batch may move a whole equipment tree before removing the old
-- rows. An item may still have only one location at commit.
CREATE TABLE IF NOT EXISTS wb_keeper_item (
    campaign text NOT NULL,
    character_id bigint NOT NULL,
    ordinal bigint NOT NULL,
    item_id bigint NOT NULL CHECK (item_id > 1),
    parent_container_item_id bigint NOT NULL,
    item_definition_id text NOT NULL,
    stack_size bigint NOT NULL CHECK (stack_size BETWEEN 1 AND 4294967295),
    position text NOT NULL,
    properties text NOT NULL,
    PRIMARY KEY (campaign, item_id) DEFERRABLE INITIALLY DEFERRED,
    UNIQUE (campaign,character_id,ordinal),
    UNIQUE (campaign,parent_container_item_id,position) DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY (campaign,character_id) REFERENCES wb_keeper ON DELETE CASCADE
);
