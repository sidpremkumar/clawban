//! T3's projects, which its CLI can't list.

use clawban_domain::board::workspace::T3Project;
use clawban_domain::ids::ProjectId;

use super::{Database, DbError, text};
use crate::t3::models::ModelSelection;

const PROJECTS: &str = include_str!("sql/projects.sql");
const DEFAULT_MODEL: &str = include_str!("sql/project_default_model.sql");

impl Database {
    /// The projects that are neither deleted nor archived, most recently changed first.
    pub fn projects(&self) -> Result<Vec<T3Project>, DbError> {
        self.read(|reader| {
            reader.rows(PROJECTS, [], |row| {
                Some(T3Project {
                    id: ProjectId::new(text(row, 0)?),
                    title: text(row, 1).unwrap_or_default(),
                    workspace_root: text(row, 2).unwrap_or_default(),
                })
            })
        })
    }

    /// The model `project` starts threads with, if the user set one in T3.
    pub fn project_default_model(
        &self,
        project: &ProjectId,
    ) -> Result<Option<ModelSelection>, DbError> {
        self.read(|reader| {
            reader.first(DEFAULT_MODEL, [project.as_str()], |row| {
                ModelSelection::from_json(&text(row, 0)?)
            })
        })
    }
}
