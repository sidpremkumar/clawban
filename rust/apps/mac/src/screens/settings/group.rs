//! Changing the settings one group at a time, which is how the engine takes them.

use clawban_engine::command::SettingsCommand;
use clawban_store::settings::{
    AppSettings, Appearance, CaptainSettings, DueToday, GrafanaSettings, HexSettings, Links,
    MissionSettings, Reminders, ReviewSettings, RexSettings, Settings, T3Settings,
};
use rune::Tx;

use crate::shell::state::AppState;

pub trait Group: Clone + PartialEq {
    fn of(settings: &Settings) -> &Self;
    fn command(self) -> SettingsCommand;
}

macro_rules! groups {
    ($($type:ident => $variant:ident $field:ident),+ $(,)?) => {
        $(impl Group for $type {
            fn of(settings: &Settings) -> &Self {
                &settings.$field
            }

            fn command(self) -> SettingsCommand {
                SettingsCommand::$variant(Box::new(self))
            }
        })+
    };
}

groups! {
    AppSettings => App app,
    Appearance => Appearance appearance,
    Links => Links links,
    Reminders => Reminders reminders,
    CaptainSettings => Captain captain,
    MissionSettings => Missions missions,
    DueToday => DueToday due_today,
    T3Settings => T3 t3,
    RexSettings => Rex rex,
    ReviewSettings => Review review,
    GrafanaSettings => Grafana grafana,
    HexSettings => Hex hex,
}

/// Changes a group, unless it comes out as it was.
pub fn change<G: Group>(app: &mut AppState, tx: &mut Tx, edit: impl FnOnce(&mut G)) {
    let settings = app.settings();
    let before = G::of(&settings);
    let mut after = before.clone();
    edit(&mut after);
    if after != *before {
        app.apply(after.command(), tx);
    }
}
