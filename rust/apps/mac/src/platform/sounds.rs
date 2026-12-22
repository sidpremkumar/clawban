//! The app's own sounds. A notification brings its own.

use clawban_engine::ports::{Sound, SoundPlayer};
use objc2_app_kit::NSBeep;

pub struct MacSounds;

impl SoundPlayer for MacSounds {
    fn play(&self, sound: Sound) {
        match sound {
            // The user's alert sound, for each of them: it's the only one the Swift app plays.
            Sound::Finished | Sound::NeedsYou | Sound::Refused => NSBeep(),
        }
    }
}
