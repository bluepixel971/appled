use std::{fs, io, path::PathBuf};

use super::{Result, Session};

/// The saved sign-ins of several Apple Accounts, one numbered file for each.
pub struct Profiles {
    folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// Stays the same until the profile is removed
    pub number: u32,
    /// Unknown if the file is damaged
    pub account: Option<String>,
    /// Used when no profile is named
    pub active: bool,
}

impl Profiles {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn file(&self, number: u32) -> PathBuf {
        self.folder.join(format!("{number}.json"))
    }

    /// All profiles by number.
    pub fn list(&self) -> Result<Vec<Profile>> {
        let entries = match fs::read_dir(&self.folder) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut numbers = Vec::new();
        for entry in entries {
            let name = entry?.file_name();
            let number = name.to_str().and_then(|name| name.strip_suffix(".json"));
            numbers.extend(number.and_then(|number| number.parse::<u32>().ok()));
        }
        numbers.sort_unstable();

        let chosen = fs::read_to_string(self.active_file())
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .filter(|number| numbers.contains(number));
        let active = chosen.or(numbers.first().copied());
        Ok(numbers
            .into_iter()
            .map(|number| Profile {
                number,
                account: Session::load(&self.file(number))
                    .ok()
                    .map(|session| session.account().to_owned()),
                active: Some(number) == active,
            })
            .collect())
    }

    /// The number for signing in to `account`: its own if it has one, or else a
    /// free one.
    pub fn number_for(&self, account: &str) -> Result<u32> {
        let profiles = self.list()?;
        let own = profiles.iter().find(|profile| {
            profile
                .account
                .as_ref()
                .is_some_and(|known| known.eq_ignore_ascii_case(account))
        });
        Ok(own.map_or_else(
            || {
                (1..)
                    .find(|number| profiles.iter().all(|profile| profile.number != *number))
                    .expect("there are more numbers than files")
            },
            |profile| profile.number,
        ))
    }

    pub fn activate(&self, number: u32) -> Result<()> {
        fs::create_dir_all(&self.folder)?;
        Ok(fs::write(self.active_file(), number.to_string())?)
    }

    fn active_file(&self) -> PathBuf {
        self.folder.join("active")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_stable_and_reused_per_account() {
        let folder = tempfile::tempdir().unwrap();
        let profiles = Profiles::new(folder.path().join("icloud"));
        assert!(profiles.list().unwrap().is_empty());
        assert_eq!(profiles.number_for("a@x.com").unwrap(), 1);

        fs::create_dir(folder.path().join("icloud")).unwrap();
        for (number, account) in [(1, "a@x.com"), (3, "b@x.com")] {
            let state = serde_json::json!({"account": account, "client_id": "", "cookies": []});
            fs::write(profiles.file(number), state.to_string()).unwrap();
        }
        assert_eq!(profiles.number_for("B@x.com").unwrap(), 3);
        assert_eq!(profiles.number_for("c@x.com").unwrap(), 2);

        let active = |profiles: &Profiles| {
            let list = profiles.list().unwrap();
            list.into_iter().find(|p| p.active).unwrap().number
        };
        assert_eq!(active(&profiles), 1);
        profiles.activate(3).unwrap();
        assert_eq!(active(&profiles), 3);
        fs::remove_file(profiles.file(3)).unwrap();
        assert_eq!(active(&profiles), 1);
    }
}
