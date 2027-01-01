//! Local-first SQLite store with versioned schema migrations.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::capture::ColorSwatch;
use crate::error::Result;
use crate::lyrics::LyricLine;
use crate::types::{
    AiMessage, AiThread, ClipId, ClipboardItem, FolderId, IslandSettings, NoteFolder, NoteId,
    NoteItem, PinnedApp, ReminderId, ReminderItem, ShelfItem,
};

const CURRENT_SCHEMA_VERSION: i32 = 4;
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
        // Tight SQLite RAM footprint: 512 KB page cache, 512 KB WAL cap, and disabled mmap so
        // resident memory stays minimal when collapsed or idle.
        conn.pragma_update(None, "cache_size", -512)?;
        conn.pragma_update(None, "journal_size_limit", 524_288_i64)?;
        conn.pragma_update(None, "mmap_size", 0_i64)?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;

        let mut store = Self { conn };
        store.migrate()?;
        store.compact_wal();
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
            tx.pragma_update(None, "user_version", 1)?;
            tx.commit()?;
        }

        if version < 2 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS color_swatches (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    hex TEXT NOT NULL UNIQUE,
                    rgb TEXT NOT NULL,
                    hsl TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                ",
            )?;
            tx.pragma_update(None, "user_version", 2)?;
            tx.commit()?;
        }

        if version < 3 {
            let tx = self.conn.transaction()?;
            let _ = tx.execute(
                "ALTER TABLE clipboard_items ADD COLUMN thumb_data_url TEXT",
                [],
            );
            tx.pragma_update(None, "user_version", 3)?;
            tx.commit()?;
        }

        if version < 4 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(
                "
                CREATE INDEX IF NOT EXISTS idx_reminders_due
                    ON reminders(completed, due_at);
                CREATE INDEX IF NOT EXISTS idx_clipboard_order
                    ON clipboard_items(pinned DESC, created_at DESC, id DESC);
                CREATE INDEX IF NOT EXISTS idx_ai_messages_thread
                    ON ai_messages(thread_id, id);
                CREATE INDEX IF NOT EXISTS idx_notes_folder
                    ON notes(folder_id, id);
                ",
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

    /// Runs a lightweight non-blocking WAL checkpoint and SQLite planner optimization to prevent
    /// unbounded `-wal` file growth across weeks of desktop uptime.
    pub fn compact_wal(&self) {
        let _ = self
            .conn
            .execute_batch("PRAGMA wal_checkpoint(PASSIVE); PRAGMA optimize;");
    }

    /// Releases unused SQLite page-cache memory back to the OS allocator during idle/stealth sleep.
    pub fn shrink_memory(&self) {
        let _ = self.conn.execute_batch("PRAGMA shrink_memory;");
    }

    /// Returns total persisted clipboard entries without loading text bodies or image thumbnails.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite failure.
    pub fn count_clipboard(&self) -> Result<usize> {
        let count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM clipboard_items", [], |row| row.get(0))?;
        Ok(usize::try_from(count.max(0)).unwrap_or(0))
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

    /// Records a copied text snippet deduplicated by SHA-256 hash, enforces retention cap,
    /// and returns `(item, evicted_asset_paths)` so caller can delete pruned PNG files on disk.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite failure.
    pub fn record_clipboard_text(
        &self,
        text: &str,
    ) -> Result<Option<(ClipboardItem, Vec<String>)>> {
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

        let evicted = self.prune_excess_clipboard()?;

        let item = self.conn.query_row(
            "SELECT id, kind, COALESCE(content_text, ''), thumb_data_url, pinned, created_at
             FROM clipboard_items WHERE content_hash = ?1",
            params![hash],
            map_clipboard_row,
        )?;

        Ok(Some((item, evicted)))
    }

    /// Records a copied clipboard image deduplicated by SHA-256 hash with a compact preview data URL
    /// and returns `(item, evicted_asset_paths)` for disk cleanup of pruned images.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite failure.
    pub fn record_clipboard_image(
        &self,
        label: &str,
        content_hash: &str,
        asset_path: &str,
        thumb_data_url: &str,
    ) -> Result<(ClipboardItem, Vec<String>)> {
        let now = chrono::Utc::now().timestamp_millis();
        self.conn.execute(
            "INSERT INTO clipboard_items (kind, content_text, content_hash, asset_path, thumb_data_url, pinned, created_at)
             VALUES ('image', ?1, ?2, ?3, ?4, 0, ?5)
             ON CONFLICT(content_hash) DO UPDATE SET
                asset_path = excluded.asset_path,
                thumb_data_url = excluded.thumb_data_url,
                created_at = excluded.created_at",
            params![label, content_hash, asset_path, thumb_data_url, now],
        )?;

        let evicted = self.prune_excess_clipboard()?;

        let item = self.conn.query_row(
            "SELECT id, kind, COALESCE(content_text, ''), thumb_data_url, pinned, created_at
             FROM clipboard_items WHERE content_hash = ?1",
            params![content_hash],
            map_clipboard_row,
        )?;
        Ok((item, evicted))
    }

    fn prune_excess_clipboard(&self) -> Result<Vec<String>> {
        let mut evicted = Vec::new();
        {
            let mut stmt = self.conn.prepare_cached(
                "SELECT asset_path FROM clipboard_items
                 WHERE pinned = 0 AND asset_path IS NOT NULL AND id NOT IN (
                     SELECT id FROM clipboard_items WHERE pinned = 0 ORDER BY created_at DESC, id DESC LIMIT ?1
                 )",
            )?;
            let rows = stmt.query_map(params![MAX_UNPINNED_CLIPBOARD_ITEMS], |row| {
                row.get::<_, String>(0)
            })?;
            for row in rows {
                evicted.push(row?);
            }
        }
        self.conn.execute(
            "DELETE FROM clipboard_items
             WHERE pinned = 0 AND id NOT IN (
                 SELECT id FROM clipboard_items WHERE pinned = 0 ORDER BY created_at DESC, id DESC LIMIT ?1
             )",
            params![MAX_UNPINNED_CLIPBOARD_ITEMS],
        )?;
        Ok(evicted)
    }

    /// Looks up the local PNG asset path for an image clipboard entry by ID.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn find_clipboard_asset_path(&self, id: ClipId) -> Result<Option<String>> {
        let path: Option<String> = self
            .conn
            .query_row(
                "SELECT asset_path FROM clipboard_items WHERE id = ?1",
                params![id.0],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        Ok(path)
    }

    /// Lists clipboard history ordered with pinned entries first, then newest first.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on query failure.
    pub fn list_clipboard(&self, query: Option<&str>, limit: usize) -> Result<Vec<ClipboardItem>> {
        let cap_usize = limit.min(200);
        let cap = i64::try_from(cap_usize).unwrap_or(50);
        let search = query.map(str::trim).filter(|q| !q.is_empty());

        let mut items = Vec::with_capacity(cap_usize.min(64));
        if let Some(q) = search {
            let pattern = format!("%{q}%");
            let mut stmt = self.conn.prepare_cached(
                "SELECT id, kind, COALESCE(content_text, ''), thumb_data_url, pinned, created_at
                 FROM clipboard_items
                 WHERE content_text LIKE ?1
                 ORDER BY pinned DESC, created_at DESC, id DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![pattern, cap], map_clipboard_row)?;
            for row in rows {
                items.push(row?);
            }
        } else {
            let mut stmt = self.conn.prepare_cached(
                "SELECT id, kind, COALESCE(content_text, ''), thumb_data_url, pinned, created_at
                 FROM clipboard_items
                 ORDER BY pinned DESC, created_at DESC, id DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![cap], map_clipboard_row)?;
            for row in rows {
                items.push(row?);
            }
        }
        Ok(items)
    }

    /// Prunes unpinned clipboard entries older than `retention_hours` and returns evicted PNG asset
    /// paths so the caller can remove orphaned screenshot files from disk. Pinned entries are kept.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite failure.
    pub fn prune_expired_clipboard(&self, retention_hours: u32) -> Result<Vec<String>> {
        if retention_hours == 0 {
            return Ok(Vec::new());
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let ttl_ms = i64::from(retention_hours).saturating_mul(3_600_000);
        let cutoff_ms = now_ms.saturating_sub(ttl_ms);
        self.prune_expired_clipboard_before(cutoff_ms)
    }

    fn prune_expired_clipboard_before(&self, cutoff_ms: i64) -> Result<Vec<String>> {
        let mut evicted = Vec::new();
        {
            let mut stmt = self.conn.prepare_cached(
                "SELECT asset_path FROM clipboard_items
                 WHERE pinned = 0 AND created_at < ?1 AND asset_path IS NOT NULL",
            )?;
            let rows = stmt.query_map(params![cutoff_ms], |row| row.get::<_, String>(0))?;
            for row in rows {
                evicted.push(row?);
            }
        }
        self.conn.execute(
            "DELETE FROM clipboard_items WHERE pinned = 0 AND created_at < ?1",
            params![cutoff_ms],
        )?;
        Ok(evicted)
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

    /// Clears all non-pinned clipboard entries and returns removed PNG asset paths for disk cleanup.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn clear_unpinned_clipboard(&self) -> Result<Vec<String>> {
        let mut evicted = Vec::new();
        {
            let mut stmt = self.conn.prepare_cached(
                "SELECT asset_path FROM clipboard_items WHERE pinned = 0 AND asset_path IS NOT NULL",
            )?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            for row in rows {
                evicted.push(row?);
            }
        }
        self.conn
            .execute("DELETE FROM clipboard_items WHERE pinned = 0", [])?;
        Ok(evicted)
    }

    /// Lists pinned Quick App Dock entries sorted by `sort_order`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn list_pinned_apps(&self) -> Result<Vec<PinnedApp>> {
        let mut stmt = self.conn.prepare_cached(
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
        let mut out = Vec::with_capacity(12);
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Atomically updates `sort_order` for pinned Quick App Dock entries matching `ordered_ids`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite transaction error.
    pub fn reorder_pinned_apps(&self, ordered_ids: &[i64]) -> Result<()> {
        if ordered_ids.is_empty() {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction()?;
        {
            let mut stmt =
                tx.prepare_cached("UPDATE pinned_apps SET sort_order = ?1 WHERE id = ?2")?;
            for (idx, &id) in ordered_ids.iter().enumerate() {
                let order = i64::try_from(idx).unwrap_or(i64::MAX);
                stmt.execute(params![order, id])?;
            }
        }
        tx.commit()?;
        Ok(())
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

    // -------------------------------------------------------------------------
    // Phase 4: Drag-and-Drop File Shelf
    // -------------------------------------------------------------------------

    /// Lists staged files on the Drag-and-Drop Shelf (newest first).
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn list_shelf_items(&self) -> Result<Vec<ShelfItem>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, file_path, display_name, size_bytes, added_at
             FROM shelf_items ORDER BY added_at DESC, id DESC LIMIT 100",
        )?;
        let rows = stmt.query_map([], |row| {
            let file_path: String = row.get(1)?;
            let display_name: String = row.get(2)?;
            let size_i64: i64 = row.get(3)?;
            let p = Path::new(&file_path);
            let is_dir = p.is_dir();
            let extension = if is_dir {
                "DIR".to_owned()
            } else {
                p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_uppercase())
                    .unwrap_or_default()
            };
            Ok(ShelfItem {
                id: row.get(0)?,
                file_path,
                display_name,
                size_bytes: u64::try_from(size_i64).unwrap_or(0),
                is_dir,
                extension,
                added_at: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Upserts a local file or folder onto the File Shelf.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn add_shelf_item(
        &self,
        file_path: &str,
        display_name: &str,
        size_bytes: u64,
    ) -> Result<()> {
        let now = chrono::Utc::now().timestamp_millis();
        let size_i64 = i64::try_from(size_bytes).unwrap_or(i64::MAX);
        self.conn.execute(
            "INSERT INTO shelf_items (file_path, display_name, size_bytes, added_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(file_path) DO UPDATE SET
                display_name = excluded.display_name,
                size_bytes = excluded.size_bytes,
                added_at = excluded.added_at",
            params![file_path, display_name, size_i64, now],
        )?;
        Ok(())
    }

    /// Looks up a staged shelf file path by ID for secure Rust-side operations.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn find_shelf_item_path(&self, id: i64) -> Result<Option<String>> {
        let path: Option<String> = self
            .conn
            .query_row(
                "SELECT file_path FROM shelf_items WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(path)
    }

    /// Removes a single staged item from the File Shelf.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn remove_shelf_item(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM shelf_items WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Clears all staged items from the File Shelf.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn clear_shelf_items(&self) -> Result<()> {
        self.conn.execute("DELETE FROM shelf_items", [])?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Phase 5: Notes with Folders & Natural-Language Reminders
    // -------------------------------------------------------------------------

    /// Lists all note folders ordered by `sort_order`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn list_note_folders(&self) -> Result<Vec<NoteFolder>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, sort_order FROM note_folders ORDER BY sort_order ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(NoteFolder {
                id: FolderId(row.get(0)?),
                name: row.get(1)?,
                sort_order: row.get(2)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Creates a new note folder tab.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::InvalidInput`] if blank or [`crate::IslandError::Database`] on error.
    pub fn create_note_folder(&self, name: &str) -> Result<NoteFolder> {
        let clean = name.trim();
        if clean.is_empty() {
            return Err(crate::IslandError::InvalidInput(
                "folder name cannot be empty".into(),
            ));
        }
        let clipped: String = clean.chars().take(24).collect();
        let next_order: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM note_folders",
            [],
            |row| row.get(0),
        )?;
        let now = chrono::Utc::now().timestamp();
        self.conn.execute(
            "INSERT OR IGNORE INTO note_folders (name, sort_order, created_at) VALUES (?1, ?2, ?3)",
            params![clipped, next_order, now],
        )?;
        let folder = self.conn.query_row(
            "SELECT id, name, sort_order FROM note_folders WHERE name = ?1",
            params![clipped],
            |row| {
                Ok(NoteFolder {
                    id: FolderId(row.get(0)?),
                    name: row.get(1)?,
                    sort_order: row.get(2)?,
                })
            },
        )?;
        Ok(folder)
    }

    /// Deletes a note folder (and its notes via CASCADE) unless it is the last folder.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn delete_note_folder(&self, id: FolderId) -> Result<()> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM note_folders", [], |row| row.get(0))?;
        if count <= 1 {
            return Ok(());
        }
        self.conn
            .execute("DELETE FROM note_folders WHERE id = ?1", params![id.0])?;
        Ok(())
    }

    /// Loads the active note for `folder_id`, creating one lazily if the folder has none yet.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn load_or_create_folder_note(&self, folder_id: FolderId) -> Result<NoteItem> {
        let existing: Option<NoteItem> = self
            .conn
            .query_row(
                "SELECT id, folder_id, title, content_json, updated_at
                 FROM notes WHERE folder_id = ?1 ORDER BY id ASC LIMIT 1",
                params![folder_id.0],
                |row| {
                    Ok(NoteItem {
                        id: NoteId(row.get(0)?),
                        folder_id: FolderId(row.get(1)?),
                        title: row.get(2)?,
                        content: row.get(3)?,
                        updated_at: row.get(4)?,
                    })
                },
            )
            .optional()?;

        if let Some(note) = existing {
            return Ok(note);
        }

        let now = chrono::Utc::now().timestamp_millis();
        // Seed a clean starter checklist only for the very first default folder.
        let total_notes: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM notes", [], |row| row.get(0))?;
        let (default_title, default_body) = if total_notes == 0 {
            (
                "Quick checklist",
                "[x] Hover top bezel to expand island\n[ ] Drop files into the Shelf tab\n[ ] Try typing a reminder below",
            )
        } else {
            ("", "")
        };

        self.conn.execute(
            "INSERT INTO notes (folder_id, title, content_json, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![folder_id.0, default_title, default_body, now],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(NoteItem {
            id: NoteId(id),
            folder_id,
            title: default_title.to_owned(),
            content: default_body.to_owned(),
            updated_at: now,
        })
    }

    /// Saves updates to a note document.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn save_note(&self, id: NoteId, title: &str, content: &str) -> Result<NoteItem> {
        let now = chrono::Utc::now().timestamp_millis();
        self.conn.execute(
            "UPDATE notes SET title = ?1, content_json = ?2, updated_at = ?3 WHERE id = ?4",
            params![title, content, now, id.0],
        )?;
        let note = self.conn.query_row(
            "SELECT id, folder_id, title, content_json, updated_at FROM notes WHERE id = ?1",
            params![id.0],
            |row| {
                Ok(NoteItem {
                    id: NoteId(row.get(0)?),
                    folder_id: FolderId(row.get(1)?),
                    title: row.get(2)?,
                    content: row.get(3)?,
                    updated_at: row.get(4)?,
                })
            },
        )?;
        Ok(note)
    }

    /// Lists all reminders ordered with active soonest-due first, then completed.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn list_reminders(&self) -> Result<Vec<ReminderItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, due_at, completed, created_at
             FROM reminders ORDER BY completed ASC, due_at ASC, id ASC LIMIT 80",
        )?;
        let rows = stmt.query_map([], map_reminder_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Lists uncompleted reminders whose `due_at <= now_secs`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn list_due_reminders(&self, now_secs: i64) -> Result<Vec<ReminderItem>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, title, due_at, completed, created_at
             FROM reminders WHERE completed = 0 AND due_at <= ?1 ORDER BY due_at ASC",
        )?;
        let rows = stmt.query_map(params![now_secs], map_reminder_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Returns the earliest `due_at` Unix timestamp across all incomplete reminders, or `None`
    /// when no active reminders exist (lets the background scheduler avoid idle SQLite polling).
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn next_pending_reminder_due_at(&self) -> Result<Option<i64>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT MIN(due_at) FROM reminders WHERE completed = 0")?;
        let due: Option<i64> = stmt.query_row([], |row| row.get(0))?;
        Ok(due)
    }

    /// Inserts a new scheduled reminder.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn add_reminder(&self, title: &str, due_at: i64) -> Result<ReminderItem> {
        let now = chrono::Utc::now().timestamp();
        let clean = title.trim();
        let final_title = if clean.is_empty() { "Reminder" } else { clean };
        self.conn.execute(
            "INSERT INTO reminders (title, due_at, completed, created_at) VALUES (?1, ?2, 0, ?3)",
            params![final_title, due_at, now],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(ReminderItem {
            id: ReminderId(id),
            title: final_title.to_owned(),
            due_at,
            completed: false,
            created_at: now,
        })
    }

    /// Marks a reminder completed or active.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn set_reminder_completed(&self, id: ReminderId, completed: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE reminders SET completed = ?1 WHERE id = ?2",
            params![i64::from(completed), id.0],
        )?;
        Ok(())
    }

    /// Snoozes an active reminder to a new future Unix timestamp.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn snooze_reminder(&self, id: ReminderId, new_due_at: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE reminders SET due_at = ?1, completed = 0 WHERE id = ?2",
            params![new_due_at, id.0],
        )?;
        Ok(())
    }

    /// Permanently deletes a reminder by ID.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn delete_reminder(&self, id: ReminderId) -> Result<()> {
        self.conn
            .execute("DELETE FROM reminders WHERE id = ?1", params![id.0])?;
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

    /// Reads a raw JSON/text value from `kv_store` along with its Unix timestamp.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn get_kv_raw(&self, key: &str) -> Result<Option<(String, i64)>> {
        let row = self
            .conn
            .query_row(
                "SELECT value_json, updated_at FROM kv_store WHERE key = ?1",
                params![key],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
            )
            .optional()?;
        Ok(row)
    }

    /// Writes a raw JSON/text value to `kv_store` with the current Unix timestamp.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn set_kv_raw(&self, key: &str, value: &str) -> Result<()> {
        let now = chrono::Utc::now().timestamp();
        self.conn.execute(
            "INSERT INTO kv_store (key, value_json, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            params![key, value, now],
        )?;
        Ok(())
    }

    /// Records a picked screen color swatch (deduplicated by HEX, capped to 16 recent swatches).
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn add_color_swatch(&self, hex: &str, rgb: &str, hsl: &str) -> Result<Vec<ColorSwatch>> {
        let now = chrono::Utc::now().timestamp_millis();
        self.conn.execute(
            "INSERT INTO color_swatches (hex, rgb, hsl, created_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(hex) DO UPDATE SET rgb = excluded.rgb, hsl = excluded.hsl, created_at = excluded.created_at",
            params![hex, rgb, hsl, now],
        )?;
        self.conn.execute(
            "DELETE FROM color_swatches WHERE id NOT IN (
                SELECT id FROM color_swatches ORDER BY created_at DESC LIMIT 16
             )",
            [],
        )?;
        self.list_color_swatches()
    }

    /// Lists recently picked screen color swatches (newest first).
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn list_color_swatches(&self) -> Result<Vec<ColorSwatch>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, hex, rgb, hsl, created_at FROM color_swatches ORDER BY created_at DESC LIMIT 16",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ColorSwatch {
                id: row.get(0)?,
                hex: row.get(1)?,
                rgb: row.get(2)?,
                hsl: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Lists local AI conversation threads ordered by most recently updated.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn list_ai_threads(&self) -> Result<Vec<AiThread>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, model, updated_at FROM ai_threads ORDER BY updated_at DESC, id DESC LIMIT 40",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(AiThread {
                id: row.get(0)?,
                title: row.get(1)?,
                model: row.get(2)?,
                updated_at: row.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Creates a new AI chat thread.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn create_ai_thread(&self, title: &str, model: &str) -> Result<AiThread> {
        let now = chrono::Utc::now().timestamp();
        let clean = title.trim();
        let final_title = if clean.is_empty() { "New chat" } else { clean };
        self.conn.execute(
            "INSERT INTO ai_threads (title, model, updated_at) VALUES (?1, ?2, ?3)",
            params![final_title, model, now],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(AiThread {
            id,
            title: final_title.to_owned(),
            model: model.to_owned(),
            updated_at: now,
        })
    }

    /// Updates an AI thread's title and timestamp.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn touch_ai_thread(&self, id: i64, title: Option<&str>, model: &str) -> Result<()> {
        let now = chrono::Utc::now().timestamp();
        if let Some(t) = title {
            self.conn.execute(
                "UPDATE ai_threads SET title = ?1, model = ?2, updated_at = ?3 WHERE id = ?4",
                params![t, model, now, id],
            )?;
        } else {
            self.conn.execute(
                "UPDATE ai_threads SET model = ?1, updated_at = ?2 WHERE id = ?3",
                params![model, now, id],
            )?;
        }
        Ok(())
    }

    /// Deletes an AI conversation thread and its messages via cascade.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn delete_ai_thread(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM ai_threads WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Lists messages inside an AI thread in chronological order.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn list_ai_messages(&self, thread_id: i64) -> Result<Vec<AiMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, thread_id, role, content, created_at
             FROM ai_messages WHERE thread_id = ?1 ORDER BY id ASC LIMIT 200",
        )?;
        let rows = stmt.query_map(params![thread_id], |row| {
            Ok(AiMessage {
                id: row.get(0)?,
                thread_id: row.get(1)?,
                role: row.get(2)?,
                content: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Appends a user or assistant message to an AI thread.
    ///
    /// # Errors
    ///
    /// Returns [`crate::IslandError::Database`] on SQLite error.
    pub fn append_ai_message(
        &self,
        thread_id: i64,
        role: &str,
        content: &str,
    ) -> Result<AiMessage> {
        let now = chrono::Utc::now().timestamp();
        self.conn.execute(
            "INSERT INTO ai_messages (thread_id, role, content, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![thread_id, role, content, now],
        )?;
        let id = self.conn.last_insert_rowid();
        self.conn.execute(
            "UPDATE ai_threads SET updated_at = ?1 WHERE id = ?2",
            params![now, thread_id],
        )?;
        Ok(AiMessage {
            id,
            thread_id,
            role: role.to_owned(),
            content: content.to_owned(),
            created_at: now,
        })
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
        image_data_url: row.get(3)?,
        pinned: row.get::<_, i64>(4)? != 0,
        created_at: row.get(5)?,
    })
}

fn map_reminder_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ReminderItem> {
    Ok(ReminderItem {
        id: ReminderId(row.get(0)?),
        title: row.get(1)?,
        due_at: row.get(2)?,
        completed: row.get::<_, i64>(3)? != 0,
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
    use crate::types::{CharacterStyle, SurfaceMaterial, TabBarProtection, ThemeMode};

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
            command_shortcut: "ctrl+shift+space".into(),
            tab_bar_protection: TabBarProtection::ReserveTopSpace,
            use_24_hour_clock: false,
            use_fahrenheit: true,
            ..Default::default()
        };
        let saved = store.save_settings(&updated)?;
        assert_eq!(store.load_settings()?, saved);

        // Clipboard deduplication + pinning + image history + orphan asset eviction
        let first = store.record_clipboard_text("alpha")?;
        let second = store.record_clipboard_text("beta")?;
        let _dup = store.record_clipboard_text("alpha")?;
        let (img, _evicted) = store.record_clipboard_image(
            "Image 1920x1080",
            "img-hash-1",
            r"C:\Temp\clip1.png",
            "data:image/png;base64,AA==",
        )?;
        assert_eq!(img.kind, "image");
        assert_eq!(img.content_text, "Image 1920x1080");
        assert_eq!(
            store.find_clipboard_asset_path(img.id)?,
            Some(r"C:\Temp\clip1.png".to_owned())
        );
        let list = store.list_clipboard(None, 20)?;
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].kind, "image");
        assert!(list.iter().any(|item| item.content_text == "alpha"));

        if let Some((beta, _)) = second {
            store.toggle_clipboard_pin(beta.id)?;
            let cleared_assets = store.clear_unpinned_clipboard()?;
            assert_eq!(cleared_assets, vec![r"C:\Temp\clip1.png".to_owned()]);
            let after_clear = store.list_clipboard(None, 20)?;
            assert_eq!(after_clear.len(), 1);
            assert_eq!(after_clear[0].content_text, "beta");
        }
        assert!(first.is_some());

        // Pinned dock apps & drag-to-reorder persistence
        store.add_pinned_app("Notepad", r"C:\Windows\notepad.exe", None)?;
        store.add_pinned_app("Calc", r"C:\Windows\System32\calc.exe", None)?;
        let apps = store.list_pinned_apps()?;
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].name, "Notepad");
        assert_eq!(apps[1].name, "Calc");
        store.reorder_pinned_apps(&[apps[1].id, apps[0].id])?;
        let reordered = store.list_pinned_apps()?;
        assert_eq!(reordered[0].name, "Calc");
        assert_eq!(reordered[1].name, "Notepad");
        assert_eq!(
            store.find_pinned_app_path(apps[0].id)?,
            Some(r"C:\Windows\notepad.exe".to_owned())
        );
        assert_eq!(store.find_pinned_app_path(99_999)?, None);
        store.remove_pinned_app(apps[0].id)?;
        store.remove_pinned_app(apps[1].id)?;
        assert!(store.list_pinned_apps()?.is_empty());

        // Clipboard auto-expire prunes old unpinned items (with asset paths) while sparing pinned
        let Some((old_text, _)) = store.record_clipboard_text("stale-unpinned")? else {
            return Err(crate::IslandError::InvalidInput("missing clip".into()));
        };
        let (old_img, _) = store.record_clipboard_image(
            "Old Shot",
            "old-img-hash",
            r"C:\Temp\old-shot.png",
            "data:image/png;base64,AA==",
        )?;
        let Some((old_pinned, _)) = store.record_clipboard_text("keep-pinned")? else {
            return Err(crate::IslandError::InvalidInput(
                "missing pinned clip".into(),
            ));
        };
        store.toggle_clipboard_pin(old_pinned.id)?;
        let evicted_expired = store.prune_expired_clipboard_before(i64::MAX)?;
        assert!(evicted_expired.contains(&r"C:\Temp\old-shot.png".to_owned()));
        let remaining = store.list_clipboard(None, 20)?;
        assert!(
            remaining
                .iter()
                .all(|c| c.id != old_text.id && c.id != old_img.id)
        );
        assert!(remaining.iter().any(|c| c.id == old_pinned.id));

        // Shelf items
        store.add_shelf_item(r"C:\Temp\demo.txt", "demo.txt", 1024)?;
        let shelf = store.list_shelf_items()?;
        assert_eq!(shelf.len(), 1);
        assert_eq!(shelf[0].display_name, "demo.txt");
        assert_eq!(
            store.find_shelf_item_path(shelf[0].id)?,
            Some(r"C:\Temp\demo.txt".to_owned())
        );
        store.clear_shelf_items()?;
        assert!(store.list_shelf_items()?.is_empty());

        // Note folders & notes
        let folders = store.list_note_folders()?;
        assert_eq!(folders.len(), 3);
        let note = store.load_or_create_folder_note(folders[0].id)?;
        let saved_note = store.save_note(note.id, "Sprint", "[x] Ship Phase 5")?;
        assert_eq!(saved_note.title, "Sprint");
        let work_folder = store.create_note_folder("Work")?;
        assert_eq!(work_folder.name, "Work");
        store.delete_note_folder(work_folder.id)?;

        // Reminders
        let rem = store.add_reminder("Call mum", 1_700_000_000)?;
        assert_eq!(store.list_due_reminders(1_700_000_010)?.len(), 1);
        store.snooze_reminder(rem.id, 1_900_000_000)?;
        assert!(store.list_due_reminders(1_700_000_010)?.is_empty());
        store.set_reminder_completed(rem.id, true)?;
        store.delete_reminder(rem.id)?;
        assert!(store.list_reminders()?.is_empty());

        // Color swatches
        let swatches =
            store.add_color_swatch("#34D399", "rgb(52, 211, 153)", "hsl(158, 64%, 52%)")?;
        assert_eq!(swatches.len(), 1);
        assert_eq!(swatches[0].hex, "#34D399");

        // AI threads & messages
        let thread = store.create_ai_thread("Test Chat", "gpt-4o-mini")?;
        let msg = store.append_ai_message(thread.id, "user", "hello")?;
        assert_eq!(msg.content, "hello");
        assert_eq!(store.list_ai_messages(thread.id)?.len(), 1);
        store.delete_ai_thread(thread.id)?;
        assert!(store.list_ai_threads()?.is_empty());
        Ok(())
    }
}
