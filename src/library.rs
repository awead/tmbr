//! The library: the user's own sounds and grooves, as TOML files in `~/.config/tmbr/`.

use crate::{
    arrangement::check_name,
    sound::{BUILT_IN, Options},
};
use std::{
    fs::{self, File},
    io::{ErrorKind, Write},
    path::PathBuf,
};
use toml::Table;

/// The groove that the session saves by itself.
pub const LAST: &str = "last";
/// What was [`LAST`] when a session saved its own music for the first time.
pub const BEFORE_LAST: &str = "before-last";

/// Returns the directory of everything that belongs to the user.
///
/// # Errors
///
/// Returns a message for the user if there is no home directory.
pub fn directory() -> Result<PathBuf, String> {
    let home = std::env::home_dir().ok_or("there is no home directory")?;
    Ok(home.join(".config/tmbr"))
}

/// Reads and writes the files in a directory, which has `sounds` and `grooves` in it.
pub struct Library {
    /// The directory. It and those in it need not exist.
    directory: PathBuf,
}

impl Library {
    /// Uses the files in a directory.
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    /// Returns the path of a file of one kind, `sounds` or `grooves`.
    fn path(&self, kind: &str, name: &str) -> PathBuf {
        self.directory.join(kind).join(format!("{name}.toml"))
    }

    /// Returns the text of a file, or `None` if there is none of this name.
    ///
    /// The name is checked first, so that it can't lead to another directory.
    fn read(&self, kind: &str, name: &str) -> Result<Option<String>, String> {
        check_name(name)?;
        let path = self.path(kind, name);
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("cannot read {}: {e}", path.display())),
        }
    }

    /// Returns the names of all files of one kind.
    fn names(&self, kind: &str) -> Vec<String> {
        let files = fs::read_dir(self.directory.join(kind))
            .into_iter()
            .flatten();
        let paths = files.flatten().map(|file| file.path());
        paths
            .filter(|path| path.extension().is_some_and(|end| end == "toml"))
            .filter_map(|path| Some(path.file_stem()?.to_str()?.to_string()))
            .collect()
    }

    /// Returns the sound of this name: the user's own, or else the built-in one.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if the file is wrong, or one that lists the names if there is
    /// no such sound.
    pub fn sound(&self, name: &str) -> Result<Options, String> {
        if let Some(text) = self.read("sounds", name)? {
            let path = self.path("sounds", name);
            return toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()));
        }
        if let Some(sound) = Options::built_in(name) {
            return Ok(sound);
        }
        let mut names = self.names("sounds");
        names.extend(BUILT_IN.map(|(name, _)| name.to_string()));
        names.sort();
        names.dedup();
        Err(format!(
            "there is no sound `{name}`; the sounds are {}",
            names.join(", ")
        ))
    }

    /// Returns the content of a saved groove.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if the file is wrong, or one that lists the names if there is
    /// no such groove.
    pub fn groove(&self, name: &str) -> Result<Table, String> {
        if let Some(text) = self.read("grooves", name)? {
            let path = self.path("grooves", name);
            return text.parse().map_err(|e| format!("{}: {e}", path.display()));
        }
        let mut names = self.names("grooves");
        names.sort();
        Err(match names.join(", ") {
            none if none.is_empty() => format!("there is no groove `{name}`, and no other either"),
            names => format!("there is no groove `{name}`; the grooves are {names}"),
        })
    }

    /// Saves a groove under a new name, which stays free if that fails.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if the name is in use or not allowed, or the file can't be
    /// written.
    pub fn keep(&self, name: &str, groove: &Table) -> Result<(), String> {
        check_name(name)?;
        let taken = || format!("there is a groove `{name}` already; choose another name");
        if [LAST, BEFORE_LAST].contains(&name) {
            return Err(taken());
        }
        let path = self.path("grooves", name);
        let write = || {
            fs::create_dir_all(self.directory.join("grooves"))?;
            let written = File::create_new(&path)?.write_all(groove.to_string().as_bytes());
            written.inspect_err(|_| drop(fs::remove_file(&path)))
        };
        write().map_err(|e| match e.kind() {
            ErrorKind::AlreadyExists => taken(),
            _ => format!("cannot write {}: {e}", path.display()),
        })
    }

    /// Renames [`LAST`] to [`BEFORE_LAST`], if there is one, in place of the one before.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if the file can't be renamed.
    pub fn set_last_aside(&self) -> Result<(), String> {
        let path = self.path("grooves", BEFORE_LAST);
        match fs::rename(self.path("grooves", LAST), &path) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                Err(format!("cannot write {}: {e}", path.display()))
            }
            _ => Ok(()),
        }
    }

    /// Saves a groove as [`LAST`], in place of the one before. That one stays until the new one is
    /// complete.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if the file can't be written.
    pub fn save_last(&self, groove: &Table) -> Result<(), String> {
        let path = self.path("grooves", LAST);
        let unfinished = path.with_extension("unfinished");
        let write = || {
            fs::create_dir_all(self.directory.join("grooves"))?;
            fs::write(&unfinished, groove.to_string())?;
            fs::rename(&unfinished, &path)
        };
        write().map_err(|e| format!("cannot write {}: {e}", path.display()))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

    /// Returns an empty directory of the test's own, which it has to remove.
    pub fn directory() -> PathBuf {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Relaxed);
        let directory = std::env::temp_dir().join(format!("tmbr-{}-{count}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    /// The user's own sound wins over the built-in one, and unknown names are answered with the
    /// known ones. A name can't lead out of the directory.
    #[test]
    fn own_sounds_come_first() {
        let directory = directory();
        let library = Library::new(directory.clone());
        assert_eq!(library.sound("glass").unwrap().cutoff, None);
        fs::create_dir(directory.join("sounds")).unwrap();
        for name in ["glass", "my-pad"] {
            fs::write(library.path("sounds", name), "cutoff = 123").unwrap();
            assert_eq!(library.sound(name).unwrap().cutoff, Some(123.0));
        }
        fs::write(directory.join("outside.toml"), "cutoff = 123").unwrap();
        assert!(library.sound("../outside").is_err());
        let error = library.sound("nothing").err().unwrap();
        assert!(error.ends_with("glass, hi-hat, kick, my-pad, pluck, round-bass, snare, warm-pad"));
        fs::remove_dir_all(directory).unwrap();
    }

    /// Kept grooves are never overwritten, but the last one always is.
    #[test]
    fn grooves_are_kept() {
        let directory = directory();
        let library = Library::new(directory.clone());
        let groove = |tempo: u32| format!("tempo = {tempo}").parse::<Table>().unwrap();
        assert!(library.groove("night").is_err());
        library.keep("night", &groove(90)).unwrap();
        assert!(library.keep("night", &groove(80)).is_err());
        for name in [LAST, BEFORE_LAST, "", "../night", "Night"] {
            assert!(library.keep(name, &groove(80)).is_err(), "{name}");
        }
        library.save_last(&groove(70)).unwrap();
        library.save_last(&groove(60)).unwrap();
        assert_eq!(library.groove("night").unwrap(), groove(90));
        assert_eq!(library.groove(LAST).unwrap(), groove(60));
        let error = library.groove("nothing").unwrap_err();
        assert!(error.ends_with("the grooves are last, night"), "{error}");
        fs::remove_dir_all(directory).unwrap();
    }
}
