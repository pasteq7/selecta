use super::*;
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Appearance {
    pub theme: String,
    pub scale: u16,
    #[serde(default = "default_font")]
    pub font: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<CustomTheme>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomTheme {
    pub background: String,
    pub text: String,
    pub accent: String,
    /// Built-in theme the colours started from; its panel/line/muted shades are kept until background or text change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}
const PRESETS: [&str; 11] = [
    "kanagawa",
    "dark",
    "light",
    "graphite",
    "paper",
    "spotlight",
    "dusk",
    "dracula",
    "nord",
    "nord-snow",
    "rose-pine-dawn",
];
fn default_font() -> String {
    "system".into()
}
const FONTS: [&str; 8] = [
    "system",
    "inter",
    "manrope",
    "plex",
    "atkinson",
    "source-serif",
    "jetbrains-mono",
    "custom",
];
fn hex_color(v: &str) -> bool {
    v.len() == 7 && v.starts_with('#') && v[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
impl Service {
    pub fn appearance(&self) -> Result<Appearance> {
        let raw: Option<String> = self
            .preferences()?
            .query_row("SELECT json FROM ui_settings WHERE id=1", [], |r| r.get(0))
            .optional()
            .map_err(err)?;
        raw.map(|s| serde_json::from_str(&s).map_err(err))
            .unwrap_or(Ok(Appearance {
                theme: "kanagawa".into(),
                scale: 100,
                font: default_font(),
                custom: None,
            }))
    }
    pub fn save_appearance(&self, a: Appearance) -> Result<()> {
        let custom_ok = a.custom.as_ref().is_none_or(|c| {
            [&c.background, &c.text, &c.accent]
                .into_iter()
                .all(|v| hex_color(v))
                && c.base.as_deref().is_none_or(|b| PRESETS.contains(&b))
        });
        if !(PRESETS.contains(&a.theme.as_str()) || a.theme == "album" || a.theme == "custom")
            || !(80..=160).contains(&a.scale)
            || !FONTS.contains(&a.font.as_str())
            || !custom_ok
            || (a.theme == "custom" && a.custom.is_none())
        {
            return Err("Invalid appearance".into());
        }
        self.preferences()?
            .execute(
                "INSERT OR REPLACE INTO ui_settings VALUES(1,?)",
                [serde_json::to_string(&a).map_err(err)?],
            )
            .map_err(err)?;
        Ok(())
    }
    pub fn shelve(&self, ids: Vec<String>, state: &str) -> Result<String> {
        if ids.is_empty()
            || ids.len() > 1000
            || !["wish", "rejected", "removed", "available"].contains(&state)
        {
            return Err("Choose 1–1,000 records and a valid shelf action".into());
        }
        let mut db = self.lib.connect()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let undo = format!("{}-{}", timestamp(), self.id());
        for id in ids {
            let r = self.record(&id)?;
            let prior: Option<String> = tx
                .query_row("SELECT state FROM shelf WHERE id=?", [&id], |r| r.get(0))
                .optional()
                .map_err(err)?;
            tx.execute("INSERT INTO shelf VALUES(?1,?2,?3,?4,?5) ON CONFLICT(id) DO UPDATE SET state=excluded.state,json=excluded.json,undo=excluded.undo,updated=excluded.updated",params![id,state,serde_json::to_string(&r).map_err(err)?,serde_json::to_string(&json!({"token":undo,"state":prior.unwrap_or("available".into())})).map_err(err)?,timestamp()as i64]).map_err(err)?;
        }
        tx.execute(
            "UPDATE discovery_meta SET value=value+1 WHERE key='feedback_revision'",
            [],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        self.cancel_generation();
        Ok(undo)
    }
    pub fn undo(&self, token: &str) -> Result<usize> {
        if token.len() > 80 {
            return Err("Invalid Undo token".into());
        }
        let mut db = self.lib.connect()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let count=tx.execute("UPDATE shelf SET state=json_extract(undo,'$.state'),undo=NULL WHERE json_extract(undo,'$.token')=?",[token]).map_err(err)?;
        tx.execute(
            "UPDATE discovery_meta SET value=value+1 WHERE key='feedback_revision'",
            [],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        self.cancel_generation();
        Ok(count)
    }
    pub fn shelf_page(&self, state: &str, group: &str, offset: usize) -> Result<Value> {
        if !["wish", "rejected"].contains(&state)
            || !["genre", "folder"].contains(&group)
            || offset > 100000
        {
            return Err("Invalid Wishlist page".into());
        }
        // Before counting, so a deleted album's record is already back on the Wishlist.
        let _ = self.release_unowned();
        let db = self.lib.connect()?;
        let count: i64 = db
            .query_row("SELECT count(*) FROM shelf WHERE state=?", [state], |r| {
                r.get(0)
            })
            .map_err(err)?;
        let order = if group == "genre" {
            "json_extract(json,'$.candidate.genre')"
        } else {
            "json_extract(json,'$.scopeLabel')"
        };
        let ids=db.prepare(&format!("SELECT id FROM shelf WHERE state=?1 ORDER BY {order},updated DESC,id LIMIT 50 OFFSET ?2")).map_err(err)?.query_map(params![state,offset as i64],|r|r.get::<_,String>(0)).map_err(err)?.collect::<std::result::Result<Vec<_>,_>>().map_err(err)?;
        Ok(json!({"total":count,"offset":offset,"records":self.records(ids)?}))
    }
    /// Wishlist records an import marked owned go back to the Wishlist once the library no
    /// longer holds them (the album was deleted). Runs once per library revision.
    pub(super) fn release_unowned(&self) -> Result<usize> {
        let revision = self.lib.revision()?;
        let mut db = self.lib.connect()?;
        let checked: Option<i64> = db
            .query_row(
                "SELECT value FROM discovery_meta WHERE key='owned_revision'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        if checked == Some(revision) {
            return Ok(0);
        }
        let any: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM shelf WHERE state='owned')",
                [],
                |r| r.get(0),
            )
            .map_err(err)?;
        // Loaded after reading the revision: a newer library only makes the next check rerun.
        let owned = if any {
            Some(super::context::Owned::load(&db)?)
        } else {
            None
        };
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let mut released = vec![];
        if let Some(owned) = &owned {
            let mut stmt = tx
                .prepare("SELECT id,json FROM shelf WHERE state='owned'")
                .map_err(err)?;
            for row in stmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .map_err(err)?
            {
                let (id, raw) = row.map_err(err)?;
                let Ok(record) = serde_json::from_str::<Record>(&raw) else {
                    continue;
                };
                if !owned.contains(&record.candidate) {
                    released.push(id);
                }
            }
        }
        for id in &released {
            tx.execute(
                "UPDATE shelf SET state='wish',undo=NULL,updated=?2 WHERE id=?1 AND state='owned'",
                params![id, timestamp() as i64],
            )
            .map_err(err)?;
        }
        if !released.is_empty() {
            tx.execute(
                "UPDATE discovery_meta SET value=value+1 WHERE key='feedback_revision'",
                [],
            )
            .map_err(err)?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO discovery_meta VALUES('owned_revision',?1)",
            [revision],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        Ok(released.len())
    }
    pub fn export(&self, csv: bool) -> Result<String> {
        let db = self.lib.connect()?;
        let mut stmt = db
            .prepare("SELECT id FROM shelf WHERE state='wish' ORDER BY updated DESC,id")
            .map_err(err)?;
        let mut out = if csv {
            "Artist,Title,Kind,Year,Edition,Genre,Scope\r\n".to_owned()
        } else {
            String::new()
        };
        for id in stmt.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
            let r = self.record(&id.map_err(err)?)?;
            let c = r.candidate;
            let fields = [
                c.artist,
                c.title,
                c.kind,
                c.year.map(|y| y.to_string()).unwrap_or_default(),
                c.edition.unwrap_or_default(),
                c.genre,
                r.scope_label,
            ];
            if csv {
                out.push_str(
                    &fields
                        .iter()
                        .map(|s| csv_cell(s))
                        .collect::<Vec<_>>()
                        .join(","),
                );
                out.push_str("\r\n");
            } else {
                out.push_str(&fields.join(" · "));
                out.push('\n');
            }
            if out.len() > 16 * 1024 * 1024 {
                return Err("Export exceeds 16 MiB; narrow the shelf first".into());
            }
        }
        Ok(out)
    }
}
fn csv_cell(s: &str) -> String {
    let formula =
        s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\t', '\r', '\n']);
    format!(
        "\"{}{}\"",
        if formula { "'" } else { "" },
        s.replace('"', "\"\"")
    )
}
// Only tracks physically inside this successful import's newly published albums qualify.
pub fn reconcile_import(lib: &library::Library, root: i64, published: &[PathBuf]) -> Result<usize> {
    let mut db = lib.connect()?;
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='shelf')",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !exists {
        return Ok(0);
    }
    let root_path: String = db
        .query_row("SELECT path FROM roots WHERE id=?", [root], |r| r.get(0))
        .map_err(err)?;
    let root_path = std::fs::canonicalize(root_path).map_err(err)?;
    let mut new = vec![];
    for path in published {
        let relative = path
            .strip_prefix(&root_path)
            .map_err(|_| "Published path outside root")?
            .to_string_lossy()
            .replace('\\', "/");
        let prefix = format!("{relative}/");
        let rows=db.prepare("SELECT artist,title,album_artist,album,year,edition FROM library_tracks WHERE root_id=?1 AND removed=0 AND (relative=?3 OR substr(relative,1,length(?2))=?2)").map_err(err)?.query_map(params![root,prefix,relative],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,Option<u32>>(4)?,r.get::<_,String>(5)?))).map_err(err)?.collect::<std::result::Result<Vec<_>,_>>().map_err(err)?;
        new.extend(rows);
    }
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let mut remove = vec![];
    {
        let mut stmt = tx
            .prepare("SELECT id,json FROM shelf WHERE state='wish'")
            .map_err(err)?;
        for row in stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(err)?
        {
            let (id, raw) = row.map_err(err)?;
            let c = serde_json::from_str::<Record>(&raw).map_err(err)?.candidate;
            if new.iter().any(|(artist, title, aa, album, year, edition)| {
                let (a, t) = if c.kind == "track" {
                    (artist, title)
                } else {
                    (aa, album)
                };
                norm(a) == norm(&c.artist)
                    && norm(t) == norm(&c.title)
                    && c.year.is_none_or(|y| Some(y) == *year)
                    && c.edition.as_ref().is_none_or(|e| norm(e) == norm(edition))
            }) {
                remove.push(id);
            }
        }
    }
    for id in &remove {
        tx.execute("UPDATE shelf SET state='owned',undo=NULL WHERE id=?", [id])
            .map_err(err)?;
    }
    if !remove.is_empty() {
        tx.execute(
            "UPDATE discovery_meta SET value=value+1 WHERE key='feedback_revision'",
            [],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)?;
    Ok(remove.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn m4_csv_formula_neutralization() {
        for s in [
            "=SUM(A1:A2)",
            " +cmd",
            "-123",
            "@lookup",
            "\tvalue",
            "\rvalue",
        ] {
            assert!(csv_cell(s).starts_with("\"'"), "{s:?}");
        }
        assert_eq!(csv_cell("Safe, \"edition\""), "\"Safe, \"\"edition\"\"\"");
    }
}
