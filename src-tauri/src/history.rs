use std::{
    io::Cursor,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use image::{codecs::png::PngDecoder, ImageDecoder};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

use crate::ai::{gemini::MAX_PNG, validate_context, Mode, Turn, MAX_TURNS};

const SCHEMA_VERSION: i64 = 1;
const MAX_REPLY: usize = 128 * 1024;
const MAX_PIXELS: u64 = 16_777_216;
const MAX_ID: i64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct HistoryPreferences {
    pub enabled: bool,
    pub save_screenshots: bool,
    pub retention_days: Option<u16>,
}

impl Default for HistoryPreferences {
    fn default() -> Self {
        Self {
            enabled: false,
            save_screenshots: false,
            retention_days: Some(30),
        }
    }
}

impl HistoryPreferences {
    pub fn sanitize(&mut self) {
        self.save_screenshots &= self.enabled;
        if self
            .retention_days
            .is_some_and(|days| !matches!(days, 7 | 30 | 90))
        {
            self.retention_days = Some(30);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryError {
    Unavailable,
    Migration,
    InvalidInput,
    NotFound,
    Changed,
    MissingImage,
    InvalidImage,
    ConversationLimit,
    Busy,
    WrongWindow,
}

impl From<rusqlite::Error> for HistoryError {
    fn from(_: rusqlite::Error) -> Self {
        Self::Unavailable
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: i64,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub mode: String,
    pub width: u32,
    pub height: u32,
    pub has_image: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: i64,
    pub role: String,
    pub text: String,
    pub created_at: i64,
    pub model: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub conversation: Summary,
    pub messages: Vec<Message>,
    pub can_restore: bool,
}

pub struct Restored {
    pub id: i64,
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
    pub turns: Vec<Turn>,
}

pub struct Exchange {
    pub epoch: u64,
    pub preferences: HistoryPreferences,
    pub existing: Option<i64>,
    pub completion: String,
    pub mode: Mode,
    pub model: String,
    pub question: String,
    pub answer: String,
    pub width: u32,
    pub height: u32,
    pub png: Option<Vec<u8>>,
}

pub struct HistoryStore {
    path: Option<PathBuf>,
    serial: Mutex<()>,
    epoch: AtomicU64,
    closing: AtomicBool,
}

impl HistoryStore {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            serial: Mutex::new(()),
            epoch: AtomicU64::new(0),
            closing: AtomicBool::new(false),
        }
    }

    pub fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::Acquire)
    }

    pub fn preferences_changed(&self) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
    }

    fn run<T>(
        &self,
        create: bool,
        invalidate: bool,
        work: impl FnOnce(&mut Connection) -> Result<T, HistoryError>,
    ) -> Result<Option<T>, HistoryError> {
        let _guard = self.serial.lock().map_err(|_| HistoryError::Unavailable)?;
        if self.closing.load(Ordering::Acquire) {
            return Err(HistoryError::Unavailable);
        }
        if invalidate {
            self.epoch.fetch_add(1, Ordering::AcqRel);
        }
        let path = self.path.as_deref().ok_or(HistoryError::Unavailable)?;
        if !path.try_exists().map_err(|_| HistoryError::Unavailable)? && !create {
            return Ok(None);
        }
        let mut connection = open(path)?;
        work(&mut connection).map(Some)
    }

    pub fn save(&self, exchange: Exchange) -> Result<Option<i64>, HistoryError> {
        if !exchange.preferences.enabled {
            return Ok(None);
        }
        if exchange.epoch != self.epoch() {
            return Err(HistoryError::Changed);
        }
        self.run(true, false, |connection| {
            if exchange.epoch != self.epoch() {
                return Err(HistoryError::Changed);
            }
            save_exchange(connection, exchange, now())
        })?
        .ok_or(HistoryError::Unavailable)
        .map(Some)
    }

    pub fn list(&self, query: &str, limit: u32, offset: u32) -> Result<Vec<Summary>, HistoryError> {
        if query.len() > 200 || !(1..=50).contains(&limit) || offset > 100_000 {
            return Err(HistoryError::InvalidInput);
        }
        Ok(self.run(false, false, |connection| {
            let sql = format!("{SUMMARY_SQL} WHERE instr(lower(c.title), lower(?1)) > 0 OR EXISTS (SELECT 1 FROM messages m WHERE m.conversation_id=c.id AND instr(lower(m.text), lower(?1)) > 0) ORDER BY c.updated_at DESC, c.id DESC LIMIT ?2 OFFSET ?3");
            let mut statement = connection.prepare(&sql)?;
            let rows = statement.query_map(params![query.trim(), limit, offset], summary_row)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })?.unwrap_or_default())
    }

    pub fn detail(&self, id: i64) -> Result<Detail, HistoryError> {
        validate_id(id)?;
        self.run(false, false, |connection| detail(connection, id))?
            .ok_or(HistoryError::NotFound)
    }

    pub fn image(&self, id: i64) -> Result<Vec<u8>, HistoryError> {
        validate_id(id)?;
        self.run(false, false, |connection| {
            let detail = detail(connection, id)?;
            attachment(connection, &detail.conversation)
        })?
        .ok_or(HistoryError::NotFound)
    }

    pub fn restore(&self, id: i64) -> Result<Restored, HistoryError> {
        validate_id(id)?;
        self.run(false, false, |connection| {
            let detail = detail(connection, id)?;
            let png = attachment(connection, &detail.conversation)?;
            let turns = turns(&detail.messages)?;
            validate_context(&turns).map_err(|_| HistoryError::ConversationLimit)?;
            Ok(Restored {
                id,
                width: detail.conversation.width,
                height: detail.conversation.height,
                png,
                turns,
            })
        })?
        .ok_or(HistoryError::NotFound)
    }

    pub fn rename(&self, id: i64, title: &str) -> Result<(), HistoryError> {
        validate_id(id)?;
        let title = title.trim();
        if title.is_empty()
            || title.len() > 480
            || title.chars().count() > 120
            || title.chars().any(char::is_control)
        {
            return Err(HistoryError::InvalidInput);
        }
        self.run(false, false, |connection| {
            if connection.execute(
                "UPDATE conversations SET title=?1 WHERE id=?2",
                params![title, id],
            )? == 0
            {
                return Err(HistoryError::NotFound);
            }
            Ok(())
        })?
        .ok_or(HistoryError::NotFound)
    }

    pub fn delete(&self, id: i64) -> Result<(), HistoryError> {
        validate_id(id)?;
        self.run(false, true, |connection| {
            if connection.execute("DELETE FROM conversations WHERE id=?1", [id])? == 0 {
                return Err(HistoryError::NotFound);
            }
            Ok(())
        })?
        .ok_or(HistoryError::NotFound)
    }

    pub fn clear(&self, screenshots_only: bool) -> Result<(), HistoryError> {
        self.run(false, true, |connection| {
            let sql = if screenshots_only {
                "DELETE FROM attachments"
            } else {
                "DELETE FROM conversations"
            };
            connection.execute(sql, [])?;
            Ok(())
        })?;
        Ok(())
    }

    pub fn maintain(
        &self,
        preferences: HistoryPreferences,
        epoch: u64,
    ) -> Result<(), HistoryError> {
        if !preferences.enabled {
            return Ok(());
        }
        self.run(true, false, |connection| {
            if self.epoch() != epoch {
                return Ok(());
            }
            if let Some(days) = preferences.retention_days {
                let deleted = connection.execute(
                    "DELETE FROM conversations WHERE updated_at < ?1",
                    [now() - i64::from(days) * 86400],
                )?;
                if deleted > 0 {
                    self.epoch.fetch_add(1, Ordering::AcqRel);
                }
            }
            Ok(())
        })?;
        Ok(())
    }

    pub fn begin_shutdown(&self) -> bool {
        !self.closing.swap(true, Ordering::AcqRel)
    }

    pub fn finish_shutdown(&self) {
        drop(self.serial.lock());
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn open(path: &Path) -> Result<Connection, HistoryError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| HistoryError::Unavailable)?;
    }
    let mut connection = Connection::open(path)?;
    connection.busy_timeout(Duration::from_secs(3))?;
    connection.pragma_update(None, "foreign_keys", true)?;
    migrate(&mut connection)?;
    Ok(connection)
}

fn migrate(connection: &mut Connection) -> Result<(), HistoryError> {
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|_| HistoryError::Migration)?;
    if version == SCHEMA_VERSION {
        return Ok(());
    }
    if version != 0 {
        return Err(HistoryError::Migration);
    }
    let transaction = connection
        .transaction()
        .map_err(|_| HistoryError::Migration)?;
    transaction.execute_batch(r#"
        CREATE TABLE conversations (
            id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL CHECK(length(title) BETWEEN 1 AND 120),
            created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
            mode TEXT NOT NULL CHECK(mode IN ('explain','translate','fix_code','ask')),
            width INTEGER NOT NULL CHECK(width > 0), height INTEGER NOT NULL CHECK(height > 0),
            CHECK(width * height <= 16777216)
        );
        CREATE TABLE messages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            conversation_id INTEGER NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
            role TEXT NOT NULL CHECK(role IN ('user','assistant')),
            text TEXT NOT NULL CHECK(length(CAST(text AS BLOB)) BETWEEN 1 AND 131072),
            created_at INTEGER NOT NULL, position INTEGER NOT NULL CHECK(position BETWEEN 0 AND 11),
            model TEXT, completion TEXT NOT NULL,
            UNIQUE(conversation_id, position), UNIQUE(completion, role)
        );
        CREATE TABLE attachments (
            conversation_id INTEGER PRIMARY KEY REFERENCES conversations(id) ON DELETE CASCADE,
            width INTEGER NOT NULL CHECK(width > 0), height INTEGER NOT NULL CHECK(height > 0),
            mime_type TEXT NOT NULL CHECK(mime_type='image/png'),
            png BLOB NOT NULL CHECK(length(png) BETWEEN 9 AND 8388608)
        );
        CREATE INDEX conversation_activity ON conversations(updated_at DESC, id DESC);
        PRAGMA user_version=1;
    "#).map_err(|_| HistoryError::Migration)?;
    transaction.commit().map_err(|_| HistoryError::Migration)
}

const SUMMARY_SQL: &str = "SELECT c.id,c.title,c.created_at,c.updated_at,c.mode,c.width,c.height,EXISTS(SELECT 1 FROM attachments a WHERE a.conversation_id=c.id) FROM conversations c";

fn summary_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Summary> {
    Ok(Summary {
        id: row.get(0)?,
        title: row.get(1)?,
        created_at: row.get(2)?,
        updated_at: row.get(3)?,
        mode: row.get(4)?,
        width: row.get(5)?,
        height: row.get(6)?,
        has_image: row.get(7)?,
    })
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Explain => "explain",
        Mode::Translate => "translate",
        Mode::FixCode => "fix_code",
        Mode::Ask => "ask",
    }
}

fn local_title(mode: Mode, question: &str) -> String {
    match mode {
        Mode::Explain => "Explain captured region".into(),
        Mode::Translate => "Translate captured region".into(),
        Mode::FixCode => "Fix captured code".into(),
        Mode::Ask => question
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(80)
            .collect(),
    }
}

fn validate_id(id: i64) -> Result<(), HistoryError> {
    if !(1..=MAX_ID).contains(&id) {
        Err(HistoryError::InvalidInput)
    } else {
        Ok(())
    }
}

fn validate_png(png: &[u8], width: u32, height: u32) -> Result<(), HistoryError> {
    if png.len() > MAX_PNG
        || width == 0
        || height == 0
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err(HistoryError::InvalidImage);
    }
    let decoder = PngDecoder::new(Cursor::new(png)).map_err(|_| HistoryError::InvalidImage)?;
    if decoder.dimensions() != (width, height) {
        return Err(HistoryError::InvalidImage);
    }
    Ok(())
}

fn save_exchange(
    connection: &mut Connection,
    exchange: Exchange,
    timestamp: i64,
) -> Result<i64, HistoryError> {
    if exchange.question.is_empty()
        || exchange.question.len() > 4096
        || exchange.answer.is_empty()
        || exchange.answer.len() > MAX_REPLY
        || exchange.model.len() > 128
    {
        return Err(HistoryError::InvalidInput);
    }
    let transaction = connection.transaction()?;
    if let Some(id) = transaction
        .query_row(
            "SELECT conversation_id FROM messages WHERE completion=?1 AND role='user'",
            [&exchange.completion],
            |row| row.get(0),
        )
        .optional()?
    {
        return Ok(id);
    }
    let id = match exchange.existing {
        Some(id) => {
            validate_id(id)?;
            if transaction.execute(
                "UPDATE conversations SET updated_at=?1 WHERE id=?2",
                params![timestamp, id],
            )? == 0
            {
                return Err(HistoryError::Changed);
            }
            id
        }
        None => {
            transaction.execute("INSERT INTO conversations(title,created_at,updated_at,mode,width,height) VALUES (?1,?2,?2,?3,?4,?5)",
                params![local_title(exchange.mode, &exchange.question), timestamp, mode_name(exchange.mode), exchange.width, exchange.height])?;
            let id = transaction.last_insert_rowid();
            if exchange.preferences.save_screenshots {
                if let Some(png) = &exchange.png {
                    validate_png(png, exchange.width, exchange.height)?;
                    transaction.execute(
                        "INSERT INTO attachments VALUES (?1,?2,?3,'image/png',?4)",
                        params![id, exchange.width, exchange.height, png],
                    )?;
                }
            }
            id
        }
    };
    insert_messages(&transaction, id, &exchange, timestamp)?;
    transaction.commit()?;
    Ok(id)
}

fn insert_messages(
    tx: &Transaction<'_>,
    id: i64,
    exchange: &Exchange,
    timestamp: i64,
) -> Result<(), HistoryError> {
    let position: i64 = tx.query_row(
        "SELECT coalesce(max(position)+1,0) FROM messages WHERE conversation_id=?1",
        [id],
        |r| r.get(0),
    )?;
    if position >= (MAX_TURNS * 2) as i64 {
        return Err(HistoryError::ConversationLimit);
    }
    tx.execute("INSERT INTO messages(conversation_id,role,text,created_at,position,model,completion) VALUES (?1,'user',?2,?3,?4,NULL,?5)", params![id, exchange.question, timestamp, position, exchange.completion])?;
    tx.execute("INSERT INTO messages(conversation_id,role,text,created_at,position,model,completion) VALUES (?1,'assistant',?2,?3,?4,?5,?6)", params![id, exchange.answer, timestamp, position + 1, exchange.model, exchange.completion])?;
    Ok(())
}

fn detail(connection: &Connection, id: i64) -> Result<Detail, HistoryError> {
    let summary = connection
        .query_row(&format!("{SUMMARY_SQL} WHERE c.id=?1"), [id], summary_row)
        .optional()?
        .ok_or(HistoryError::NotFound)?;
    let mut statement = connection.prepare("SELECT id,role,text,created_at,model FROM messages WHERE conversation_id=?1 ORDER BY position LIMIT 12")?;
    let messages = statement
        .query_map([id], |row| {
            Ok(Message {
                id: row.get(0)?,
                role: row.get(1)?,
                text: row.get(2)?,
                created_at: row.get(3)?,
                model: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let can_restore =
        summary.has_image && turns(&messages).is_ok_and(|turns| validate_context(&turns).is_ok());
    Ok(Detail {
        conversation: summary,
        messages,
        can_restore,
    })
}

fn turns(messages: &[Message]) -> Result<Vec<Turn>, HistoryError> {
    if messages.is_empty() || !messages.len().is_multiple_of(2) || messages.len() > MAX_TURNS * 2 {
        return Err(HistoryError::ConversationLimit);
    }
    messages
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            if pair[0].role != "user" || pair[1].role != "assistant" {
                return Err(HistoryError::Unavailable);
            }
            Ok(Turn {
                question: pair[0].text.clone(),
                answer: pair[1].text.clone(),
            })
        })
        .collect()
}

fn attachment(connection: &Connection, detail: &Summary) -> Result<Vec<u8>, HistoryError> {
    let (png, width, height): (Vec<u8>, u32, u32) = connection.query_row("SELECT png,width,height FROM attachments WHERE conversation_id=?1 AND mime_type='image/png' AND length(png)<=?2",
        params![detail.id, MAX_PNG as i64], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).optional()?.ok_or(HistoryError::MissingImage)?;
    if (width, height) != (detail.width, detail.height) {
        return Err(HistoryError::InvalidImage);
    }
    validate_png(&png, width, height)?;
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, PathBuf, HistoryStore) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("history.sqlite3");
        let store = HistoryStore::new(Some(path.clone()));
        (directory, path, store)
    }

    fn sample_png() -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(4, 4)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    fn exchange(store: &HistoryStore, key: &str) -> Exchange {
        Exchange {
            epoch: store.epoch(),
            preferences: HistoryPreferences {
                enabled: true,
                save_screenshots: true,
                retention_days: Some(30),
            },
            existing: None,
            completion: key.into(),
            mode: Mode::Ask,
            model: "fixture-model".into(),
            question: "Synthetic question".into(),
            answer: "Fixture response".into(),
            width: 4,
            height: 4,
            png: Some(sample_png()),
        }
    }

    #[test]
    fn history_defaults_disabled_and_creates_database_only_when_requested() {
        let (_dir, path, store) = fixture();
        let defaults = HistoryPreferences::default();
        assert!(!defaults.enabled && !defaults.save_screenshots);
        assert_eq!(defaults.retention_days, Some(30));
        let mut disabled = exchange(&store, "disabled");
        disabled.preferences = defaults;
        assert_eq!(store.save(disabled).unwrap(), None);
        assert!(store.list("", 20, 0).unwrap().is_empty());
        assert!(!path.exists());
        store
            .maintain(
                HistoryPreferences {
                    enabled: true,
                    ..defaults
                },
                store.epoch(),
            )
            .unwrap();
        let connection = open(&path).unwrap();
        assert_eq!(
            connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            SCHEMA_VERSION
        );
        assert_eq!(
            connection
                .pragma_query_value(None, "foreign_keys", |row| row.get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    #[test]
    fn completed_turns_are_transactional_searchable_reopenable_and_idempotent() {
        let (_dir, path, store) = fixture();
        let id = store.save(exchange(&store, "first")).unwrap().unwrap();
        assert_eq!(store.save(exchange(&store, "first")).unwrap(), Some(id));
        let mut follow = exchange(&store, "follow");
        follow.existing = Some(id);
        follow.question = "Follow-up question".into();
        follow.answer = "Unique searchable content".into();
        assert_eq!(store.save(follow).unwrap(), Some(id));
        let second = store.save(exchange(&store, "second")).unwrap().unwrap();
        let reopened = HistoryStore::new(Some(path));
        let detail = reopened.detail(id).unwrap();
        assert_eq!(
            detail
                .messages
                .iter()
                .map(|message| message.role.as_str())
                .collect::<Vec<_>>(),
            ["user", "assistant", "user", "assistant"]
        );
        assert_eq!(detail.messages[2].text, "Follow-up question");
        assert_eq!(detail.messages[3].model.as_deref(), Some("fixture-model"));
        assert!(detail.can_restore);
        let restored = reopened.restore(id).unwrap();
        assert_eq!(restored.turns.len(), 2);
        assert_eq!(restored.turns[1].answer, "Unique searchable content");
        assert_eq!(restored.png, sample_png());
        assert_eq!(reopened.list("searchable", 20, 0).unwrap()[0].id, id);
        assert_eq!(reopened.list("", 1, 0).unwrap()[0].id, second);
        assert_eq!(reopened.list("", 1, 1).unwrap()[0].id, id);
        assert!(reopened.list("'%_ OR 1=1", 20, 0).unwrap().is_empty());
        reopened.rename(id, "Renamed title").unwrap();
        assert_eq!(reopened.list("Renamed", 20, 0).unwrap()[0].id, id);
        assert_eq!(
            reopened.rename(0, "Invalid"),
            Err(HistoryError::InvalidInput)
        );
        assert!(matches!(
            reopened.list("", 0, 0),
            Err(HistoryError::InvalidInput)
        ));
    }

    #[test]
    fn screenshot_consent_bounds_and_removal_preserve_text() {
        let (_dir, _path, store) = fixture();
        let mut no_image = exchange(&store, "without");
        no_image.preferences.save_screenshots = false;
        let id = store.save(no_image).unwrap().unwrap();
        assert!(!store.detail(id).unwrap().can_restore);
        assert!(matches!(store.restore(id), Err(HistoryError::MissingImage)));
        let mut invalid = exchange(&store, "invalid");
        invalid.png = Some(vec![0; MAX_PNG + 1]);
        assert_eq!(store.save(invalid), Err(HistoryError::InvalidImage));
        assert_eq!(store.list("", 20, 0).unwrap().len(), 1);
        let with_image = store.save(exchange(&store, "image")).unwrap().unwrap();
        store.clear(true).unwrap();
        assert!(!store.detail(with_image).unwrap().conversation.has_image);
        let mut follow = exchange(&store, "continued");
        follow.existing = Some(with_image);
        store.save(follow).unwrap();
        assert!(!store.detail(with_image).unwrap().conversation.has_image);
        assert_eq!(store.detail(with_image).unwrap().messages.len(), 4);
    }

    #[test]
    fn deletes_cascade_and_late_completions_cannot_recreate_removed_history() {
        let (_dir, path, store) = fixture();
        let id = store.save(exchange(&store, "saved")).unwrap().unwrap();
        let mut late = exchange(&store, "late");
        late.existing = Some(id);
        let initial_in_flight = exchange(&store, "late-initial");
        store.delete(id).unwrap();
        assert_eq!(store.save(late), Err(HistoryError::Changed));
        store.clear(false).unwrap();
        assert_eq!(store.save(initial_in_flight), Err(HistoryError::Changed));
        let mut stale_id = exchange(&store, "stale-id");
        stale_id.existing = Some(id);
        assert_eq!(store.save(stale_id), Err(HistoryError::Changed));
        let connection = open(&path).unwrap();
        let count = |table: &str| {
            connection
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
                    r.get::<_, i64>(0)
                })
                .unwrap()
        };
        assert_eq!(
            (
                count("conversations"),
                count("messages"),
                count("attachments")
            ),
            (0, 0, 0)
        );
    }

    #[test]
    fn retention_removes_expired_data_only_when_enabled() {
        let (_dir, path, store) = fixture();
        let old = store.save(exchange(&store, "old")).unwrap().unwrap();
        let fresh = store.save(exchange(&store, "fresh")).unwrap().unwrap();
        let connection = open(&path).unwrap();
        connection
            .execute(
                "UPDATE conversations SET updated_at=?1 WHERE id=?2",
                params![now() - 8 * 86400, old],
            )
            .unwrap();
        drop(connection);
        store
            .maintain(HistoryPreferences::default(), store.epoch())
            .unwrap();
        assert!(store.detail(old).is_ok());
        store
            .maintain(
                HistoryPreferences {
                    enabled: true,
                    retention_days: Some(7),
                    ..Default::default()
                },
                store.epoch(),
            )
            .unwrap();
        assert!(matches!(store.detail(old), Err(HistoryError::NotFound)));
        assert!(store.detail(fresh).is_ok());
    }

    #[test]
    fn failed_migration_and_unreadable_database_preserve_original() {
        let (_dir, path, store) = fixture();
        let connection = Connection::open(&path).unwrap();
        connection.execute_batch("CREATE TABLE conversations(original TEXT); INSERT INTO conversations VALUES ('fixture');").unwrap();
        drop(connection);
        assert!(matches!(
            store.list("", 20, 0),
            Err(HistoryError::Migration)
        ));
        let original = Connection::open(&path).unwrap();
        assert_eq!(
            original
                .query_row("SELECT original FROM conversations", [], |row| row
                    .get::<_, String>(0))
                .unwrap(),
            "fixture"
        );
        assert_eq!(
            original
                .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            0
        );
        let (_dir, corrupt_path, corrupt_store) = fixture();
        std::fs::write(&corrupt_path, b"unreadable fixture").unwrap();
        assert!(corrupt_store.list("", 20, 0).is_err());
        assert_eq!(std::fs::read(corrupt_path).unwrap(), b"unreadable fixture");
    }
}
