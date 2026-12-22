//! Opens links, files and other apps.

use clawban_engine::ports::{Openable, Opener, PortError};
use objc2::rc::Retained;
use objc2_app_kit::{NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_foundation::{NSArray, NSString, NSURL};

pub struct MacOpener;

fn app(bundle_id: &str) -> Option<Retained<NSURL>> {
    let id = NSString::from_str(bundle_id);
    NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&id)
}

/// Whether an app takes links like this one.
pub fn has_handler(link: &str) -> bool {
    let url = NSURL::URLWithString(&NSString::from_str(link));
    url.is_some_and(|url| {
        let taker = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&url);
        taker.is_some()
    })
}

fn failed(why: impl std::fmt::Display) -> PortError {
    PortError(why.to_string())
}

impl Opener for MacOpener {
    fn open(&self, what: &Openable) -> Result<(), PortError> {
        match what {
            Openable::Url(url) => {
                let url = NSURL::URLWithString(&NSString::from_str(url))
                    .ok_or_else(|| failed("that is not a link"))?;
                let is_open = NSWorkspace::sharedWorkspace().openURL(&url);
                is_open
                    .then_some(())
                    .ok_or_else(|| failed("no app opens that link"))
            }
            Openable::File(path) => rune::open_path(path).map_err(failed),
            Openable::Reveal(path) => rune::reveal_path(path).map_err(failed),
            Openable::App { bundle_id, url } => {
                let app = app(bundle_id).ok_or_else(|| failed("that app isn't installed"))?;
                let how = NSWorkspaceOpenConfiguration::configuration();
                let link = url
                    .as_deref()
                    .and_then(|url| NSURL::URLWithString(&NSString::from_str(url)));
                let workspace = NSWorkspace::sharedWorkspace();
                if let Some(link) = link {
                    workspace.openURLs_withApplicationAtURL_configuration_completionHandler(
                        &NSArray::from_retained_slice(&[link]),
                        &app,
                        &how,
                        None,
                    );
                } else {
                    workspace
                        .openApplicationAtURL_configuration_completionHandler(&app, &how, None);
                }
                Ok(())
            }
        }
    }

    fn has_app(&self, bundle_id: &str) -> bool {
        app(bundle_id).is_some()
    }
}
