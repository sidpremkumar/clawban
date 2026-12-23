//! Versioned migrations of the workspace file: one module per step, run in order until the file is current.
//!
//! A new **major** schema needs a step here, with a before and an after fixture in `tests/fixtures/migrate/`. Adding a
//! field that older builds may ignore only raises the **minor**: they keep keys they don't know at the top of the file
//! and on each board, mission, card and section, and nowhere deeper. Anything else a build of the same major couldn't
//! read (a new value of a fixed set, a changed type) is a major change.

mod v1_to_v2;
mod v2_to_v3;

use clawban_domain::time::Timestamp;
use serde_json::{Map, Value};

use crate::report::Notes;
use crate::seed::Seed;

/// A workspace file's schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Schema {
    /// Another major needs a migration.
    pub major: u32,
    /// Another minor only adds fields.
    pub minor: u32,
}

impl Schema {
    /// The minor for a file that had `read`: a newer build's stays, because its fields stay too.
    pub(crate) fn minor_after(self, read: u32) -> u32 {
        self.minor.max(read)
    }
}

/// What this build writes.
pub const CURRENT: Schema = Schema { major: 3, minor: 0 };

/// The schema couldn't be brought up to date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum UpgradeError {
    #[error("the file doesn't say which schema it has")]
    NoSchema,
    /// Written by a newer Clawban.
    #[error("the file has schema {found}, and this Clawban reads up to {}", CURRENT.major)]
    Newer { found: u32 },
    #[error("nothing reads schema {found} any more")]
    TooOld { found: u32 },
}

/// The content of a workspace file while its shape may still be an old one.
#[derive(Clone, Debug, PartialEq)]
pub struct Document(pub(crate) Map<String, Value>);

/// The file isn't JSON, or isn't an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the file isn't a JSON object")]
pub struct NotAnObject;

impl Document {
    pub fn parse(bytes: &[u8]) -> Result<Self, NotAnObject> {
        serde_json::from_slice(bytes)
            .map(Self)
            .map_err(|_| NotAnObject)
    }

    /// Its schema. The Swift app's files have `version` instead.
    pub fn schema(&self) -> Option<Schema> {
        let number = |key: &str| u32::try_from(self.0.get(key)?.as_u64()?).ok();
        let major = number("schema").or_else(|| number("version"))?;
        Some(Schema {
            major,
            minor: number("minor").unwrap_or(0),
        })
    }
}

/// What a step may use besides the document.
#[derive(Debug)]
pub struct Context {
    /// Stands in for dates the file lacks.
    pub now: Timestamp,
    /// Makes ids the file lacks.
    pub seed: Seed,
    pub notes: Notes,
}

impl Context {
    pub fn new(now: Timestamp, seed: Seed) -> Self {
        Self {
            now,
            seed,
            notes: Notes::default(),
        }
    }
}

/// Brings a document from one major schema to the next.
struct Step {
    from: u32,
    run: fn(&mut Map<String, Value>, &mut Context),
}

/// Every step, oldest first.
const STEPS: &[Step] = &[
    Step {
        from: 1,
        run: v1_to_v2::run,
    },
    Step {
        from: 2,
        run: v2_to_v3::run,
    },
];

/// Runs the steps `document` needs and returns the schema it had.
pub fn upgrade(document: &mut Document, context: &mut Context) -> Result<Schema, UpgradeError> {
    let had = document.schema().ok_or(UpgradeError::NoSchema)?;
    if had.major > CURRENT.major {
        return Err(UpgradeError::Newer { found: had.major });
    }
    if STEPS.first().is_some_and(|first| had.major < first.from) {
        return Err(UpgradeError::TooOld { found: had.major });
    }
    for step in STEPS.iter().filter(|step| step.from >= had.major) {
        (step.run)(&mut document.0, context);
        document.0.insert("schema".into(), (step.from + 1).into());
        document.0.insert("minor".into(), 0.into());
    }
    Ok(had)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{NOW, fixture};

    #[test]
    fn the_steps_lead_from_the_first_schema_to_the_current_one() {
        let from: Vec<u32> = STEPS.iter().map(|step| step.from).collect();
        assert_eq!(from, (1..CURRENT.major).collect::<Vec<_>>());
    }

    #[test]
    fn every_step_turns_its_before_fixture_into_its_after_fixture() {
        for step in STEPS {
            let mut before =
                Document::parse(fixture(&format!("migrate/{}-before.json", step.from)).as_slice())
                    .unwrap();
            let mut context = Context::new(NOW, Seed::fixed([7; 16]));
            (step.run)(&mut before.0, &mut context);
            let after =
                Document::parse(&fixture(&format!("migrate/{}-after.json", step.from))).unwrap();
            assert_eq!(
                serde_json::to_string_pretty(&before.0).unwrap(),
                serde_json::to_string_pretty(&after.0).unwrap(),
                "step from {}",
                step.from
            );
        }
    }

    #[test]
    fn a_schema_nothing_reads_is_refused() {
        let upgraded = |json: &str| {
            let mut document = Document::parse(json.as_bytes()).unwrap();
            let before = document.clone();
            let result = upgrade(&mut document, &mut Context::new(NOW, Seed::fixed([0; 16])));
            assert!(result.is_ok() || document == before);
            result
        };
        assert_eq!(
            upgraded(r#"{"schema":4}"#),
            Err(UpgradeError::Newer { found: 4 })
        );
        assert_eq!(
            upgraded(r#"{"version":0}"#),
            Err(UpgradeError::TooOld { found: 0 })
        );
        assert_eq!(upgraded(r#"{"boards":[]}"#), Err(UpgradeError::NoSchema));
        let newer_minor = Schema { major: 3, minor: 9 };
        assert_eq!(upgraded(r#"{"schema":3,"minor":9}"#), Ok(newer_minor));
        assert!(Document::parse(b"[1]").is_err());
    }
}
