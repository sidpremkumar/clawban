//! How a connected service is doing, for the sidebar's one line and its list. Each integration works out its own
//! [`ServiceStatus`]; [`summary`] turns them all into the line.

/// A service Clawban connects to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Service {
    T3,
    Rex,
    Linear,
    Grafana,
    Hex,
}

impl Service {
    pub const ALL: [Self; 5] = [Self::T3, Self::Rex, Self::Linear, Self::Grafana, Self::Hex];

    /// What the user calls it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::T3 => "T3 Code",
            Self::Rex => "Rex",
            Self::Linear => "Linear",
            Self::Grafana => "Grafana",
            Self::Hex => "Hex",
        }
    }
}

/// How well it goes, worst last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Optional and not set up: nothing to fix.
    Off,
    Ok,
    Busy,
    /// The user has to set something up.
    NeedsSetup,
    Failing,
}

/// One service's state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceStatus {
    pub service: Service,
    pub level: Level,
    /// One line for the user.
    pub detail: String,
}

impl ServiceStatus {
    /// A status.
    pub fn new(service: Service, level: Level, detail: impl Into<String>) -> Self {
        Self {
            service,
            level,
            detail: detail.into(),
        }
    }
}

/// The sidebar's one line: what is wrong, else how many services are connected.
pub fn summary(all: &[ServiceStatus]) -> (String, Level) {
    let bad: Vec<_> = all
        .iter()
        .filter(|s| s.level >= Level::NeedsSetup)
        .collect();
    if let Some(worst) = bad.iter().max_by_key(|s| s.level) {
        let name = worst.service.name();
        let line = match worst.level {
            _ if bad.len() > 1 => format!("{} integrations need attention", bad.len()),
            Level::NeedsSetup => format!("{name} needs setup"),
            _ => format!("{name} has a problem"),
        };
        return (line, worst.level);
    }
    // One still being checked isn't news, so it counts as connected.
    let on = all.iter().filter(|s| s.level != Level::Off).count();
    let level = if all.iter().any(|s| s.level == Level::Ok) {
        Level::Ok
    } else {
        Level::Busy
    };
    match on {
        0 => ("Set up integrations".to_owned(), Level::Off),
        1 => ("1 integration connected".to_owned(), level),
        _ => (format!("{on} integrations connected"), level),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // IntegrationStatusTests
    #[test]
    fn the_summary_names_what_is_wrong_else_counts() {
        let of = |service, level| ServiceStatus::new(service, level, "");
        let off = of(Service::Grafana, Level::Off);
        let ok = of(Service::T3, Level::Ok);
        let setup = of(Service::T3, Level::NeedsSetup);
        let failing = of(Service::Grafana, Level::Failing);
        let line = |all: &[&ServiceStatus]| {
            let all: Vec<_> = all.iter().map(|s| (*s).clone()).collect();
            summary(&all)
        };
        let expect = |text: &str, level| (text.to_owned(), level);
        assert_eq!(
            line(&[&ok, &off]),
            expect("1 integration connected", Level::Ok)
        );
        assert_eq!(line(&[&off]), expect("Set up integrations", Level::Off));
        assert_eq!(
            line(&[&setup, &off]),
            expect("T3 Code needs setup", Level::NeedsSetup)
        );
        assert_eq!(
            line(&[&ok, &failing]),
            expect("Grafana has a problem", Level::Failing)
        );
        assert_eq!(
            line(&[&setup, &failing]),
            expect("2 integrations need attention", Level::Failing)
        );
    }
}
