use crate::persistence::{PersistedComponents, character_updater::CharacterUpdater};
use common::{
    character::{
        CharacterId,
        register::{self, Application},
    },
    comp::{BASE_ABILITY_LIMIT, Body, Content, Item, SkillSet, Stats},
};
use specs::{Entity, WriteExpect};

pub(crate) fn initial_components(form: &Application, starter: bool) -> PersistedComponents {
    let body = Body::Humanoid(form.body);
    let mut inventory = form.entry.kit();
    if starter {
        for asset in [
            "common.items.consumable.potion_minor",
            "common.items.food.cheese",
        ] {
            inventory
                .push(Item::new_from_asset_expect(asset))
                .expect("space in starter kit");
        }
    }
    inventory
        .push_recipe_group(Item::new_from_asset_expect("common.items.recipes.default"))
        .expect("new recipe book");
    PersistedComponents {
        body,
        hardcore: None,
        stats: Stats::new(Content::Plain(form.name.clone()), body),
        skill_set: SkillSet::default(),
        inventory,
        // Use the server's pump house spawn, including for an embedded home.
        waypoint: None,
        pets: Vec::new(),
        active_abilities: common::comp::ActiveAbilities::default_limited(BASE_ABILITY_LIMIT),
        map_marker: None,
    }
}

pub fn edit_character(
    entity: Entity,
    player_uuid: String,
    id: CharacterId,
    character_alias: String,
    body: Body,
    character_updater: &mut WriteExpect<'_, CharacterUpdater>,
) -> Result<(), &'static str> {
    if !register::valid_name(&character_alias) {
        return Err("Invalid keeper name");
    }
    if !matches!(body, Body::Humanoid(b) if register::valid_appearance(b)) {
        return Err("Invalid keeper appearance");
    }
    character_updater.edit_character(
        entity,
        player_uuid,
        id,
        Some(character_alias),
        (body,),
        None,
    );
    Ok(())
}
