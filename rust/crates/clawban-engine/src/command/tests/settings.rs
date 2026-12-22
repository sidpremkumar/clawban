use clawban_store::settings::{MissionSettings, Settings};

use crate::command::SettingsCommand;
use crate::events::Change;
use crate::testing::Rig;

#[test]
fn every_group_of_settings_is_replaced_told_and_saved() {
    let rig = Rig::new();
    let mut want = Settings::default();
    want.app.tour_seen = true;
    want.appearance.status_colors = !want.appearance.status_colors;
    want.links.pull_request_template = "https://example.com/{number}".to_owned();
    want.reminders.after_hours = 9;
    want.captain.instructions = "Be brief".to_owned();
    want.missions.max_parallel_stages = 5;
    want.due_today.auto = true;
    want.t3.model = Some("opus".to_owned());
    want.rex.enabled = true;
    want.review.bots = vec!["robot".to_owned()];
    want.linear.team_keys = vec!["PLA".to_owned()];
    want.grafana.url = "https://grafana.example.com".to_owned();
    let w = want.clone();
    for command in [
        SettingsCommand::App(Box::new(w.app)),
        SettingsCommand::Appearance(Box::new(w.appearance)),
        SettingsCommand::Links(Box::new(w.links)),
        SettingsCommand::Reminders(Box::new(w.reminders)),
        SettingsCommand::Captain(Box::new(w.captain)),
        SettingsCommand::Missions(Box::new(w.missions)),
        SettingsCommand::DueToday(Box::new(w.due_today)),
        SettingsCommand::T3(Box::new(w.t3)),
        SettingsCommand::Rex(Box::new(w.rex)),
        SettingsCommand::Review(Box::new(w.review)),
        SettingsCommand::Linear(Box::new(w.linear)),
        SettingsCommand::Grafana(Box::new(w.grafana)),
    ] {
        let changed = rig.run(command.clone());
        assert_eq!(changed.changes, [Change::SettingsChanged], "{command:?}");
        assert_eq!(rig.run(command).changes, [], "the same again");
    }
    assert_eq!(*rig.engine.settings(), want);
    assert_eq!(*rig.reopened().engine.settings(), want);
}

#[test]
fn a_rig_starts_with_no_settings_from_this_machine() {
    let settings = Rig::new().engine.settings();
    assert_eq!(settings.missions, MissionSettings::default());
    assert_eq!(*settings, Settings::default());
}
