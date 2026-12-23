//! What a board remembers about its canvases. The pages themselves live outside the domain.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::chat::text::cap;
use crate::ids::{CanvasId, MissionId};
use crate::time::Timestamp;

/// A Grafana query a canvas may run by name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CanvasQuery {
    /// A datasource uid or name.
    pub datasource: String,
    /// PromQL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expr: Option<String>,
    /// One SELECT, for a ClickHouse datasource.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sql: Option<String>,
    /// A series' name, or a template over its labels like `{{namespace}}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend: Option<String>,
}

const fn first_version() -> u32 {
    1
}

/// A page a coordinator drew, shown inside Clawban.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Canvas {
    pub id: CanvasId,
    pub title: String,
    /// Goes up with every publish.
    #[serde(default = "first_version")]
    pub version: u32,
    pub updated_at: Timestamp,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub queries: BTreeMap<String, CanvasQuery>,
    /// One line on what it's for.
    #[serde(
        rename = "description",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub summary: Option<String>,
    /// Represents the whole project; listed first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub favorite: bool,
    /// The mission it was drawn for; `None` is the board's.
    #[serde(rename = "mission", default, skip_serializing_if = "Option::is_none")]
    pub mission_id: Option<MissionId>,
}

impl Canvas {
    /// Favourites first, then the most recently updated.
    fn listing_order(&self) -> impl Ord + '_ {
        (!self.favorite, Reverse(self.updated_at), &self.id)
    }

    /// `canvases` in the order they're listed.
    pub fn listed(canvases: &[Self]) -> Vec<&Self> {
        let mut out: Vec<_> = canvases.iter().collect();
        out.sort_by(|a, b| a.listing_order().cmp(&b.listing_order()));
        out
    }

    /// The first canvas as listed that isn't one of `mission_canvases`: the board's own.
    pub fn main<'a>(canvases: &'a [Self], mission_canvases: &[&CanvasId]) -> Option<&'a Self> {
        Self::listed(canvases)
            .into_iter()
            .find(|c| !mission_canvases.contains(&&c.id))
    }

    /// A summary as stored: one line of at most 200 characters, `None` when blank.
    pub fn clean_summary(text: &str) -> Option<String> {
        let line = text
            .lines()
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let line = line.trim();
        (!line.is_empty()).then(|| cap(line, 200))
    }
}

/// A Studio page the board tracks its work in. Clawban keeps only the reference.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedCanvas {
    pub id: CanvasId,
    pub title: String,
    pub added_at: Timestamp,
}

impl LinkedCanvas {
    /// The page's address.
    pub fn url(&self) -> String {
        format!("https://studio.vitalize.build/c/{}", self.id)
    }

    /// The canvas id in a Studio link (`https://…/c/<id>`, any host) or a bare id.
    pub fn parse_id(text: &str) -> Option<CanvasId> {
        let text = text.trim();
        let id = if text.contains('/') {
            let url = if text.contains("://") {
                Url::parse(text)
            } else {
                Url::parse(&format!("https://{text}"))
            };
            let url = url.ok()?;
            let mut parts = url.path().split('/').filter(|p| !p.is_empty());
            parts.find(|p| *p == "c")?;
            parts.next()?.to_owned()
        } else {
            text.to_owned()
        };
        let ok = (3..=100).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        ok.then(|| CanvasId::new(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;
    use crate::board::fixtures::{after, mission_id, personal_board};
    use crate::board::mission_facts::{MissionFacts, MissionStanding};

    fn canvas(id: &str, seconds: i64, favorite: bool) -> Canvas {
        Canvas {
            id: id.into(),
            title: id.to_owned(),
            version: 1,
            updated_at: after(seconds),
            queries: BTreeMap::new(),
            summary: None,
            favorite,
            mission_id: None,
        }
    }

    #[test]
    fn ordering_puts_favorites_first_then_newest() {
        let list = [
            canvas("old", 100, false),
            canvas("fav-old", 50, true),
            canvas("new", 300, false),
            canvas("fav-new", 200, true),
            canvas("not-fav", 250, false),
        ];
        let ids: Vec<_> = Canvas::listed(&list)
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(ids, ["fav-new", "fav-old", "new", "not-fav", "old"]);
    }

    #[test]
    fn main_canvas_is_the_newest_favorite_else_the_newest() {
        let mut board = personal_board("Eng");
        let main = |board: &Board| board.with(&[]).main_canvas().map(|c| c.id.clone());
        assert_eq!(main(&board), None);
        board.canvases = vec![canvas("old", 10, false), canvas("new", 500, false)];
        assert_eq!(main(&board), Some("new".into()));
        board.canvases[0].favorite = true;
        assert_eq!(main(&board), Some("old".into()));
    }

    #[test]
    fn mission_canvases_never_become_the_boards_canvas() {
        let mut board = personal_board("Eng");
        let mission = MissionFacts {
            canvas_id: Some("plan".into()),
            ..MissionFacts::new(
                mission_id(),
                "Offline",
                "Work offline",
                MissionStanding::Planning,
            )
        };
        let missions = [mission];
        board.canvases = vec![canvas("plan", 900, true), canvas("status", 1, false)];
        let main = |board: &Board| board.with(&missions).main_canvas().map(|c| c.id.clone());
        assert_eq!(main(&board), Some("status".into()));
        board.canvases.truncate(1);
        assert_eq!(main(&board), None);
    }
}
