//! The Swift app's preferences, as `defaults` gives them out. They are read and never changed.

use std::path::Path;
use std::sync::Arc;

use clawban_integrations::process::{Invocation, ProcessRunner, Tool};
use clawban_store::settings::prefs::PrefsExporter;

const DOMAIN: &str = "com.sidpremkumar.clawban";

pub struct SwiftPreferences(pub Arc<dyn ProcessRunner>);

impl PrefsExporter for SwiftPreferences {
    fn export(&self, to: &Path) -> std::io::Result<()> {
        let export = ["export".into(), DOMAIN.into(), to.as_os_str().to_owned()];
        let output = self.0.run(&Invocation::new(Tool::Defaults, export));
        let output = output.map_err(std::io::Error::other)?;
        if output.is_success() {
            Ok(())
        } else {
            Err(std::io::Error::other(
                output.stderr_text().trim().to_owned(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use clawban_integrations::process::{FakeRunner, Output};

    use super::*;

    #[test]
    fn they_are_exported_and_nothing_else() {
        let runner = Arc::new(FakeRunner::always(Ok(Output::ok(""))));
        let preferences = SwiftPreferences(runner.clone());
        preferences.export("/tmp/a.plist".as_ref()).unwrap();
        let calls = runner.calls();
        let [call] = &calls[..] else {
            panic!("one call: {calls:?}");
        };
        assert_eq!(call.tool, Tool::Defaults);
        assert_eq!(
            call.args_text(),
            ["export", "com.sidpremkumar.clawban", "/tmp/a.plist"]
        );

        let failed = Output::failed(1, "no such domain\n");
        let preferences = SwiftPreferences(Arc::new(FakeRunner::always(Ok(failed))));
        let why = preferences.export("/tmp/a.plist".as_ref()).unwrap_err();
        assert_eq!(why.to_string(), "no such domain");
    }
}
