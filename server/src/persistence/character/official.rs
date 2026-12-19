//! One durable character writer per official world. Reuse the native
//! conversion routines and keep item identities in the same transaction
//! domain as work orders. SQLite is read only during a first import.
use super::*;
use crate::persistence::{
    DatabaseSettings,
    character_updater::{CharacterUpdateData, DatabaseActionKind},
};
use common::{
    character::register::{Application, Stamp},
    uuid::Uuid,
};
use postgres::{Client, NoTls, Transaction as Tx};
use std::{collections::HashMap, path::Path, time::Duration};

type Result<T> = std::result::Result<T, PersistenceError>;
use PersistenceError::CharacterDataError as Invalid;

#[derive(Clone)]
pub(crate) struct Scope {
    dsn: String,
    campaign: String,
    instance: String,
    generation: i64,
}

pub(crate) struct Store {
    scope: Scope,
    db: Client,
}

impl Scope {
    pub(crate) fn new(dsn: String, campaign: String, instance: Uuid, generation: i64) -> Self {
        Self {
            dsn,
            campaign,
            instance: instance.to_string(),
            generation,
        }
    }

    fn connect(&self) -> Result<Client> {
        let mut db = self
            .dsn
            .parse::<postgres::Config>()?
            .connect_timeout(Duration::from_secs(4))
            .connect(NoTls)?;
        db.batch_execute("SET lock_timeout='3s'; SET statement_timeout='10s'")?;
        Ok(db)
    }

    fn fence(&self, tx: &mut Tx<'_>) -> Result<()> {
        tx.query_one(
            "SELECT 1 FROM wb_home WHERE campaign=$1 AND instance=$2::text::uuid
            AND generation=$3 AND phase IN ('starting','ready','active','grace')
            AND lease_until > clock_timestamp() FOR SHARE",
            &[&self.campaign, &self.instance, &self.generation],
        )?;
        Ok(())
    }

    // Boot happens before either persistence thread starts accepting writes.
    // A different machine may have no SQLite file at all after cutover.
    pub(crate) fn open(self, settings: &DatabaseSettings) -> Result<(Store, Store)> {
        let source = settings.db_dir.join("db.sqlite");
        std::thread::Builder::new()
            .name("keeper-import".into())
            .spawn(move || {
                let mut writer = self.connect()?;
                let reader = self.connect()?;
                let mut tx = writer.transaction()?;
                self.fence(&mut tx)?;
                let created = tx.execute(
                    "INSERT INTO wb_keeper_store(campaign,next_entity)
                VALUES ($1,2) ON CONFLICT DO NOTHING",
                    &[&self.campaign],
                )?;
                if created == 1
                    && source
                        .try_exists()
                        .map_err(|e| PersistenceError::OtherError(e.to_string()))?
                {
                    import(&mut tx, &self, &source)?;
                }
                self.fence(&mut tx)?;
                tx.commit()?;
                Ok((
                    Store {
                        scope: self.clone(),
                        db: writer,
                    },
                    Store {
                        scope: self,
                        db: reader,
                    },
                ))
            })
            .map_err(|e| PersistenceError::OtherError(e.to_string()))?
            .join()
            .map_err(|_| Invalid)?
    }
}

fn import(tx: &mut Tx<'_>, scope: &Scope, path: &Path) -> Result<()> {
    let campaign = &scope.campaign;
    let mut source = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let src = source.transaction()?;
    let version: i32 = src.query_row(
        "SELECT max(version) FROM refinery_schema_history",
        [],
        |r| r.get(0),
    )?;
    if version != 73 {
        return Err(PersistenceError::OtherError(format!(
            "Expected a migrated v73 character source, found v{version}. Migrate a copy before \
             import."
        )));
    }
    let next: i64 = src.query_row(
        "SELECT seq+1 FROM sqlite_sequence WHERE name='entity'",
        [],
        |r| r.get(0),
    )?;
    tx.execute(
        "UPDATE wb_keeper_store SET next_entity=$2,source_version=$3 WHERE campaign=$1",
        &[campaign, &next, &version],
    )?;
    let mut prior = src.prepare("SELECT DISTINCT player_uuid FROM freeport_previous_issue")?;
    for player in prior.query_map([], |r| r.get::<_, String>(0))? {
        tx.execute("INSERT INTO wb_keeper_prior VALUES ($1,$2::text::uuid)", &[
            campaign, &player?,
        ])?;
    }
    let mut reg = src.prepare(
        "SELECT player_uuid,request,character_id,application,starter FROM freeport_register",
    )?;
    for row in reg.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, bool>(4)?,
        ))
    })? {
        let (player, request, id, application, starter) = row?;
        let form: Application = serde_json::from_str(&application)?;
        if form.request.to_string() != request || id >= next {
            return Err(Invalid);
        }
        register(tx, campaign, &player, id, &form, starter)?;
    }
    let mut chars =
        src.prepare("SELECT player_uuid,character_id FROM character ORDER BY character_id")?;
    for row in chars.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (player, id) = row?;
        let data = read_record(player.clone(), CharacterId(id), &src)?;
        let items: Vec<_> = data.items.into_iter().flatten().collect();
        if id >= next || items.iter().any(|item| item.item_id >= next) {
            return Err(Invalid);
        }
        insert(tx, scope, &data.header, &items)?;
        let count = items.len() as i64;
        let units = items.iter().map(|i| i.stack_size).sum::<i64>();
        tx.query_one(
            "INSERT INTO wb_keeper_import
            SELECT $1::text,$2::bigint,$3::text::uuid,count(*),coalesce(sum(stack_size),0)::bigint
            FROM wb_keeper_item WHERE campaign=$1 AND character_id=$2
            HAVING count(*)=$4 AND coalesce(sum(stack_size),0)::bigint=$5 RETURNING character_id",
            &[campaign, &id, &player, &count, &units],
        )?;
        // Abort the entire cutover on an unreadable equipment tree.
        let _ = read(tx, campaign, &player, id)?.restore()?;
    }
    Ok(())
}

fn register(
    tx: &mut Tx<'_>,
    campaign: &str,
    player: &str,
    id: i64,
    form: &Application,
    starter: bool,
) -> Result<()> {
    tx.execute(
        "INSERT INTO wb_keeper_register
        (campaign,player,request,character_id,application,starter)
        VALUES ($1,$2::text::uuid,$3::text::uuid,$4,$5,$6)",
        &[
            &campaign,
            &player,
            &form.request.to_string(),
            &id,
            &serde_json::to_string(form)?,
            &starter,
        ],
    )?;
    Ok(())
}

fn write_items(tx: &mut Tx<'_>, campaign: &str, id: i64, items: &[Item]) -> Result<()> {
    tx.execute(
        "DELETE FROM wb_keeper_item WHERE campaign=$1 AND character_id=$2",
        &[&campaign, &id],
    )?;
    let n = tx.execute(
        "INSERT INTO wb_keeper_item
        (campaign,character_id,ordinal,item_id,parent_container_item_id,item_definition_id,\
         stack_size,position,properties)
        SELECT $1,$2,ordinality,(i->>'item_id')::bigint,(i->>'parent_container_item_id')::bigint,
          i->>'item_definition_id',(i->>'stack_size')::bigint,i->>'position',i->>'properties'
        FROM jsonb_array_elements($3::text::jsonb) WITH ORDINALITY AS a(i,ordinality)",
        &[&campaign, &id, &serde_json::to_string(items)?],
    )?;
    if n as usize != items.len() {
        return Err(Invalid);
    }
    Ok(())
}

fn insert(tx: &mut Tx<'_>, scope: &Scope, header: &Header, items: &[Item]) -> Result<()> {
    let c = &header.character;
    tx.execute(
        "INSERT INTO wb_keeper(campaign,character_id,player,generation,header)
        VALUES ($1,$2,$3::text::uuid,$4,$5::text::jsonb)",
        &[
            &scope.campaign,
            &c.character_id,
            &c.player_uuid,
            &scope.generation,
            &serde_json::to_string(header)?,
        ],
    )?;
    write_items(tx, &scope.campaign, c.character_id, items)
}

fn read(tx: &mut Tx<'_>, campaign: &str, player: &str, id: i64) -> Result<Record> {
    let row = tx
        .query_opt(
            "SELECT header::text FROM wb_keeper
        WHERE campaign=$1 AND character_id=$2 AND player=$3::text::uuid",
            &[&campaign, &id, &player],
        )?
        .ok_or(Invalid)?;
    record(tx, campaign, serde_json::from_str(row.get(0))?)
}

fn record(tx: &mut Tx<'_>, campaign: &str, header: Header) -> Result<Record> {
    let c = header.containers;
    let mut roots = HashMap::from([
        (c.inventory_container_id, 0usize),
        (c.loadout_container_id, 1),
        (c.overflow_items_container_id, 2),
        (c.recipe_book_container_id, 3),
    ]);
    let mut items: [Vec<Item>; 4] = Default::default();
    for row in tx.query(
        "SELECT item_id,parent_container_item_id,item_definition_id,stack_size,position,properties
        FROM wb_keeper_item WHERE campaign=$1 AND character_id=$2 ORDER BY ordinal",
        &[&campaign, &header.character.character_id],
    )? {
        let item = Item {
            item_id: row.get(0),
            parent_container_item_id: row.get(1),
            item_definition_id: row.get(2),
            stack_size: row.get(3),
            position: row.get(4),
            properties: row.get(5),
        };
        let group = *roots.get(&item.parent_container_item_id).ok_or(Invalid)?;
        if roots.insert(item.item_id, group).is_some() {
            return Err(Invalid);
        }
        items[group].push(item);
    }
    Ok(Record { header, items })
}

fn list(tx: &mut Tx<'_>, campaign: &str, player: &str) -> CharacterListResult {
    tx.query(
        "SELECT k.header::text,r.application,r.starter FROM wb_keeper k
        LEFT JOIN wb_keeper_register r USING(campaign,player,character_id)
        WHERE k.campaign=$1 AND k.player=$2::text::uuid ORDER BY k.character_id",
        &[&campaign, &player],
    )?
    .into_iter()
    .map(|r| {
        let Record { header, items } = record(tx, campaign, serde_json::from_str(r.get(0))?)?;
        let c = &header.character;
        let body = convert_body_from_database(&header.body.variant, &header.body.body_data)?;
        let keeper = if let Some(s) = r.get::<_, Option<&str>>(1) {
            let form: Application = serde_json::from_str(s)?;
            Some(Stamp {
                request: form.request,
                entry: form.entry,
                starter: r.get(2),
            })
        } else {
            None
        };
        let loadout =
            convert_loadout_from_database_items(header.containers.loadout_container_id, &items[1])?;
        let (recipes, _) = convert_recipe_book_from_database_items(&items[3])?;
        Ok(CharacterItem {
            keeper,
            character: convert_character_from_database(c),
            body,
            hardcore: convert_hardcore_from_database(c.hardcore)?.is_some(),
            inventory: Inventory::with_loadout(loadout, body).with_recipe_book(recipes),
            location: convert_waypoint_or_warn(c.waypoint.as_deref(), CharacterId(c.character_id))
                .0
                .map(|p| p.get_pos()),
        })
    })
    .collect()
}

fn items(c: CharacterContainers, inventory: &Inventory, next: &mut i64) -> Vec<Item> {
    convert_items_to_database_items(
        c.loadout_container_id,
        inventory,
        c.inventory_container_id,
        c.overflow_items_container_id,
        c.recipe_book_container_id,
        next,
    )
    .into_iter()
    .map(|pair| pair.model)
    .collect()
}

fn save(tx: &mut Tx<'_>, scope: &Scope, next: &mut i64, update: CharacterUpdateData) -> Result<()> {
    let (id, skills, bag, pets, waypoint, abilities, marker) = update;
    let row = tx.query_one(
        "SELECT header::text FROM wb_keeper
        WHERE campaign=$1 AND character_id=$2 FOR UPDATE",
        &[&scope.campaign, &id.0],
    )?;
    let mut h: Header = serde_json::from_str(row.get(0))?;
    let old = std::mem::take(&mut h.pets);
    for (pet, body, _) in pets {
        let database_id = if let Some(n) = pet.get_database_id().load() {
            i64::try_from(n.get()).map_err(|_| Invalid)?
        } else {
            let n = *next;
            *next += 1;
            pet.get_database_id().store(NonZeroU64::new(n as u64));
            n
        };
        let (variant, body_data) = convert_body_to_database_json(&body)?;
        let name = old
            .iter()
            .find(|p| p.database_id == database_id)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        h.pets.push(Pet {
            database_id,
            name,
            body_variant: variant.into(),
            body_data,
        });
    }
    h.skills = convert_skill_groups_to_database(id, skills.skill_groups());
    h.character.waypoint = convert_waypoint_to_database_json(waypoint, marker);
    h.abilities = convert_active_abilities_to_database(id, &abilities);
    let rows = items(h.containers, &bag, next);
    revise(tx, scope, &h)?;
    write_items(tx, &scope.campaign, id.0, &rows)
}

fn revise(tx: &mut Tx<'_>, scope: &Scope, h: &Header) -> Result<()> {
    tx.query_one(
        "UPDATE wb_keeper SET header=$3::text::jsonb,generation=$4,revision=revision+1
        WHERE campaign=$1 AND character_id=$2 RETURNING revision",
        &[
            &scope.campaign,
            &h.character.character_id,
            &serde_json::to_string(h)?,
            &scope.generation,
        ],
    )?;
    Ok(())
}

impl Store {
    // A read must see a single revision across the header, bag and equipment.
    // A dropped connection may be reopened before the next operation. Never
    // retry an ambiguous commit in this layer.
    fn transaction<T>(
        &mut self,
        write: bool,
        f: impl FnOnce(&mut Tx<'_>, &Scope, &mut i64) -> Result<T>,
    ) -> Result<T> {
        if self.db.is_closed() {
            self.db = self.scope.connect()?;
        }
        let mut tx = self.db.transaction()?;
        if !write {
            tx.batch_execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")?;
        }
        let s = &self.scope;
        s.fence(&mut tx)?;
        let start = if write {
            tx.query_one(
                "SELECT next_entity FROM wb_keeper_store WHERE campaign=$1 FOR UPDATE",
                &[&s.campaign],
            )?
            .get(0)
        } else {
            0i64
        };
        let mut next = start;
        let output = f(&mut tx, s, &mut next)?;
        if next != start {
            tx.execute(
                "UPDATE wb_keeper_store SET next_entity=$2 WHERE campaign=$1",
                &[&s.campaign, &next],
            )?;
        }
        if write {
            s.fence(&mut tx)?;
        }
        tx.commit()?;
        Ok(output)
    }

    pub(crate) fn list(&mut self, player: &str) -> CharacterListResult {
        self.transaction(false, |tx, s, _| list(tx, &s.campaign, player))
    }

    pub(crate) fn load(&mut self, player: &str, id: CharacterId) -> CharacterDataResult {
        self.transaction(false, |tx, s, _| {
            read(tx, &s.campaign, player, id.0)?.restore()
        })
    }

    pub(crate) fn create(&mut self, player: &str, form: Application) -> CharacterCreationResult {
        if !form.valid() {
            return Err(Invalid);
        }
        self.transaction(true, |tx, s, next| {
            let campaign = &s.campaign;
            let id = if let Some(row) = tx.query_opt(
                "SELECT character_id,application FROM wb_keeper_register
                WHERE campaign=$1 AND player=$2::text::uuid AND request=$3::text::uuid",
                &[campaign, &player, &form.request.to_string()],
            )? {
                if serde_json::from_str::<Application>(row.get(1))? != form {
                    return Err(Invalid);
                }
                CharacterId(row.get(0))
            } else {
                let count: i64 = tx
                    .query_one(
                        "SELECT count(*) FROM wb_keeper
                    WHERE campaign=$1 AND player=$2::text::uuid",
                        &[campaign, &player],
                    )?
                    .get(0);
                if count >= MAX_CHARACTERS_PER_PLAYER as i64 {
                    return Err(PersistenceError::CharacterLimitReached);
                }
                let starter = count == 0
                    && !tx
                        .query_one(
                            "SELECT EXISTS (
                    SELECT FROM wb_keeper_prior WHERE campaign=$1 AND player=$2::text::uuid UNION \
                             ALL
                    SELECT FROM wb_keeper_register WHERE campaign=$1 AND player=$2::text::uuid)",
                            &[campaign, &player],
                        )?
                        .get::<_, bool>(0);
                let kit = crate::character_creator::initial_components(&form, starter);
                let id = CharacterId(*next);
                let containers = CharacterContainers {
                    inventory_container_id: id.0 + 1,
                    loadout_container_id: id.0 + 2,
                    overflow_items_container_id: id.0 + 3,
                    recipe_book_container_id: id.0 + 4,
                };
                *next += 5;
                let (variant, body_data) = convert_body_to_database_json(&kit.body)?;
                let h = Header {
                    character: Character {
                        character_id: id.0,
                        player_uuid: player.into(),
                        alias: form.name.clone(),
                        waypoint: convert_waypoint_to_database_json(kit.waypoint, kit.map_marker),
                        hardcore: convert_hardcore_to_database(kit.hardcore),
                    },
                    body: Body {
                        body_id: id.0,
                        variant: variant.into(),
                        body_data,
                    },
                    containers,
                    skills: convert_skill_groups_to_database(id, kit.skill_set.skill_groups()),
                    abilities: convert_active_abilities_to_database(id, &kit.active_abilities),
                    pets: vec![],
                };
                let rows = items(containers, &kit.inventory, next);
                insert(tx, s, &h, &rows)?;
                register(tx, campaign, player, id.0, &form, starter)?;
                id
            };
            let keepers = list(tx, campaign, player)?;
            if !keepers.iter().any(|k| k.character.id == Some(id)) {
                return Err(PersistenceError::OtherError(
                    "This keeper has been retired".into(),
                ));
            }
            Ok((id, keepers))
        })
    }

    pub(crate) fn edit(
        &mut self,
        player: &str,
        id: CharacterId,
        name: Option<String>,
        (body,): EditableComponents,
        trusted: Option<PermanentChange>,
    ) -> CharacterCreationResult {
        self.transaction(true, |tx, s, _| {
            let keepers = list(tx, &s.campaign, player)?;
            check_edit(&keepers, id, body, trusted)?;
            let mut h = read(tx, &s.campaign, player, id.0)?.header;
            let (variant, data) = convert_body_to_database_json(&body)?;
            h.body.variant = variant.into();
            h.body.body_data = data;
            if let Some(name) = name {
                h.character.alias = name;
            }
            revise(tx, s, &h)?;
            Ok((id, list(tx, &s.campaign, player)?))
        })
    }

    pub(in crate::persistence) fn batch(&mut self, updates: Vec<DatabaseActionKind>) -> Result<()> {
        self.transaction(true, |tx, s, next| {
            for action in updates {
                match action {
                    DatabaseActionKind::UpdateCharacter(data) => save(tx, s, next, *data)?,
                    DatabaseActionKind::DeleteCharacter {
                        requesting_player_uuid,
                        character_id,
                    } => {
                        tx.query_one(
                            "DELETE FROM wb_keeper WHERE campaign=$1 AND character_id=$2
                            AND player=$3::text::uuid RETURNING character_id",
                            &[&s.campaign, &character_id.0, &requesting_player_uuid],
                        )?;
                    },
                }
            }
            Ok(())
        })
    }
}
