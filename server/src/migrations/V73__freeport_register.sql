-- This character store belongs to one persistent server. Its current
-- process and lease can change. Receipts survive deletion of a keeper.
CREATE TABLE freeport_register (
    player_uuid TEXT NOT NULL,
    request TEXT NOT NULL,
    character_id INTEGER NOT NULL UNIQUE,
    application TEXT NOT NULL,
    starter INTEGER NOT NULL CHECK (starter IN (0,1)),
    PRIMARY KEY (player_uuid, request)
);
CREATE UNIQUE INDEX freeport_first_issue ON freeport_register(player_uuid)
    WHERE starter = 1;

-- Older keepers were each provisioned by the old character creator.
CREATE TABLE freeport_previous_issue AS SELECT DISTINCT player_uuid FROM character;
