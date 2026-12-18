//! The login supplies the player, the character database supplies the
//! durable server scope. A new process or house lease is not a new allowance.
use super::{
    CharacterCreationResult, CharacterId, Connection, PersistenceError, Transaction,
    create_character, load_character_list,
};
use common::character::register::{Application, Stamp};
use rusqlite::{OptionalExtension, params};

pub(super) fn stamp(
    db: &Connection,
    player: &str,
    keeper: i64,
) -> Result<Option<Stamp>, PersistenceError> {
    let row = db
        .query_row(
            "SELECT application, starter FROM freeport_register WHERE player_uuid=?1 AND \
             character_id=?2",
            params![player, keeper],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)),
        )
        .optional()?;
    row.map(|(json, starter)| {
        let form: Application = serde_json::from_str(&json)?;
        Ok(Stamp {
            request: form.request,
            entry: form.entry,
            starter,
        })
    })
    .transpose()
}

pub(in crate::persistence) fn issue(
    player: &str,
    form: Application,
    tx: &mut Transaction,
) -> CharacterCreationResult {
    if !form.valid() {
        return Err(PersistenceError::CharacterDataError);
    }
    let request = form.request.to_string();
    let prior = tx
        .query_row(
            "SELECT character_id,application FROM freeport_register WHERE player_uuid=?1 AND \
             request=?2",
            params![player, request],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?;
    let keeper = if let Some((id, json)) = prior {
        if serde_json::from_str::<Application>(&json)? != form {
            return Err(PersistenceError::OtherError(
                "A different keeper already used this request".into(),
            ));
        }
        CharacterId(id)
    } else {
        // Existing keepers have already received the former starter supplies.
        let starter = !tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM freeport_register WHERE player_uuid=?1
                 UNION ALL SELECT 1 FROM freeport_previous_issue WHERE player_uuid=?1)",
            [player],
            |r| r.get::<_, bool>(0),
        )?;
        let kit = crate::character_creator::initial_components(&form, starter);
        let id = create_character(player, &form.name, kit, tx)?;
        tx.execute(
            "INSERT INTO freeport_register(player_uuid,request,character_id,application,starter)
                    VALUES (?1,?2,?3,?4,?5)",
            params![
                player,
                request,
                id.0,
                serde_json::to_string(&form)?,
                starter
            ],
        )?;
        id
    };
    let list = load_character_list(player, tx)?;
    if !list.iter().any(|item| item.character.id == Some(keeper)) {
        return Err(PersistenceError::OtherError(
            "This keeper has been retired".into(),
        ));
    }
    Ok((keeper, list))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::{self, ConnectionMode, DatabaseSettings};
    use common::{
        character::register::{Entry, Keepsake, Origin},
        comp::humanoid,
        uuid::Uuid,
    };
    use std::sync::{Arc, Barrier};

    struct Store(DatabaseSettings);
    impl Store {
        fn new() -> Self {
            let here = DatabaseSettings {
                db_dir: std::env::temp_dir().join(format!("wildbound-register-{}", Uuid::new_v4())),
                sql_log_mode: Default::default(),
            };
            persistence::run_migrations(&here);
            Self(here)
        }

        fn open(&self) -> Connection {
            persistence::establish_connection(&self.0, ConnectionMode::ReadWrite).connection
        }
    }
    impl Drop for Store {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0.db_dir); }
    }

    fn form() -> Application {
        Application {
            request: Uuid::new_v4(),
            name: "Ari".into(),
            body: humanoid::Body::random_with(&mut rand::rng(), &humanoid::Species::Human),
            entry: Entry::default(),
        }
    }
    fn commit(db: &mut Connection, player: &str, f: Application) -> CharacterId {
        let mut tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .unwrap();
        let (id, list) = issue(player, f, &mut tx).unwrap();
        assert!(
            list.iter()
                .any(|x| x.character.id == Some(id) && x.keeper.is_some())
        );
        tx.commit().unwrap();
        id
    }
    #[test]
    fn double_confirmation_reconnect_edit_retire_and_retry() {
        let store = Store::new();
        let player = Uuid::new_v4().to_string();
        let f = form();
        let barrier = Arc::new(Barrier::new(2));
        let workers = [store.open(), store.open()].map(|mut db| {
            let b = barrier.clone();
            let p = player.clone();
            let f = f.clone();
            std::thread::spawn(move || {
                b.wait();
                commit(&mut db, &p, f)
            })
        });
        let [a, b] = workers.map(|t| t.join().unwrap());
        assert_eq!(a, b);
        let mut db = store.open();
        let (data, _) = super::super::load_character_data(player.clone(), a, &db).unwrap();
        assert_eq!(data.inventory.populated_slots(), 3);
        assert!(data.hardcore.is_none() && data.waypoint.is_none());
        let s = stamp(&db, &player, a.0).unwrap().unwrap();
        assert!(s.starter);
        assert_eq!(s.request, f.request);
        let mut change = f.clone();
        change.entry.origin = Origin::Avarn;
        assert!(issue(&player, change, &mut db.transaction().unwrap()).is_err());
        let mut tx = db.transaction().unwrap();
        let mut body = f.body;
        body.skin = 0;
        let edit = (common::comp::Body::Humanoid(body),);
        assert!(
            super::super::edit_character(edit, None, &mut tx, a, "another", Some("No")).is_err()
        );
        let (_, roster) =
            super::super::edit_character(edit, None, &mut tx, a, &player, Some("Piper")).unwrap();
        assert_eq!(roster[0].character.alias, "Piper");
        assert_eq!(roster[0].keeper, Some(s));
        tx.commit().unwrap();
        assert_eq!(a, commit(&mut db, &player, f.clone()));
        assert_eq!(
            load_character_list(&player, &db).unwrap()[0]
                .character
                .alias,
            "Piper"
        );
        let mut tx = db.transaction().unwrap();
        super::super::delete_character(&player, a, &mut tx).unwrap();
        tx.commit().unwrap();
        assert!(issue(&player, f.clone(), &mut db.transaction().unwrap()).is_err());
        let new = commit(&mut db, &player, form());
        assert!(!stamp(&db, &player, new.0).unwrap().unwrap().starter);
        assert_eq!(
            super::super::load_character_data(player, new, &db)
                .unwrap()
                .0
                .inventory
                .populated_slots(),
            1
        );
        let other = Uuid::new_v4().to_string();
        let second = commit(&mut db, &other, f);
        assert!(stamp(&db, &other, second.0).unwrap().unwrap().starter);
    }

    #[test]
    fn migration_keeps_an_older_body_bag_and_allowance() {
        let store = Store::new();
        let player = Uuid::new_v4().to_string();
        let mut db = store.open();
        let mut tx = db.transaction().unwrap();
        tx.execute_batch("DROP TABLE freeport_register; DROP TABLE freeport_previous_issue;")
            .unwrap();
        let mut old = form();
        old.body = humanoid::Body::random_with(&mut rand::rng(), &humanoid::Species::Elf);
        let mut components = crate::character_creator::initial_components(&old, true);
        components
            .inventory
            .push(common::comp::Item::new_from_asset_expect(
                "common.items.keeper.compass",
            ))
            .unwrap();
        let id = create_character(&player, &old.name, components, &mut tx).unwrap();
        tx.execute_batch(include_str!("../../migrations/V73__freeport_register.sql"))
            .unwrap();
        let mut body = old.body;
        body.hair_style = 0;
        let edit = (common::comp::Body::Humanoid(body),);
        let (_, list) =
            super::super::edit_character(edit, None, &mut tx, id, &player, Some("Robin")).unwrap();
        assert!(list[0].keeper.is_none());
        assert_eq!(list[0].body, edit.0);
        let wrong = (common::comp::Body::Humanoid(form().body),);
        assert!(super::super::edit_character(wrong, None, &mut tx, id, &player, None).is_err());
        tx.commit().unwrap();
        drop(db);
        let mut db = store.open();
        let (data, _) = super::super::load_character_data(player.clone(), id, &db).unwrap();
        assert_eq!(data.inventory.populated_slots(), 4);
        assert_eq!(data.body, edit.0);
        let second = commit(&mut db, &player, form());
        assert!(!stamp(&db, &player, second.0).unwrap().unwrap().starter);
        assert_eq!(load_character_list(&player, &db).unwrap().len(), 2);
    }

    #[test]
    fn every_coat_and_keepsake_loads_and_a_cancelled_transaction_is_empty() {
        let store = Store::new();
        let mut db = store.open();
        let player = Uuid::new_v4().to_string();
        for origin in Origin::ALL {
            for keepsake in Keepsake::ALL {
                let mut f = form();
                f.entry = Entry { origin, keepsake };
                let mut tx = db.transaction().unwrap();
                let (id, list) = issue(&player, f.clone(), &mut tx).unwrap();
                let receipt = list[0].keeper.unwrap();
                assert!(receipt.starter);
                assert_eq!(receipt.entry, f.entry);
                let (data, _) = super::super::load_character_data(player.clone(), id, &tx).unwrap();
                assert_eq!(data.body, common::comp::Body::Humanoid(f.body));
                use common::comp::inventory::slot::EquipSlot;
                let armed = matches!(keepsake, Keepsake::Hammer | Keepsake::Sword);
                assert_eq!(
                    data.inventory.equipped(EquipSlot::ActiveMainhand).is_some(),
                    armed
                );
                assert_eq!(data.inventory.populated_slots(), if armed { 2 } else { 3 });
                tx.rollback().unwrap();
            }
        }
        assert!(load_character_list(&player, &db).unwrap().is_empty());
        let mut f = form();
        for name in [
            "",
            "   ",
            " North",
            "North\nWatch",
            "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        ] {
            f.name = name.into();
            assert!(issue(&player, f.clone(), &mut db.transaction().unwrap()).is_err());
        }
        f.name = "Robin".into();
        f.body.hair_style = 255;
        assert!(issue(&player, f, &mut db.transaction().unwrap()).is_err());
        let mut f = form();
        f.body.species = humanoid::Species::Elf;
        assert!(issue(&player, f, &mut db.transaction().unwrap()).is_err());
    }
}
