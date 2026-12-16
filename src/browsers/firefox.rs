//! Firefox history, cleared inside its own database.
//!
//! Firefox keeps the history and the bookmarks in one file, `places.sqlite`,
//! and site icons in `favicons.sqlite`: they are edited, never deleted.
//! [`clear`] works only if every step succeeds, in this order:
//!
//! 1. both databases are copied to Marge's folder, and the copies checked;
//! 2. visits go, then pages that are not bookmarked, in one exclusive
//!    transaction (refused while Firefox holds the file);
//! 3. the bookmarks are compared with what they were before: any difference,
//!    or a damaged file, cancels the transaction;
//! 4. icons of sites that are not bookmarked go from `favicons.sqlite`.
//!
//! The copies hold the history: they are deleted after [`KEEP_DAYS`].

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rusqlite::{Connection, OpenFlags, TransactionBehavior};

use crate::i18n::{tr, trf};
use crate::{Error, Result, safety};

pub const PLACES: &str = "places.sqlite";
const FAVICONS: &str = "favicons.sqlite";
/// How long the copies made before clearing are kept.
pub const KEEP_DAYS: u64 = 7;

/// Where the copies go: a folder of Marge's own.
pub fn backup_dir() -> Option<PathBuf> {
    Some(crate::system::places::log_dir()?.join("firefox-backups"))
}

/// Clears the history of the profile holding this `places.sqlite`. Firefox
/// must be closed. Returns the folder of the copies.
pub fn clear(places: &Path) -> Result<PathBuf> {
    if !safety::firefox_history_allowed(places) {
        return Err(Error::Protected {
            path: places.to_path_buf(),
        });
    }
    clear_into(places, &backup_dir().ok_or(Error::NoHome)?)
}

fn clear_into(places: &Path, backups: &Path) -> Result<PathBuf> {
    let favicons = places.with_file_name(FAVICONS);
    let folder = new_folder(backups, places)?;
    backup(places, &folder.join(PLACES))?;
    if favicons.is_file() {
        backup(&favicons, &folder.join(FAVICONS))?;
    }
    let Some(kept) = clear_places(places).map_err(sql)? else {
        return Err(Error::Browser(
            tr("les favoris de Firefox auraient changé, rien n'a été effacé").into(),
        ));
    };
    if favicons.is_file() {
        clear_favicons(&favicons, &kept).map_err(sql)?;
    }
    Ok(folder)
}

fn sql(e: rusqlite::Error) -> Error {
    Error::Browser(trf("historique de Firefox : {}", &[&e]))
}

/// Deletes copies older than [`KEEP_DAYS`].
pub fn purge_backups() {
    if let Some(dir) = backup_dir() {
        purge(&dir, SystemTime::now(), safety::own_firefox_backup);
    }
}

fn purge(dir: &Path, now: SystemTime, allowed: impl Fn(&Path) -> bool) {
    let keep = Duration::from_secs(KEEP_DAYS * 86_400);
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > keep));
        if old && allowed(&e.path()) {
            // Retried at the next launch.
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

/// A new folder for the copies of this profile, readable by the user only.
fn new_folder(backups: &Path, places: &Path) -> Result<PathBuf> {
    fs::create_dir_all(backups).map_err(|e| Error::io(backups, e))?;
    let profile = places
        .parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let millis = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let folder = backups.join(format!("{millis}-{profile}"));
    fs::create_dir(&folder).map_err(|e| Error::io(&folder, e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700))
            .map_err(|e| Error::io(&folder, e))?;
    }
    Ok(folder)
}

/// Opens an existing database, without waiting if Firefox holds it.
fn open(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    c.busy_timeout(Duration::ZERO)?;
    // Overwrite what is deleted, rather than leaving it in free pages.
    c.pragma_update(None, "secure_delete", "ON")?;
    Ok(c)
}

/// A complete copy of `from` (write-ahead log included), checked.
fn backup(from: &Path, to: &Path) -> Result<()> {
    let copy = || -> rusqlite::Result<bool> {
        open(from)?.execute("VACUUM INTO ?1", [to.to_string_lossy()])?;
        sound(&open(to)?)
    };
    match copy() {
        Ok(true) => Ok(()),
        Ok(false) => Err(Error::Browser(
            tr("copie de l'historique de Firefox illisible, rien n'a été effacé").into(),
        )),
        Err(e) => Err(sql(e)),
    }
}

fn sound(c: &Connection) -> rusqlite::Result<bool> {
    c.query_row("PRAGMA quick_check(1)", [], |r| r.get::<_, String>(0))
        .map(|s| s == "ok")
}

fn has_table(c: &Connection, table: &str) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        [table],
        |r| r.get(0),
    )
}

fn has_column(c: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
        [table, column],
        |r| r.get(0),
    )
}

/// Every bookmark, with its address: must not change.
fn bookmarks(c: &Connection) -> rusqlite::Result<Vec<String>> {
    c.prepare(
        "SELECT quote(b.id) || quote(b.type) || quote(b.fk) || quote(b.parent)
             || quote(b.position) || quote(b.title) || quote(b.guid) || quote(p.url)
         FROM moz_bookmarks b LEFT JOIN moz_places p ON p.id = b.fk ORDER BY b.id",
    )?
    .query_map([], |r| r.get(0))?
    .collect()
}

/// Pages the bookmarks or keywords need.
const KEPT: &str = "foreign_count > 0
    OR id IN (SELECT fk FROM moz_bookmarks WHERE fk IS NOT NULL)";

/// Removes visits and pages that are not bookmarked. Returns the addresses
/// of the pages kept, or `None` (nothing changed) had the bookmarks suffered.
fn clear_places(path: &Path) -> rusqlite::Result<Option<HashSet<String>>> {
    let mut c = open(path)?;
    // Dropped without a commit (any `?` below), it is rolled back.
    let tx = c.transaction_with_behavior(TransactionBehavior::Exclusive)?;
    let before = bookmarks(&tx)?;
    for table in [
        "moz_historyvisits_extra",
        "moz_historyvisits",
        "moz_inputhistory",
        "moz_places_metadata",
        "moz_places_metadata_search_queries",
        "moz_newtab_shortcuts_interaction",
    ] {
        if has_table(&tx, table)? {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
    }
    for table in ["moz_annos", "moz_places_extra"] {
        if has_table(&tx, table)? {
            tx.execute(
                &format!(
                    "DELETE FROM {table}
                     WHERE place_id NOT IN (SELECT id FROM moz_places WHERE {KEPT})"
                ),
                [],
            )?;
        }
    }
    tx.execute(&format!("DELETE FROM moz_places WHERE NOT ({KEPT})"), [])?;
    tx.execute(
        "UPDATE moz_places SET visit_count = 0, last_visit_date = NULL, typed = 0",
        [],
    )?;
    if has_column(&tx, "moz_places", "recalc_frecency")? {
        tx.execute("UPDATE moz_places SET recalc_frecency = 1", [])?;
    }
    if has_table(&tx, "moz_origins")? && has_column(&tx, "moz_places", "origin_id")? {
        tx.execute(
            "DELETE FROM moz_origins WHERE id NOT IN
                 (SELECT origin_id FROM moz_places WHERE origin_id IS NOT NULL)",
            [],
        )?;
    }
    if bookmarks(&tx)? != before || !sound(&tx)? {
        return Ok(None);
    }
    let kept = tx
        .prepare("SELECT url FROM moz_places WHERE url IS NOT NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    tx.commit()?;
    truncate_log(&c);
    Ok(Some(kept))
}

/// The write-ahead log still holds the old pages: empties it. Not fatal,
/// Firefox does it as well.
fn truncate_log(c: &Connection) {
    let _ = c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
}

/// Host (and port) of an address, lower case.
fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?.to_lowercase();
    (!host.is_empty()).then_some(host)
}

/// Removes the icons of every page but `kept`.
fn clear_favicons(path: &Path, kept: &HashSet<String>) -> rusqlite::Result<()> {
    let hosts: HashSet<String> = kept.iter().filter_map(|u| host(u)).collect();
    let mut c = open(path)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Exclusive)?;
    let rows = |sql: &str| -> rusqlite::Result<Vec<(i64, String)>> {
        tx.prepare(sql)?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    };
    for (id, url) in rows("SELECT id, page_url FROM moz_pages_w_icons")? {
        if !kept.contains(&url) {
            tx.execute("DELETE FROM moz_icons_to_pages WHERE page_id = ?1", [id])?;
            tx.execute("DELETE FROM moz_pages_w_icons WHERE id = ?1", [id])?;
        }
    }
    // Icons of a whole site (`/favicon.ico`) are linked to no page.
    let orphans = rows(
        "SELECT id, icon_url FROM moz_icons
         WHERE id NOT IN (SELECT icon_id FROM moz_icons_to_pages)",
    )?;
    for (id, url) in orphans {
        if !host(&url).is_some_and(|h| hosts.contains(&h)) {
            tx.execute("DELETE FROM moz_icons WHERE id = ?1", [id])?;
        }
    }
    tx.commit()?;
    truncate_log(&c);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A profile with the tables of Firefox that matter: one page visited,
    /// one bookmarked and visited, one with a keyword.
    fn profile(dir: &Path) -> PathBuf {
        let places = dir.join(PLACES);
        let c = Connection::open(&places).unwrap();
        c.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE moz_origins (id INTEGER PRIMARY KEY, host TEXT);
             CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url TEXT, title TEXT,
                 visit_count INTEGER DEFAULT 0, typed INTEGER DEFAULT 0,
                 last_visit_date INTEGER, foreign_count INTEGER DEFAULT 0,
                 origin_id INTEGER REFERENCES moz_origins(id),
                 recalc_frecency INTEGER DEFAULT 0);
             CREATE TABLE moz_historyvisits (id INTEGER PRIMARY KEY, place_id INTEGER);
             CREATE TABLE moz_inputhistory (place_id INTEGER, input TEXT,
                 PRIMARY KEY (place_id, input));
             CREATE TABLE moz_annos (id INTEGER PRIMARY KEY, place_id INTEGER);
             CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER,
                 parent INTEGER, position INTEGER, title TEXT, guid TEXT);
             INSERT INTO moz_origins VALUES (1, 'seen.example'), (2, 'kept.example');
             INSERT INTO moz_places VALUES
                 (1, 'https://seen.example/secret-page', 'S', 4, 1, 99, 0, 1, 0),
                 (2, 'https://kept.example/a', 'K', 2, 0, 98, 1, 2, 0),
                 (3, 'https://kept.example/keyword', 'W', 1, 0, 97, 1, 2, 0);
             INSERT INTO moz_historyvisits (place_id) VALUES (1), (1), (2), (3);
             INSERT INTO moz_inputhistory VALUES (1, 'se');
             INSERT INTO moz_annos (place_id) VALUES (1), (2);
             INSERT INTO moz_bookmarks VALUES
                 (1, 2, NULL, 0, 0, 'root', 'r'), (2, 1, 2, 1, 0, 'Kept', 'k');",
        )
        .unwrap();
        let f = Connection::open(dir.join(FAVICONS)).unwrap();
        f.execute_batch(
            "CREATE TABLE moz_icons (id INTEGER PRIMARY KEY, icon_url TEXT, root INTEGER);
             CREATE TABLE moz_pages_w_icons (id INTEGER PRIMARY KEY, page_url TEXT);
             CREATE TABLE moz_icons_to_pages (page_id INTEGER, icon_id INTEGER,
                 PRIMARY KEY (page_id, icon_id));
             INSERT INTO moz_icons VALUES
                 (1, 'https://seen.example/i.png', 0), (2, 'https://cdn.example/k.png', 0),
                 (3, 'https://seen.example/favicon.ico', 1),
                 (4, 'https://kept.example/favicon.ico', 1);
             INSERT INTO moz_pages_w_icons VALUES
                 (1, 'https://seen.example/secret-page'), (2, 'https://kept.example/a');
             INSERT INTO moz_icons_to_pages VALUES (1, 1), (2, 2);",
        )
        .unwrap();
        places
    }

    fn count(db: &Path, sql: &str) -> i64 {
        Connection::open(db)
            .unwrap()
            .query_row(sql, [], |r| r.get(0))
            .unwrap()
    }

    fn ids(db: &Path, table: &str) -> Vec<i64> {
        Connection::open(db)
            .unwrap()
            .prepare(&format!("SELECT id FROM {table} ORDER BY id"))
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    }

    #[test]
    fn visits_and_icons_go_bookmarks_stay() {
        let dir = crate::system::fs::test_dir();
        let places = profile(dir.path());
        let icons = dir.path().join(FAVICONS);
        let before = bookmarks(&Connection::open(&places).unwrap()).unwrap();

        let copies = clear_into(&places, &dir.path().join("backups")).unwrap();

        assert_eq!(count(&places, "SELECT count(*) FROM moz_historyvisits"), 0);
        assert_eq!(count(&places, "SELECT count(*) FROM moz_inputhistory"), 0);
        assert_eq!(ids(&places, "moz_places"), [2, 3]);
        assert_eq!(ids(&places, "moz_origins"), [2]);
        assert_eq!(count(&places, "SELECT count(*) FROM moz_annos"), 1);
        assert_eq!(count(&places, "SELECT sum(visit_count) FROM moz_places"), 0);
        let after = bookmarks(&Connection::open(&places).unwrap()).unwrap();
        assert_eq!(after, before);
        assert_eq!(ids(&icons, "moz_icons"), [2, 4]);
        assert_eq!(ids(&icons, "moz_pages_w_icons"), [2]);

        // Nothing left in the freed pages, nor in the log.
        for e in fs::read_dir(dir.path()).unwrap().flatten() {
            if e.path().is_file() {
                let raw = fs::read(e.path()).unwrap();
                assert!(
                    !raw.windows(11).any(|w| w == b"secret-page"),
                    "{:?}",
                    e.path()
                );
            }
        }

        // The copies hold everything as it was.
        assert_eq!(ids(&copies.join(PLACES), "moz_places"), [1, 2, 3]);
        assert_eq!(ids(&copies.join(FAVICONS), "moz_icons"), [1, 2, 3, 4]);
    }

    #[test]
    fn nothing_changes_while_firefox_holds_the_file() {
        let dir = crate::system::fs::test_dir();
        let places = profile(dir.path());
        let firefox = Connection::open(&places).unwrap();
        firefox.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(clear_into(&places, &dir.path().join("backups")).is_err());
        firefox.execute_batch("ROLLBACK").unwrap();
        assert_eq!(ids(&places, "moz_places"), [1, 2, 3]);
    }

    #[test]
    fn an_unknown_schema_is_left_as_it_was() {
        let dir = crate::system::fs::test_dir();
        let places = profile(dir.path());
        Connection::open(&places)
            .unwrap()
            .execute_batch("ALTER TABLE moz_places DROP COLUMN typed")
            .unwrap();
        assert!(clear_into(&places, &dir.path().join("backups")).is_err());
        assert_eq!(count(&places, "SELECT count(*) FROM moz_historyvisits"), 4);
        assert_eq!(ids(&places, "moz_places"), [1, 2, 3]);
    }

    #[test]
    fn a_bookmark_lost_on_the_way_cancels_everything() {
        let dir = crate::system::fs::test_dir();
        let places = profile(dir.path());
        Connection::open(&places)
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER t AFTER DELETE ON moz_historyvisits
                 BEGIN DELETE FROM moz_bookmarks WHERE id = 2; END",
            )
            .unwrap();
        assert!(clear_into(&places, &dir.path().join("backups")).is_err());
        assert_eq!(ids(&places, "moz_bookmarks"), [1, 2]);
        assert_eq!(count(&places, "SELECT count(*) FROM moz_historyvisits"), 4);
    }

    #[test]
    fn copies_go_after_a_week() {
        let dir = crate::system::fs::test_dir();
        let old = dir.path().join("1-abc.default");
        fs::create_dir(&old).unwrap();
        let in_days = |d: u64| SystemTime::now() + Duration::from_secs(d * 86_400);
        purge(dir.path(), in_days(KEEP_DAYS - 1), |_| true);
        assert!(old.exists());
        purge(dir.path(), in_days(KEEP_DAYS + 1), |_| false);
        assert!(old.exists(), "the safety rule decides");
        purge(dir.path(), in_days(KEEP_DAYS + 1), |_| true);
        assert!(!old.exists());
    }

    #[test]
    fn refuses_a_file_outside_the_firefox_profiles() {
        let dir = crate::system::fs::test_dir();
        let places = profile(dir.path());
        assert!(matches!(clear(&places), Err(Error::Protected { .. })));
        assert_eq!(ids(&places, "moz_places"), [1, 2, 3]);
    }

    /// `MARGE_FIREFOX_PROFILE=<throwaway profile> cargo test real_schema -- --ignored`
    #[test]
    #[ignore = "needs a throwaway profile made by Firefox"]
    fn real_schema() {
        let dir = PathBuf::from(std::env::var_os("MARGE_FIREFOX_PROFILE").unwrap());
        let places = dir.join(PLACES);
        let before = bookmarks(&Connection::open(&places).unwrap()).unwrap();
        clear_into(&places, &dir.join("marge-backups")).unwrap();
        let after = bookmarks(&Connection::open(&places).unwrap()).unwrap();
        assert_eq!(after, before);
        assert_eq!(count(&places, "SELECT count(*) FROM moz_historyvisits"), 0);
    }

    #[test]
    fn hosts() {
        assert_eq!(host("https://A.example/x"), Some("a.example".into()));
        assert_eq!(host("http://a:8080?q"), Some("a:8080".into()));
        assert_eq!(host("place:sort=8"), None);
    }
}
