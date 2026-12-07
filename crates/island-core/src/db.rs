//! Local-first SQLite store with versioned schema migrations.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::error::Result;
use crate::lyrics::LyricLine;
use crate::types::{ClipId, ClipboardItem, IslandSettings, PinnedApp};

const CURRENT_SCHEMA_VERSION: i32 = 1;
const SETTINGS_KEY: &str = "island_settings";
const MAX_UNPINNED_CLIPBOARD_ITEMS: i64 = 100;

/// Local SQLite storage engine for settings, notes, reminders, clipboard, shelf, dock, and caches.
#[derive(Debug)]
pub struct IslandStore {
    conn: Connection,
}

impl IslandStore {
    /// Opens or creates a persistent SQLite database at `path` and applies pending migrations.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Io`] or [`crate::IslandError::Database`] on failure.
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

    /// Records a copied text snippet deduplicated by SHA-256 hash and enforces retention cap.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite failure.
    pub fn record_clipboard_text(&self, text: &str) -> Result<Option<ClipboardItem>> {
        if text.trim().is_empty() {
            return Ok(None);
        }
        let hash = sha256_hex(text.as_bytes());
        let now = chrono::Utc::now().timestamp_millis();

        self.conn.execute(
            "INSERT INTO clipboard_items (kind, content_text, content_hash, pinned, created_at)
             VALUES ('text', ?1, ?2, 0, ?3)
             ON CONFLICT(content_hash) DO UPDATE SET created_at = excluded.created_at",
            params![text, hash, now],
        )?;

        self.conn.execute(
            "DELETE FROM clipboard_items
             WHERE pinned = 0 AND id NOT IN (
                 SELECT id FROM clipboard_items WHERE pinned = 0 ORDER BY created_at DESC LIMIT ?1
             )",
            params![MAX_UNPINNED_CLIPBOARD_ITEMS],
        )?;

        let item = self.conn.query_row(
            "SELECT id, kind, COALESCE(content_text, ''), pinned, created_at
             FROM clipboard_items WHERE content_hash = ?1",
            params![hash],
            |row| {
                Ok(ClipboardItem {
                    id: ClipId(row.get(0)?),
                    kind: row.get(1)?,
                    content_text: row.get(2)?,
                    pinned: row.get::<_, i64>(3)? != 0,
                    created_at: row.get(4)?,
                })
            },
        )?;

        Ok(Some(item))
    }

    /// Lists clipboard history ordered with pinned entries first, then newest first.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on query failure.
    pub fn list_clipboard(&self, query: Option<&str>, limit: usize) -> Result<Vec<ClipboardItem>> {
        let cap = i64::try_from(limit.min(200)).unwrap_or(50);
        let search = query.map(str::trim).filter(|q| !q.is_empty());

        let mut items = Vec::new();
        if let Some(q) = search {
            let pattern = format!("%{q}%");
            let mut stmt = self.conn.prepare(
                "SELECT id, kind, COALESCE(content_text, ''), pinned, created_at
                 FROM clipboard_items
                 WHERE content_text LIKE ?1
                 ORDER BY pinned DESC, created_at DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![pattern, cap], map_clipboard_row)?;
            for row in rows {
                items.push(row?);
            }
        } else {
            let mut stmt = self.conn.prepare(
                "SELECT id, kind, COALESCE(content_text, ''), pinned, created_at
                 FROM clipboard_items
                 ORDER BY pinned DESC, created_at DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![cap], map_clipboard_row)?;
            for row in rows {
                items.push(row?);
            }
        }
        Ok(items)
    }

    /// Toggles the pinned flag of a clipboard entry.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn toggle_clipboard_pin(&self, id: ClipId) -> Result<()> {
        self.conn.execute(
            "UPDATE clipboard_items SET pinned = CASE WHEN pinned = 0 THEN 1 ELSE 0 END WHERE id = ?1",
            params![id.0],
        )?;
        Ok(())
    }

    /// Deletes a single clipboard entry by ID.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn delete_clipboard_item(&self, id: ClipId) -> Result<()> {
        self.conn
            .execute("DELETE FROM clipboard_items WHERE id = ?1", params![id.0])?;
        Ok(())
    }

    /// Clears all non-pinned clipboard entries.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn clear_unpinned_clipboard(&self) -> Result<()> {
        self.conn
            .execute("DELETE FROM clipboard_items WHERE pinned = 0", [])?;
        Ok(())
    }

    /// Lists pinned Quick App Dock entries sorted by `sort_order`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn list_pinned_apps(&self) -> Result<Vec<PinnedApp>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, target_path, icon_cache_path
             FROM pinned_apps ORDER BY sort_order ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(PinnedApp {
                id: row.get(0)?,
                name: row.get(1)?,
                target_path: row.get(2)?,
                icon_data_url: row.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Upserts a pinned dock application with an optional cached icon data URL.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn add_pinned_app(
        &self,
        name: &str,
        target_path: &str,
        icon_data_url: Option<&str>,
    ) -> Result<()> {
        let next_order: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM pinned_apps",
            [],
            |row| row.get(0),
        )?;
        self.conn.execute(
            "INSERT INTO pinned_apps (name, target_path, icon_cache_path, sort_order)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(target_path) DO UPDATE SET name = excluded.name, icon_cache_path = COALESCE(excluded.icon_cache_path, pinned_apps.icon_cache_path)",
            params![name, target_path, icon_data_url, next_order],
        )?;
        Ok(())
    }

    /// Resolves the persisted local executable/shortcut path for a pinned dock entry by ID.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn find_pinned_app_path(&self, id: i64) -> Result<Option<String>> {
        let path: Option<String> = self
            .conn
            .query_row(
                "SELECT target_path FROM pinned_apps WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(path)
    }

    /// Removes a pinned app from the Quick App Dock.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn remove_pinned_app(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM pinned_apps WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Looks up cached synced lyrics for `track_key`.
    ///
    /// # Errors
    ///
    /// Returns database or JSON decoding errors on failure.
    pub fn load_cached_lyrics(&self, track_key: &str) -> Result<Option<Vec<LyricLine>>> {
        let db_key = format!("lyrics:{track_key}");
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value_json FROM kv_store WHERE key = ?1",
                params![db_key],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    /// Saves synced lyrics locally in SQLite so repeated track plays make zero network requests.
    ///
    /// # Errors
    ///
    /// Returns database or JSON encoding errors on failure.
    pub fn save_cached_lyrics(&self, track_key: &str, lines: &[LyricLine]) -> Result<()> {
        let db_key = format!("lyrics:{track_key}");
        let json = serde_json::to_string(lines)?;
        let now = chrono::Utc::now().timestamp();
        self.conn.execute(
            "INSERT INTO kv_store (key, value_json, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            params![db_key, json, now],
        )?;
        Ok(())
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

fn map_clipboard_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ClipboardItem> {
    Ok(ClipboardItem {
        id: ClipId(row.get(0)?),
        kind: row.get(1)?,
        content_text: row.get(2)?,
        pinned: row.get::<_, i64>(3)? != 0,
        created_at: row.get(4)?,
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{CharacterStyle, SurfaceMaterial, ThemeMode};

    #[test]
    fn fresh_database_migrates_and_persists_settings_clipboard_and_dock() -> Result<()> {
        let store = IslandStore::open_in_memory()?;
        assert_eq!(store.schema_version()?, CURRENT_SCHEMA_VERSION);

        let updated = IslandSettings {
            theme: ThemeMode::Light,
            surface: SurfaceMaterial::FrostedLight,
            scale: 1.1,
            auto_hide_fullscreen: false,
            character: CharacterStyle::Cat,
            preferred_monitor: Some("DISPLAY1".into()),
            launch_at_login: true,
            liquid_wave_enabled: true,
            ..Default::default()
        };
        let saved = store.save_settings(&updated)?;
        assert_eq!(store.load_settings()?, saved);

        // Clipboard deduplication + pinning
        let first = store.record_clipboard_text("alpha")?;
        let second = store.record_clipboard_text("beta")?;
        let _dup = store.record_clipboard_text("alpha")?;
        let list = store.list_clipboard(None, 20)?;
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].content_text, "alpha");

        if let Some(beta) = second {
            store.toggle_clipboard_pin(beta.id)?;
            store.clear_unpinned_clipboard()?;
            let after_clear = store.list_clipboard(None, 20)?;
            assert_eq!(after_clear.len(), 1);
            assert_eq!(after_clear[0].content_text, "beta");
        }
        assert!(first.is_some());

        // Pinned dock apps
        store.add_pinned_app("Notepad", r"C:\Windows\notepad.exe", None)?;
        let apps = store.list_pinned_apps()?;
        assert_eq!(apps.len(), 1);
        assert_eq!(
            store.find_pinned_app_path(apps[0].id)?,
            Some(r"C:\Windows\notepad.exe".to_owned())
        );
        assert_eq!(store.find_pinned_app_path(99_999)?, None);
        store.remove_pinned_app(apps[0].id)?;
        assert!(store.list_pinned_apps()?.is_empty());
        Ok(())
    }
}
