//! SQLite storage for links and settings. Same file and schema as the Electron app
//! (`%APPDATA%\wow-addon-manager\addons.db`), so existing links carry over.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::Value;

use crate::model::{FLAVOR, Settings, Source};

#[derive(Clone, Debug)]
pub struct LinkRow {
    pub id: i64,
    pub repo: String,
    pub source: Source,
    pub folders: Vec<String>,
    pub installed_tag: Option<String>,
    pub latest_tag: Option<String>,
    pub latest_published: Option<String>,
    pub last_checked: Option<i64>,
    pub error: Option<String>,
}

/// Fields to change. `Some(None)` clears a nullable column.
#[derive(Default)]
pub struct LinkPatch {
    pub folders: Option<Vec<String>>,
    pub source: Option<Source>,
    pub installed_tag: Option<Option<String>>,
    pub latest_tag: Option<Option<String>>,
    pub latest_published: Option<Option<String>>,
    pub last_checked: Option<Option<i64>>,
    pub error: Option<Option<String>>,
}

pub struct Store {
    db: Connection,
}

/// `%APPDATA%\wow-addon-manager`, the folder the Electron app pinned.
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("wow-addon-manager")
}

type Result<T> = rusqlite::Result<T>;

impl Store {
    pub fn open(file: &Path) -> Result<Store> {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        Store::init(Connection::open(file)?)
    }

    pub fn memory() -> Result<Store> {
        Store::init(Connection::open_in_memory()?)
    }

    fn init(db: Connection) -> Result<Store> {
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS links (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               flavor TEXT NOT NULL,
               repo TEXT NOT NULL,
               folders TEXT NOT NULL DEFAULT '[]',
               installed_tag TEXT,
               latest_tag TEXT,
               latest_published TEXT,
               last_checked INTEGER,
               error TEXT,
               UNIQUE (flavor, repo)
             );
             CREATE TABLE IF NOT EXISTS settings (
               key TEXT PRIMARY KEY,
               value TEXT NOT NULL
             );",
        )?;
        // Migration: where updates come from (auto | releases | tags | code).
        let has_source = db
            .prepare("PRAGMA table_info(links)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .filter_map(|c| c.ok())
            .any(|c| c == "source");
        if !has_source {
            db.execute_batch("ALTER TABLE links ADD COLUMN source TEXT NOT NULL DEFAULT 'auto'")?;
        }
        Ok(Store { db })
    }

    fn to_row(r: &Row) -> Result<LinkRow> {
        let folders: String = r.get("folders")?;
        Ok(LinkRow {
            id: r.get("id")?,
            repo: r.get("repo")?,
            source: Source::from_id(&r.get::<_, String>("source")?),
            folders: serde_json::from_str(&folders).unwrap_or_default(),
            installed_tag: r.get("installed_tag")?,
            latest_tag: r.get("latest_tag")?,
            latest_published: r.get("latest_published")?,
            last_checked: r.get("last_checked")?,
            error: r.get("error")?,
        })
    }

    pub fn list_links(&self) -> Result<Vec<LinkRow>> {
        let mut st = self.db.prepare("SELECT * FROM links WHERE flavor = ?1 ORDER BY id")?;
        st.query_map([FLAVOR], Store::to_row)?.collect()
    }

    pub fn get_link(&self, id: i64) -> Result<Option<LinkRow>> {
        self.db.query_row("SELECT * FROM links WHERE id = ?1", [id], Store::to_row).optional()
    }

    pub fn find_link(&self, repo: &str) -> Result<Option<LinkRow>> {
        self.db
            .query_row("SELECT * FROM links WHERE flavor = ?1 AND repo = ?2 COLLATE NOCASE", params![FLAVOR, repo], Store::to_row)
            .optional()
    }

    pub fn add_link(&self, repo: &str, folders: &[String]) -> Result<i64> {
        let folders = serde_json::to_string(folders).unwrap_or_else(|_| "[]".into());
        self.db.execute("INSERT INTO links (flavor, repo, folders) VALUES (?1, ?2, ?3)", params![FLAVOR, repo, folders])?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn update_link(&self, id: i64, p: LinkPatch) -> Result<()> {
        let set = |col: &str, v: &dyn rusqlite::ToSql| -> Result<()> {
            self.db.execute(&format!("UPDATE links SET {col} = ?1 WHERE id = ?2"), params![v, id]).map(|_| ())
        };
        if let Some(v) = &p.folders {
            set("folders", &serde_json::to_string(v).unwrap_or_else(|_| "[]".into()))?;
        }
        if let Some(v) = p.source {
            set("source", &v.id())?;
        }
        if let Some(v) = &p.installed_tag {
            set("installed_tag", v)?;
        }
        if let Some(v) = &p.latest_tag {
            set("latest_tag", v)?;
        }
        if let Some(v) = &p.latest_published {
            set("latest_published", v)?;
        }
        if let Some(v) = &p.last_checked {
            set("last_checked", v)?;
        }
        if let Some(v) = &p.error {
            set("error", v)?;
        }
        Ok(())
    }

    pub fn delete_link(&self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM links WHERE id = ?1", [id]).map(|_| ())
    }

    /// Settings are stored as JSON values under the Electron app's camelCase keys.
    pub fn get_settings(&self) -> Settings {
        let mut s = Settings::default();
        let Ok(mut st) = self.db.prepare("SELECT key, value FROM settings") else { return s };
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)));
        for (k, v) in rows.into_iter().flatten().flatten() {
            let Ok(v) = serde_json::from_str::<Value>(&v) else { continue };
            match k.as_str() {
                "wowRoot" => s.wow_root = v.as_str().unwrap_or(&s.wow_root).to_owned(),
                "autoUpdate" => s.auto_update = v.as_bool().unwrap_or(s.auto_update),
                "checkIntervalMin" => s.check_interval_min = v.as_u64().map_or(s.check_interval_min, |n| n as u32),
                "githubToken" => s.github_token = v.as_str().unwrap_or("").to_owned(),
                _ => {}
            }
        }
        s
    }

    pub fn set_settings(&self, s: &Settings) -> Result<()> {
        let mut st = self.db.prepare(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )?;
        let pairs = [
            ("wowRoot", Value::from(s.wow_root.as_str())),
            ("autoUpdate", Value::from(s.auto_update)),
            ("checkIntervalMin", Value::from(s.check_interval_min)),
            ("githubToken", Value::from(s.github_token.as_str())),
        ];
        for (k, v) in pairs {
            st.execute(params![k, v.to_string()])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_round_trip_and_patch() {
        let s = Store::memory().unwrap();
        let id = s.add_link("a/b", &["B".into(), "B_Opt".into()]).unwrap();
        assert!(s.find_link("A/B").unwrap().is_some(), "repo lookup ignores case");
        s.update_link(id, LinkPatch { latest_tag: Some(Some("v2".into())), source: Some(Source::Tags), ..Default::default() }).unwrap();
        let l = s.get_link(id).unwrap().unwrap();
        assert_eq!((l.latest_tag.as_deref(), l.source, l.folders.len()), (Some("v2"), Source::Tags, 2));
        s.update_link(id, LinkPatch { latest_tag: Some(None), ..Default::default() }).unwrap();
        assert!(s.get_link(id).unwrap().unwrap().latest_tag.is_none());
        s.delete_link(id).unwrap();
        assert!(s.get_link(id).unwrap().is_none());
    }

    #[test]
    fn settings_use_the_electron_keys() {
        let s = Store::memory().unwrap();
        assert_eq!(s.get_settings(), Settings::default());
        let want = Settings { wow_root: r"D:\WoW".into(), auto_update: true, check_interval_min: 15, github_token: "t".into() };
        s.set_settings(&want).unwrap();
        assert_eq!(s.get_settings(), want);
    }
}
