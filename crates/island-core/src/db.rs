//! Local-first SQLite store with versioned schema migrations.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::Result;
use crate::types::IslandSettings;

const CURRENT_SCHEMA_VERSION: i32 = 1;
const SETTINGS_KEY: &str = "island_settings";

/// Local SQLite storage engine for settings, notes, reminders, clipboard, shelf, and AI chat.
#[derive(Debug)]
pub struct IslandStore {
    conn: Connection,
}

impl IslandStore {
    /// Opens or creates a persistent SQLite database at `path` and applies pending migrations.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Io`] if parent directory creation fails or
    /// [`crate::IslandError::Database`] if SQLite initialization or migration fails.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::init_connection(conn)
    }

    /// Opens an ephemeral in-memory SQLite database for tests.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] if migration fails.
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init_connection(conn)
    }

    fn init_connection(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;

        let mut store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&mut self) -> Result<()> {
        let version: i32 = self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?;

        if version < 1 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS kv_store (
                    key TEXT PRIMARY KEY NOT NULL,
                    value_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS note_folders (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL UNIQUE,
                    sort_order INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS notes (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    folder_id INTEGER NOT NULL REFERENCES note_folders(id) ON DELETE CASCADE,
                    title TEXT NOT NULL DEFAULT '',
                    content_json TEXT NOT NULL DEFAULT '',
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS reminders (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    title TEXT NOT NULL,
                    due_at INTEGER NOT NULL,
                    completed INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS clipboard_items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    kind TEXT NOT NULL,
                    content_text TEXT,
                    content_hash TEXT NOT NULL UNIQUE,
                    asset_path TEXT,
                    pinned INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS shelf_items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    file_path TEXT NOT NULL UNIQUE,
                    display_name TEXT NOT NULL,
                    size_bytes INTEGER NOT NULL DEFAULT 0,
                    added_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS pinned_apps (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    target_path TEXT NOT NULL UNIQUE,
                    icon_cache_path TEXT,
                    sort_order INTEGER NOT NULL DEFAULT 0
                );

                CREATE TABLE IF NOT EXISTS ai_threads (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    title TEXT NOT NULL,
                    model TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS ai_messages (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    thread_id INTEGER NOT NULL REFERENCES ai_threads(id) ON DELETE CASCADE,
                    role TEXT NOT NULL,
                    content TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                ",
            )?;

            let now = chrono::Utc::now().timestamp();
            tx.execute(
                "INSERT OR IGNORE INTO note_folders (name, sort_order, created_at) VALUES (?1, 0, ?2), (?3, 1, ?2), (?4, 2, ?2)",
                params!["Note", now, "Ideas", "Shopping"],
            )?;
            tx.pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION)?;
            tx.commit()?;
        }

        Ok(())
    }

    /// Loads persisted [`IslandSettings`], falling back to sanitized defaults on first launch.
    ///
    /// # Errors
    ///
    /// Returns database or JSON decoding errors if stored data is unreadable.
    pub fn load_settings(&self) -> Result<IslandSettings> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value_json FROM kv_store WHERE key = ?1",
                params![SETTINGS_KEY],
                |row| row.get(0),
            )
            .optional()?;

        match raw {
            Some(json) => Ok(serde_json::from_str::<IslandSettings>(&json)?.sanitized()),
            None => Ok(IslandSettings::default()),
        }
    }

    /// Persists sanitized [`IslandSettings`] locally in SQLite.
    ///
    /// # Errors
    ///
    /// Returns database or JSON encoding errors on failure.
    pub fn save_settings(&self, settings: &IslandSettings) -> Result<IslandSettings> {
        let sanitized = settings.clone().sanitized();
        let json = serde_json::to_string(&sanitized)?;
        let now = chrono::Utc::now().timestamp();

        self.conn.execute(
            "INSERT INTO kv_store (key, value_json, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            params![SETTINGS_KEY, json, now],
        )?;

        Ok(sanitized)
    }

    /// Returns the active SQLite schema `user_version`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] if the pragma cannot be read.
    pub fn schema_version(&self) -> Result<i32> {
        let version: i32 = self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?;
        Ok(version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{CharacterStyle, ThemeMode};

    #[test]
    fn fresh_database_migrates_and_persists_settings() -> Result<()> {
        let store = IslandStore::open_in_memory()?;
        assert_eq!(store.schema_version()?, CURRENT_SCHEMA_VERSION);

        let initial = store.load_settings()?;
        assert_eq!(initial, IslandSettings::default());

        let updated = IslandSettings {
            theme: ThemeMode::Light,
            scale: 1.1,
            auto_hide_fullscreen: false,
            character: CharacterStyle::Cat,
            preferred_monitor: Some("DISPLAY1".into()),
            launch_at_login: true,
            liquid_wave_enabled: true,
        };

        let saved = store.save_settings(&updated)?;
        assert_eq!(saved, updated);
        assert_eq!(store.load_settings()?, updated);
        Ok(())
    }
}
