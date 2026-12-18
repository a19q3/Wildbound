//! Character selection precedes the first world snapshot. Keep an unanswered
//! application beside the corresponding account journal, even across a restart.
use super::{
    Client, ClientGeneral, Journal, NamedTempFile, Path, PathBuf, PresenceKind, Uuid, fs, io,
    joyid, warn,
};
use common::character::register::{Application, Stamp};

fn stage(path: &Path, form: &Application) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing journal directory"))?;
    fs::create_dir_all(parent)?;
    let mut file = NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut file, form)?;
    file.as_file().sync_data()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn read(path: &Path) -> Option<Application> {
    let form: Application = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    form.valid().then_some(form)
}

impl Client {
    fn keeper_path(&self) -> Option<PathBuf> {
        let profile = self.server_info.orun.as_ref()?;
        if profile.campaign != self.server_info.admission.campaign {
            return None;
        }
        Some(
            Journal::account_path(
                &common_base::userdata_dir(),
                profile,
                joyid::profile()?.player,
            )
            .ok()?
            .with_extension("keeper.pending"),
        )
    }

    pub fn pending_keeper(&self) -> Option<Application> { read(&self.keeper_path()?) }

    pub fn create_character(&mut self, form: Application) {
        if let Some(path) = self.keeper_path()
            && let Err(err) = stage(&path, &form)
        {
            warn!(%err,"Could not retain the Freeport application for reconnect");
        }
        self.character_list.loading = true;
        self.send_msg(ClientGeneral::RegisterKeeper(form));
    }

    pub fn acknowledge_keeper(&self, request: Uuid) {
        if let Some(path) = self.keeper_path()
            && read(&path).is_some_and(|f| f.request == request)
        {
            let _ = fs::remove_file(path);
        }
    }

    pub fn keeper_stamp(&self) -> Option<Stamp> {
        let Some(PresenceKind::Character(id)) = self.presence else {
            return None;
        };
        self.character_list
            .characters
            .iter()
            .find(|c| c.character.id == Some(id))?
            .keeper
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::comp::humanoid;
    #[test]
    fn restore_only_complete_valid_applications() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keeper.pending");
        let mut form = Application {
            request: Uuid::new_v4(),
            name: "Pip".into(),
            body: {
                let mut body = humanoid::Body::random();
                body.species = humanoid::Species::Human;
                body.validate();
                body
            },
            entry: Default::default(),
        };
        stage(&path, &form).unwrap();
        assert_eq!(read(&path), Some(form.clone()));
        form.request = Uuid::nil();
        stage(&path, &form).unwrap();
        assert!(read(&path).is_none());
        fs::write(&path, b"{").unwrap();
        assert!(read(&path).is_none());
    }
}
