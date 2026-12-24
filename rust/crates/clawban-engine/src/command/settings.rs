//! Settings. One variant per group of [`Settings`](clawban_store::settings::Settings), which holds what they mean.

use clawban_store::settings::{
    AppSettings, Appearance, CaptainSettings, DueToday, GrafanaSettings, HexSettings,
    LinearSettings, Links, MissionSettings, Reminders, ReviewSettings, RexSettings, T3Settings,
};

use super::{CommandError, Made};
use crate::engine::Draft;

macro_rules! settings {
    ($($(#[$doc:meta])* $group:ident($type:ty) => $field:ident),+ $(,)?) => {
        /// Replaces a group of settings.
        #[derive(Clone, Debug)]
        pub enum SettingsCommand {
            $($(#[$doc])* $group(Box<$type>)),+
        }

        impl SettingsCommand {
            pub(super) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
                match self {
                    $(Self::$group(group) => draft.settings.$field = *group),+
                }
                Ok(Made::Nothing)
            }
        }
    };
}

settings! {
    App(AppSettings) => app,
    Appearance(Appearance) => appearance,
    Links(Links) => links,
    Reminders(Reminders) => reminders,
    Captain(CaptainSettings) => captain,
    /// Among them how many stages of a mission run at once.
    Missions(MissionSettings) => missions,
    DueToday(DueToday) => due_today,
    T3(T3Settings) => t3,
    Rex(RexSettings) => rex,
    Review(ReviewSettings) => review,
    Linear(LinearSettings) => linear,
    Grafana(GrafanaSettings) => grafana,
    Hex(HexSettings) => hex,
}
