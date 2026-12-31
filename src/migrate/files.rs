//! Writes migration files next to the code of the application.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use chrono::Utc;
use unidatabase::Dialect;

use super::{MigrateError, Snapshot, compare};
use crate::Schema;

// -------------------- Layout --------------------

/// How the tool that runs the files wants them to be named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    /// `20270105120000_authr.up.sql` and `20270105120000_authr.down.sql`
    Sqlx,
    /// `2027-01-05-120000-0000_authr/up.sql` and `down.sql`
    Diesel,
}

/// The digits of a version that is a time, such as `20270105120000`.
const TIME_DIGITS: usize = 14;

impl Layout {
    /// The paths of the files that apply and undo a migration.
    fn paths(self, directory: &Path, version: u64, name: &str) -> (PathBuf, PathBuf) {
        match self {
            Self::Sqlx => (
                directory.join(format!("{version}_{name}.up.sql")),
                directory.join(format!("{version}_{name}.down.sql")),
            ),
            Self::Diesel => {
                let digits = format!("{version:014}");
                let (date, time) = digits.split_at(digits.len() - 6);
                let (year, day) = date.split_at(date.len() - 4);
                let (month, day) = day.split_at(2);
                let directory = directory.join(format!("{year}-{month}-{day}-{time}-0000_{name}"));

                (directory.join("up.sql"), directory.join("down.sql"))
            }
        }
    }

    /// The version of an existing migration, from the name of its file or
    /// directory.
    fn version(self, name: &str) -> Option<u64> {
        let (version, _) = name.split_once('_')?;
        match self {
            Self::Sqlx => version.parse().ok(),
            // Diesel ignores the dashes, and adds a counter to the time.
            Self::Diesel => {
                let digits = version.replace('-', "");
                digits.get(..TIME_DIGITS).unwrap_or(&digits).parse().ok()
            }
        }
    }
}

// -------------------- Migrations --------------------

/// Writes migration files, which SQLx or Diesel then run.
///
/// Call [`sync`](Self::sync) in a test. It writes what is missing on your own
/// computer, and fails in CI if something is:
///
/// ```no_run
/// use unischema::migrate::{Dialect, Migrations};
/// # fn schema() -> unischema::Schema { unischema::Schema::new() }
///
/// // Add `#[test]`.
/// fn migrations_are_up_to_date() {
///     Migrations::sqlx("migrations", Dialect::Postgres)
///         .name("app")
///         .sync(&schema())
///         .unwrap();
/// }
/// ```
///
/// Next to the files it keeps `app.schema.json`, a [`Snapshot`] of the tables
/// after the last file. Commit it together with them.
///
/// Several schemas can share a directory, if each has a name of its own.
#[derive(Clone, Debug)]
pub struct Migrations {
    directory: PathBuf,
    dialect: Dialect,
    layout: Layout,
    name: String,
    allow_drops: bool,
    read_only: bool,
}

/// What [`Migrations::sync`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Synced {
    /// The migration files that were written.
    pub files: Vec<PathBuf>,

    /// What they change.
    pub changes: Vec<String>,

    /// Tables and columns that the schema does not have any more. They stay
    /// until [`Migrations::allow_drops`] allows dropping them.
    pub unused: Vec<String>,
}

impl Migrations {
    // ----- Construction

    /// Writes files for `sqlx migrate`, to a directory such as `migrations`.
    pub fn sqlx(directory: impl Into<PathBuf>, dialect: Dialect) -> Self {
        Self::new(directory.into(), dialect, Layout::Sqlx)
    }

    /// Writes files for `diesel migration`, to a directory such as `migrations`.
    pub fn diesel(directory: impl Into<PathBuf>, dialect: Dialect) -> Self {
        Self::new(directory.into(), dialect, Layout::Diesel)
    }

    fn new(directory: PathBuf, dialect: Dialect, layout: Layout) -> Self {
        Self {
            directory,
            dialect,
            layout,
            name: "unischema".to_owned(),
            allow_drops: false,
            read_only: is_ci(),
        }
    }

    // ----- Builder

    /// Sets the name of the files and of the snapshot. The default is
    /// `unischema`.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Sets whether tables and columns that are not used any more are dropped,
    /// **with their data**. By default they stay, and are listed in
    /// [`Synced::unused`].
    #[must_use]
    pub fn allow_drops(mut self, allow: bool) -> Self {
        self.allow_drops = allow;
        self
    }

    /// Sets whether to fail instead of writing files. By default, this is the
    /// case if the environment variable `CI` is set, and not `false`.
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    // ----- Files

    /// Compares `schema` with the last migration, and writes files for the
    /// differences. No database is used.
    ///
    /// # Errors
    ///
    /// Fails without writing anything if
    ///
    /// - files are missing, but must not be written: see
    ///   [`read_only`](Self::read_only),
    /// - a change has to be made by hand: see [`compare`](super::compare()),
    /// - the schema is wrong, or the snapshot belongs to another database.
    ///
    /// Also fails if the files cannot be read or written.
    pub fn sync(&self, schema: &Schema) -> Result<Synced, MigrateError> {
        // ----- Compare
        self.check_name()?;
        let current = self.read_snapshot()?;
        let comparison = compare(&current, schema, self.allow_drops)?;
        let script = comparison.script()?;

        let mut synced = Synced {
            files: Vec::new(),
            changes: comparison.changes.iter().map(ToString::to_string).collect(),
            unused: comparison.unused,
        };
        if comparison.snapshot == current {
            return Ok(synced);
        }
        if self.read_only {
            if synced.changes.is_empty() {
                synced.changes.push("Update the snapshot".to_owned());
            }
            return Err(MigrateError::OutOfDate(synced.changes));
        }

        // ----- Write
        let mut files = Vec::new();
        if !synced.changes.is_empty() {
            let (up, down) = self
                .layout
                .paths(&self.directory, self.next_version()?, &self.name);
            files.push((up, script.up));
            files.push((down, script.down));
        }
        synced.files = files.iter().map(|(path, _)| path.clone()).collect();
        // The snapshot is last, so that a failure before it only repeats the
        // work.
        files.push((self.snapshot_path(), comparison.snapshot.to_json()));
        write_all(&files)?;

        Ok(synced)
    }

    fn check_name(&self) -> Result<(), MigrateError> {
        let is_allowed =
            |character: char| character.is_ascii_alphanumeric() || matches!(character, '_' | '-');

        if self.name.is_empty() || !self.name.chars().all(is_allowed) {
            return Err(MigrateError::InvalidName(self.name.clone()));
        }
        Ok(())
    }

    fn snapshot_path(&self) -> PathBuf {
        self.directory.join(format!("{}.schema.json", self.name))
    }

    fn read_snapshot(&self) -> Result<Snapshot, MigrateError> {
        let path = self.snapshot_path();
        let json = match fs::read_to_string(&path) {
            Ok(json) => json,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Snapshot::empty(self.dialect);
            }
            Err(source) => return Err(MigrateError::File { path, source }),
        };

        let snapshot = Snapshot::from_json(&json)?;
        if snapshot.dialect() != self.dialect {
            return Err(MigrateError::Snapshot(format!(
                "it was written for {:?}, not for {:?}. Use another directory",
                snapshot.dialect(),
                self.dialect
            )));
        }
        Ok(snapshot)
    }

    /// The current time, or later if a migration already has that version.
    fn next_version(&self) -> Result<u64, MigrateError> {
        let fail = |source| MigrateError::File {
            path: self.directory.clone(),
            source,
        };

        // ----- Latest Migration
        let mut latest = 0;
        match fs::read_dir(&self.directory) {
            Ok(entries) => {
                for entry in entries {
                    let name = entry.map_err(fail)?.file_name();
                    let version = self.layout.version(&name.to_string_lossy());
                    latest = latest.max(version.unwrap_or(0));
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(fail(error)),
        }

        // ----- Current Time
        let now = Utc::now().format("%Y%m%d%H%M%S").to_string();
        let now = now.parse().unwrap_or(0);

        Ok(now.max(latest.saturating_add(1)))
    }
}

/// Whether this is a CI server, where files that nobody commits are useless.
fn is_ci() -> bool {
    std::env::var("CI").is_ok_and(|value| !value.is_empty() && value != "false")
}

/// Writes files in order. If one fails, the ones before are removed again:
/// otherwise the next run would add the same migration a second time.
///
/// Only the last file may exist already. It is the snapshot.
fn write_all(files: &[(PathBuf, String)]) -> Result<(), MigrateError> {
    let snapshot_directory = files.last().and_then(|(path, _)| path.parent());

    for (position, (path, content)) in files.iter().enumerate() {
        let directory = path.parent().unwrap_or(Path::new("."));
        let written = fs::create_dir_all(directory).and_then(|()| replace(path, content));

        if let Err(source) = written {
            for (path, _) in &files[..position] {
                let _ = fs::remove_file(path);
            }
            // Diesel does not accept a migration without files.
            if let Some(migration) = files[0].0.parent()
                && Some(migration) != snapshot_directory
            {
                let _ = fs::remove_dir(migration);
            }
            return Err(MigrateError::File {
                path: path.clone(),
                source,
            });
        }
    }

    Ok(())
}

/// Writes a file so that it has either the old or the new content, but never a
/// part of it.
fn replace(path: &Path, content: &str) -> io::Result<()> {
    let mut temporary = path.to_owned().into_os_string();
    temporary.push(".tmp");

    let written = fs::write(&temporary, content).and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}
