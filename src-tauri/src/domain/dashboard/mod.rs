//! The dashboard's arrangement (M4-007): which widgets show, in which order. One for
//! the whole app (owner decision), kept as JSON under the key `dashboard` in the
//! `settings` table of `app.db`, so no migration is needed.
//!
//! Rust does not know the widgets; the page does. Rust checks the shape: a short
//! plain id per widget, each id once, a bounded list. The page keeps ids it does not
//! know when it saves, so a newer version's widgets survive an older version. A value
//! that fails the checks reads as "no arrangement" and is reported, so a broken entry
//! never breaks the page; the next save replaces it.

use std::collections::HashSet;
use std::io;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Deserializer, Serialize, de};

use crate::storage::db::DbError;

/// The key in the `settings` table.
const KEY: &str = "dashboard";
/// More widgets than Liurium will ever have; bounds what a damaged value can hold.
pub const MAX_WIDGETS: usize = 64;
/// Ids are short camelCase names such as `recentNotes`.
pub const MAX_ID_CHARS: usize = 40;

/// The widgets in their order. Empty means "the page's own order, all shown".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "DashboardLayout.ts"))]
pub struct DashboardLayout {
    pub widgets: Vec<WidgetPlace>,
}

/// One widget's place: its id and whether it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "WidgetPlace.ts"))]
pub struct WidgetPlace {
    pub id: String,
    pub shown: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawLayout {
    widgets: Vec<WidgetPlace>,
}

/// Why a layout was refused; the text never holds the stored value.
pub fn check(widgets: &[WidgetPlace]) -> Result<(), String> {
    if widgets.len() > MAX_WIDGETS {
        return Err(format!("more than {MAX_WIDGETS} widgets"));
    }
    let mut seen = HashSet::new();
    for place in widgets {
        let id = &place.id;
        if id.is_empty()
            || id.chars().count() > MAX_ID_CHARS
            || !id.chars().all(|c| c.is_ascii_alphanumeric())
        {
            return Err(
                "a widget id that is empty, too long, or not plain letters and digits".into(),
            );
        }
        if !seen.insert(id.as_str()) {
            return Err("a widget id twice".into());
        }
    }
    Ok(())
}

/// Reading checks the layout, so neither the page nor the database can hand Rust a
/// layout outside the rules.
impl<'de> Deserialize<'de> for DashboardLayout {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawLayout::deserialize(deserializer)?;
        check(&raw.widgets).map_err(de::Error::custom)?;
        Ok(Self {
            widgets: raw.widgets,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "DashboardLayoutView.ts"))]
pub struct DashboardLayoutView {
    pub layout: DashboardLayout,
    /// A stored layout could not be read; the page's own order shows instead.
    pub fell_back: bool,
}

pub fn load(conn: &Connection) -> Result<DashboardLayoutView, DbError> {
    let stored: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [KEY], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(match stored {
        None => DashboardLayoutView::default(),
        Some(text) => match serde_json::from_str(&text) {
            Ok(layout) => DashboardLayoutView {
                layout,
                fell_back: false,
            },
            Err(_) => DashboardLayoutView {
                layout: DashboardLayout::default(),
                fell_back: true,
            },
        },
    })
}

/// One statement, so a failed save leaves the old value.
pub fn save(conn: &Connection, layout: &DashboardLayout) -> Result<(), DbError> {
    let value = serde_json::to_string(layout).map_err(io::Error::other)?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![KEY, value],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
