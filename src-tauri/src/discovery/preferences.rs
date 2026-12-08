//! Small preferences stay writable while the library scanner owns its writer transaction.
use super::*;
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiscoveryPreferences {
    pub scope_choice: String,
    pub distance: String,
    pub direction: String,
    pub count: u8,
    pub country: String,
    /// Opt-in: play YouTube audio through the user's own yt-dlp when no clip exists.
    #[serde(default)]
    pub youtube: bool,
    /// Result kind: "albums" or "tracks". "" (anything) is still accepted from older saves.
    #[serde(default)]
    pub want: String,
    /// Base suggestions only on liked tracks in the scope.
    #[serde(default)]
    pub liked_only: bool,
}
impl Default for DiscoveryPreferences {
    fn default() -> Self {
        Self {
            scope_choice: String::new(),
            distance: "adjacent".into(),
            direction: String::new(),
            count: 8,
            country: "US".into(),
            youtube: false,
            want: "albums".into(),
            liked_only: false,
        }
    }
}
/// The user's own instructions for the AI prompt. Empty means the built-in default.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PromptInstructions {
    pub discovery: String,
    pub memory: String,
}
const PROMPT_LIMIT: usize = 16 * 1024;
impl Service {
    pub fn prompt_instructions(&self) -> Result<PromptInstructions> {
        let raw: Option<String> = self
            .preferences()?
            .query_row("SELECT json FROM prompt_instructions WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err)?;
        raw.map(|s| serde_json::from_str(&s).map_err(err))
            .unwrap_or_else(|| Ok(PromptInstructions::default()))
    }
    pub fn save_prompt_instructions(&self, mut p: PromptInstructions) -> Result<()> {
        for text in [&mut p.discovery, &mut p.memory] {
            *text = text.trim().to_owned();
            if text.len() > PROMPT_LIMIT
                || text
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
            {
                return Err("Prompt instructions must be plain text under 16 KB".into());
            }
        }
        self.preferences()?
            .execute(
                "INSERT OR REPLACE INTO prompt_instructions VALUES(1,?)",
                [serde_json::to_string(&p).map_err(err)?],
            )
            .map_err(err)?;
        Ok(())
    }
    /// The instructions actually sent: the user's own text, or the built-in default.
    pub(super) fn effective_instructions(&self) -> Result<(String, String)> {
        let p = self.prompt_instructions()?;
        let pick = |own: String, default: &str| {
            if own.is_empty() {
                default.to_owned()
            } else {
                own
            }
        };
        Ok((
            pick(p.discovery, super::context::INSTRUCTIONS),
            pick(p.memory, super::context::MEMORY_INSTRUCTIONS),
        ))
    }
    pub fn discovery_preferences(&self) -> Result<DiscoveryPreferences> {
        let raw: Option<String> = self
            .preferences()?
            .query_row(
                "SELECT json FROM discovery_preferences WHERE id=1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        raw.map(|s| serde_json::from_str(&s).map_err(err))
            .unwrap_or_else(|| Ok(DiscoveryPreferences::default()))
    }
    pub fn save_discovery_preferences(&self, p: DiscoveryPreferences) -> Result<()> {
        if p.scope_choice.len() > 1024
            || p.scope_choice.chars().any(char::is_control)
            || p.direction.len() > 1000
            || p.direction.chars().any(char::is_control)
            || !(1..=24).contains(&p.count)
            || !["safe", "adjacent", "wildcard"].contains(&p.distance.as_str())
            || !super::seeds::WANTS.contains(&p.want.as_str())
            || ![
                "US", "FR", "GB", "DE", "IT", "ES", "JP", "KR", "CA", "AU", "BR", "MX", "IN",
            ]
            .contains(&p.country.as_str())
        {
            return Err("Invalid discovery preferences".into());
        }
        self.preferences()?
            .execute(
                "INSERT OR REPLACE INTO discovery_preferences VALUES(1,?)",
                [serde_json::to_string(&p).map_err(err)?],
            )
            .map_err(err)?;
        Ok(())
    }
    /// A preferences connection, reused from earlier calls when one is idle. Leave no
    /// per-connection state behind; see [`crate::sqlite::Pool`].
    pub(super) fn preferences(&self) -> Result<crate::sqlite::Pooled> {
        self.prefs.get(|| -> Result<rusqlite::Connection> {
            let path = self.lib.profile.join("preferences.sqlite3");
            crate::profile::reject_reparse(&path)?;
            Ok(crate::sqlite::open(&path)?)
        })
    }
    pub(super) fn initialize_preferences(&self) -> Result<()> {
        let db = self.preferences()?;
        db.execute_batch("PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS provider_configs(provider TEXT PRIMARY KEY,json TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS provider_credentials(provider TEXT PRIMARY KEY,encrypted BLOB NOT NULL);
            CREATE TABLE IF NOT EXISTS ui_settings(id INTEGER PRIMARY KEY CHECK(id=1),json TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS discovery_preferences(id INTEGER PRIMARY KEY CHECK(id=1),json TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS prompt_instructions(id INTEGER PRIMARY KEY CHECK(id=1),json TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS release_previews(id TEXT PRIMARY KEY,json TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS discovery_destinations(scope TEXT PRIMARY KEY,json TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS settings_meta(key TEXT PRIMARY KEY,value INTEGER NOT NULL);").map_err(err)?;
        Ok(())
    }
}
