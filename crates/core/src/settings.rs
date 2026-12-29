use serde::{Deserialize, Serialize};

use crate::model::{NoteStyle, SCHEMA_VERSION, default_schema_version, default_true};

pub const MIN_NOTE_WIDTH: i32 = 200;
pub const MIN_NOTE_HEIGHT: i32 = 150;
pub const MAX_NOTE_WIDTH: i32 = 1200;
pub const MAX_NOTE_HEIGHT: i32 = 1000;
pub const DEFAULT_NOTE_WIDTH: i32 = 280;
pub const DEFAULT_NOTE_HEIGHT: i32 = 260;
pub const MIN_OPACITY: u8 = 60;
pub const MIN_AUTO_HIDE_MINUTES: u32 = 1;
pub const MAX_AUTO_HIDE_MINUTES: u32 = 1440;
pub const DEFAULT_AUTO_HIDE_MINUTES: u32 = 15;
pub const AUTO_HIDE_PRESETS: [u32; 4] = [5, 15, 30, 60];

const fn default_width() -> i32 {
    DEFAULT_NOTE_WIDTH
}

const fn default_height() -> i32 {
    DEFAULT_NOTE_HEIGHT
}

const fn default_auto_hide_minutes() -> u32 {
    DEFAULT_AUTO_HIDE_MINUTES
}

/// Application-wide default preferences persisted to `settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_width")]
    pub default_width: i32,
    #[serde(default = "default_height")]
    pub default_height: i32,
    #[serde(default = "default_true")]
    pub default_always_on_top: bool,
    #[serde(default)]
    pub default_style: NoteStyle,
    #[serde(default = "default_true")]
    pub launch_on_startup: bool,
    #[serde(default)]
    pub auto_hide_enabled: bool,
    #[serde(default = "default_auto_hide_minutes")]
    pub auto_hide_minutes: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            default_width: DEFAULT_NOTE_WIDTH,
            default_height: DEFAULT_NOTE_HEIGHT,
            default_always_on_top: true,
            default_style: NoteStyle::default(),
            launch_on_startup: true,
            auto_hide_enabled: false,
            auto_hide_minutes: DEFAULT_AUTO_HIDE_MINUTES,
        }
    }
}

impl AppSettings {
    /// Normalizes schema version, clamps dimensions, opacity, and auto-hide timeout, and restores blank style fields.
    pub fn validated(mut self) -> AppSettings {
        self.schema_version = SCHEMA_VERSION;
        self.default_width = self.default_width.clamp(MIN_NOTE_WIDTH, MAX_NOTE_WIDTH);
        self.default_height = self.default_height.clamp(MIN_NOTE_HEIGHT, MAX_NOTE_HEIGHT);
        self.default_style.opacity = self.default_style.opacity.clamp(MIN_OPACITY, u8::MAX);
        self.auto_hide_minutes = self
            .auto_hide_minutes
            .clamp(MIN_AUTO_HIDE_MINUTES, MAX_AUTO_HIDE_MINUTES);

        let defaults = NoteStyle::default();
        for (field, fallback) in [
            (&mut self.default_style.shape, defaults.shape),
            (&mut self.default_style.pin_style, defaults.pin_style),
            (&mut self.default_style.theme, defaults.theme),
        ] {
            if field.trim().is_empty() {
                *field = fallback;
            }
        }

        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_clamps_out_of_range_dimensions_and_defaults_missing_fields() {
        let json = r#"{ "schema_version": 1, "default_width": 50, "default_height": 9999 }"#;
        let parsed: AppSettings = serde_json::from_str(json).expect("parse AppSettings");
        let validated = parsed.validated();

        assert_eq!(validated.default_width, MIN_NOTE_WIDTH);
        assert_eq!(validated.default_height, MAX_NOTE_HEIGHT);
        assert!(validated.default_always_on_top);
        assert_eq!(validated.default_style.theme, "pastel_yellow");
        assert_eq!(validated.default_style.opacity, 255);
    }

    #[test]
    fn settings_clamps_low_opacity_and_blank_style_fields() {
        let json = r#"{
            "schema_version": 99,
            "default_style": {
                "shape": "",
                "pin_style": "   ",
                "theme": "",
                "opacity": 10
            }
        }"#;
        let parsed: AppSettings = serde_json::from_str(json).expect("parse AppSettings");
        let validated = parsed.validated();

        assert_eq!(validated.schema_version, SCHEMA_VERSION);
        assert_eq!(validated.default_style.opacity, MIN_OPACITY);
        assert_eq!(validated.default_style.shape, "classic_pin");
        assert_eq!(validated.default_style.pin_style, "push_pin");
        assert_eq!(validated.default_style.theme, "pastel_yellow");
    }

    #[test]
    fn settings_defaults_missing_v2_fields_and_clamps_auto_hide_minutes() {
        let legacy: AppSettings =
            serde_json::from_str(r#"{ "schema_version": 1 }"#).expect("parse legacy settings");
        assert!(legacy.launch_on_startup);
        assert!(!legacy.auto_hide_enabled);
        assert_eq!(legacy.auto_hide_minutes, DEFAULT_AUTO_HIDE_MINUTES);

        let too_low: AppSettings = serde_json::from_str(r#"{ "auto_hide_minutes": 0 }"#)
            .expect("parse zero auto_hide_minutes");
        assert_eq!(too_low.validated().auto_hide_minutes, MIN_AUTO_HIDE_MINUTES);

        let too_high: AppSettings = serde_json::from_str(r#"{ "auto_hide_minutes": 9999 }"#)
            .expect("parse huge auto_hide_minutes");
        assert_eq!(too_high.validated().auto_hide_minutes, MAX_AUTO_HIDE_MINUTES);
    }
}
