-- Preserve the checksums of all native migrations. Only remap reserved IDs.
UPDATE item SET item_definition_id = 'wildbound.' || substr(item_definition_id, 9)
 WHERE item_definition_id GLOB 'veloren.core.*';
