//! JSON file store behind [`SettingsStorage`] (`$XDG_CONFIG_HOME/screenbox/settings.json`).
//!
//! The file is one flat JSON object mapping the upstream key strings to scalars:
//!
//! ```json
//! {
//!   "General/Theme": 2,
//!   "Player/RewindStep": 5,
//!   "Values/Theme/Opacity": 0.8,
//!   "Values/GlobalArguments": ""
//! }
//! ```
//!
//! Values are written with the same types upstream's `IPropertySet` holds: `bool`, `int` (JSON integer), `double`
//! (JSON number) and `string`, and enums are written as their integer form because `SettingsContextBase.Set<TEnum>`
//! casts the enum to `int` before `SetValue`. A settings file can therefore be hand-edited and a key keeps its
//! meaning as long as its JSON type is right.
//!
//! # Load
//!
//! - A missing file is an empty store; every context then reads its default.
//! - A file that is not a JSON object, or is not JSON at all, is **quarantined** — renamed to `settings.json.corrupt`
//!   (or `settings.json.corrupt.<utc ticks>` when that name is taken) — and the store starts empty. Nothing is
//!   thrown away silently.
//! - A JSON value whose type is not one the store holds, or is of the wrong type for a given key, is kept in the
//!   loaded map only when it is a supported scalar: a `bool` stored under `Values/Volume` simply fails the `i32`
//!   downcast and the caller gets its default (upstream's `value is T typedValue` rule). Arrays, objects and `null`
//!   are ignored. One bad entry never rejects the rest of the file.
//!
//! # Write
//!
//! Every write persists the whole map atomically: a temp file in the same directory is written, `fsync`ed, renamed
//! over the target, and the directory is `fsync`ed. A crash therefore leaves either the old file or the new one,
//! never a truncated settings file. `SettingsStorage::set_stored` cannot report an error (upstream's
//! `IPropertySet` setter cannot either), so a failed write is logged and the in-memory value is kept; the next
//! successful write persists the full map again.
//!
//! Non-finite `double`s have no JSON number form; they are written as `null` (and read back as absent → default).

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Map, Number, Value};

use crate::state::SettingsStorage;
use crate::time::DateTimeOffset;

type Stored = Box<dyn std::any::Any + Send + Sync>;

/// Settings persisted as a JSON object on disk, shared between clones.
///
/// Reads are served from the in-memory map the store loaded (and keeps updated); writes update it and persist the
/// whole map immediately.
#[derive(Clone)]
pub struct SettingsFile {
    path: PathBuf,
    values: Arc<Mutex<BTreeMap<String, Stored>>>,
}

impl SettingsFile {
    /// Opens (or creates on first write) the settings file at `path`, applying the load rules above.
    ///
    /// Never fails: a missing file is empty storage and a corrupt one is quarantined before the store starts
    /// empty.
    #[must_use]
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let values = load(&path);
        Self {
            path,
            values: Arc::new(Mutex::new(values)),
        }
    }

    /// The file's path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The number of keys currently held (of all supported types, whether or not a context reads them).
    #[must_use]
    pub fn len(&self) -> usize {
        lock(&self.values).len()
    }

    /// True when nothing is stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether `key` is held, whatever its type.
    #[must_use]
    pub fn contains(&self, key: &str) -> bool {
        lock(&self.values).contains_key(key)
    }

    /// Writes the current map to disk now, returning the I/O error a `set_stored` call would only log.
    ///
    /// Used by tests and by callers that want to observe a failed persist; `set_stored` already calls this on
    /// every write.
    ///
    /// # Errors
    ///
    /// Returns the directory-creation, file-write, sync or rename failure.
    pub fn flush(&self) -> io::Result<()> {
        persist(&self.path, &lock(&self.values))
    }
}

impl SettingsStorage for SettingsFile {
    fn get_stored(&self, key: &str) -> Option<Stored> {
        let values = lock(&self.values);
        clone_stored(values.get(key)?.as_ref())
    }

    fn set_stored(&self, key: &str, value: Stored) {
        let mut values = lock(&self.values);
        values.insert(key.to_string(), value);
        if let Err(error) = persist(&self.path, &values) {
            // The write contract has no error path (upstream's `IPropertySet` setter has none either); keep the
            // value in memory and let the next write retry with the full map.
            tracing::error!(%error, path = %self.path.display(), key, "failed to persist settings");
        }
    }
}

impl std::fmt::Debug for SettingsFile {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SettingsFile")
            .field("path", &self.path)
            .field("keys", &self.len())
            .finish()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Clones a stored value by re-boxing its concrete type; an unknown type reads as absent.
fn clone_stored(value: &(dyn std::any::Any + Send + Sync)) -> Option<Stored> {
    if let Some(value) = value.downcast_ref::<bool>() {
        return Some(Box::new(*value));
    }
    if let Some(value) = value.downcast_ref::<i32>() {
        return Some(Box::new(*value));
    }
    if let Some(value) = value.downcast_ref::<i64>() {
        return Some(Box::new(*value));
    }
    if let Some(value) = value.downcast_ref::<f64>() {
        return Some(Box::new(*value));
    }
    if let Some(value) = value.downcast_ref::<String>() {
        return Some(Box::new(value.clone()));
    }
    None
}

/// Reads `path` into the in-memory map, quarantining a file that is not a JSON object.
fn load(path: &Path) -> BTreeMap<String, Stored> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return BTreeMap::new(),
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "failed to read settings; using defaults");
            return BTreeMap::new();
        }
    };
    let value: Value = match serde_json::from_str(&text) {
        Ok(value @ Value::Object(_)) => value,
        Ok(_) => {
            tracing::warn!(path = %path.display(), "settings file is not a JSON object");
            quarantine(path);
            return BTreeMap::new();
        }
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "settings file is not valid JSON");
            quarantine(path);
            return BTreeMap::new();
        }
    };
    let Value::Object(object) = value else {
        return BTreeMap::new();
    };
    object
        .into_iter()
        .filter_map(|(key, value)| Some((key, to_stored(&value)?)))
        .collect()
}

/// JSON to the boxed value a context can downcast; `None` for JSON kinds settings never hold.
fn to_stored(value: &Value) -> Option<Stored> {
    match value {
        Value::Bool(flag) => Some(Box::new(*flag)),
        Value::String(text) => Some(Box::new(text.clone())),
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                if let Ok(narrow) = i32::try_from(integer) {
                    return Some(Box::new(narrow));
                }
                // Out of i32 range: holds as an i64, which no settings type downcasts to (reads fall back to the
                // default) without rejecting the rest of the file.
                return Some(Box::new(integer));
            }
            number.as_f64().map(|real| Box::new(real) as Stored)
        }
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

/// The boxed value back to JSON, or `None` for a type settings never store.
fn from_stored(value: &(dyn std::any::Any + Send + Sync)) -> Option<Value> {
    if let Some(flag) = value.downcast_ref::<bool>() {
        return Some(Value::Bool(*flag));
    }
    if let Some(number) = value.downcast_ref::<i32>() {
        return Some(Value::Number(Number::from(*number)));
    }
    if let Some(number) = value.downcast_ref::<i64>() {
        return Some(Value::Number(Number::from(*number)));
    }
    if let Some(real) = value.downcast_ref::<f64>() {
        // JSON has no NaN/Infinity: write null so the key is visibly present but reads back as the default.
        return Some(Number::from_f64(*real).map_or(Value::Null, Value::Number));
    }
    if let Some(text) = value.downcast_ref::<String>() {
        return Some(Value::String(text.clone()));
    }
    None
}

/// Serialises the map and replaces `path` atomically (temp file + fsync + rename + directory fsync).
fn persist(path: &Path, values: &BTreeMap<String, Stored>) -> io::Result<()> {
    let mut object = Map::new();
    for (key, stored) in values {
        if let Some(value) = from_stored(stored.as_ref()) {
            object.insert(key.clone(), value);
        }
    }
    let mut text = serde_json::to_string_pretty(&Value::Object(object))
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    text.push('\n');

    let directory = path.parent().filter(|parent| !parent.as_os_str().is_empty());
    if let Some(directory) = directory {
        fs::create_dir_all(directory)?;
    }
    let mut temp = path.as_os_str().to_os_string();
    temp.push(format!(".tmp.{}", std::process::id()));
    let temp = PathBuf::from(temp);

    let write_result = (|| -> io::Result<()> {
        let mut file = fs::File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    if let Some(directory) = directory {
        // Best effort: the rename is already durable against process death; the directory sync covers a power
        // loss, and some filesystems reject fsync on a directory handle.
        let _ = fs::File::open(directory).and_then(|handle| handle.sync_all());
    }
    Ok(())
}

/// Moves a corrupt file aside: `<name>.corrupt` first (overwrite), then `<name>.corrupt.<utc ticks>`.
fn quarantine(path: &Path) {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    let directory = path.parent().unwrap_or_else(|| Path::new(""));
    let first = directory.join(format!("{file_name}.corrupt"));
    if fs::rename(path, &first).is_ok() {
        tracing::warn!(backup = %first.display(), "corrupt settings file set aside");
        return;
    }
    let ticks = DateTimeOffset::now().utc_ticks();
    let fallback = directory.join(format!("{file_name}.corrupt.{ticks}"));
    match fs::rename(path, &fallback) {
        Ok(()) => tracing::warn!(backup = %fallback.display(), "corrupt settings file set aside"),
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "could not quarantine corrupt settings file; using defaults")
        }
    }
}
