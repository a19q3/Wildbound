-- Migrate suspended worlds too. The old automatic prime was indistinguishable
-- from a manual request at a learned intake. Cancel only the ambiguous pending
-- request. A running siphon and every committed volume stay intact.
WITH legacy AS (
    SELECT campaign, spring_sill::jsonb AS saved
    FROM orun_rooms
    WHERE spring_sill ~ '"(memory|knows_intake|habit|walked_day|early)"[[:space:]]*:'
), physical AS (
    SELECT campaign,
        CASE WHEN saved #>> '{bank,siphon}' = 'Filling'
                  AND (saved->'knows_intake' = 'true'::jsonb
                       OR saved #>> '{memory,intake,cue}' = 'Flowing')
             THEN jsonb_set(saved, '{bank,siphon}', '"Empty"')
             ELSE saved END AS state
    FROM legacy
), contact AS (
    SELECT campaign,
        CASE WHEN state #> '{step,last,early}' = 'true'::jsonb
             THEN jsonb_set(state, '{step,last}', 'null')
             ELSE state #- '{step,last,early}' END AS state
    FROM physical
)
UPDATE orun_rooms AS rooms
SET spring_sill = ((contact.state - 'memory' - 'knows_intake')
                   #- '{step,habit}' #- '{step,walked_day}')::text
FROM contact
WHERE rooms.campaign = contact.campaign;

-- The habitat used to score previous landings. Current migrants, flight,
-- habitat pressure, and independent creature work paths are physical state.
UPDATE orun_rooms
SET habitat = (habitat::jsonb - 'routes')::text
WHERE habitat ~ '"routes"[[:space:]]*:' AND habitat::jsonb ? 'routes';
