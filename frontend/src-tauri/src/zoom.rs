use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const ZOOM_FILE_NAME: &str = "zoom.json";
pub const ZOOM_DEFAULT: f64 = 1.0;
const ZOOM_MIN: f64 = 0.25;
const ZOOM_MAX: f64 = 5.0;
const ZOOM_STEP: f64 = 0.1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZoomSettings {
    pub level: f64,
}

impl Default for ZoomSettings {
    fn default() -> Self {
        Self {
            level: ZOOM_DEFAULT,
        }
    }
}

fn zoom_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ZOOM_FILE_NAME)
}

pub fn load_zoom(data_dir: &Path) -> f64 {
    let path = zoom_path(data_dir);
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<ZoomSettings>(&text) {
            Ok(settings) => settings.level.clamp(ZOOM_MIN, ZOOM_MAX),
            Err(_) => ZOOM_DEFAULT,
        },
        Err(_) => ZOOM_DEFAULT,
    }
}

pub fn save_zoom(data_dir: &Path, level: f64) -> Result<(), String> {
    let level = level.clamp(ZOOM_MIN, ZOOM_MAX);
    let settings = ZoomSettings { level };
    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    fs::write(zoom_path(data_dir), text).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn zoom_in(current: f64) -> f64 {
    (current + ZOOM_STEP).clamp(ZOOM_MIN, ZOOM_MAX)
}

pub fn zoom_out(current: f64) -> f64 {
    (current - ZOOM_STEP).clamp(ZOOM_MIN, ZOOM_MAX)
}

pub fn clamp_zoom(level: f64) -> f64 {
    level.clamp(ZOOM_MIN, ZOOM_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_levels_clamp_to_valid_range() {
        assert_eq!(clamp_zoom(0.1), ZOOM_MIN);
        assert_eq!(clamp_zoom(5.0), ZOOM_MAX);
        assert_eq!(clamp_zoom(1.0), ZOOM_DEFAULT);
    }

    #[test]
    fn zoom_in_respects_maximum() {
        assert_eq!(zoom_in(ZOOM_MAX), ZOOM_MAX);
        assert!((zoom_in(1.0) - 1.1).abs() < f64::EPSILON);
    }

    #[test]
    fn zoom_out_respects_minimum() {
        assert_eq!(zoom_out(ZOOM_MIN), ZOOM_MIN);
        assert!((zoom_out(1.0) - 0.9).abs() < f64::EPSILON);
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir =
            std::env::temp_dir().join(format!("mini-mart-pos-zoom-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        save_zoom(&dir, 1.25).unwrap();
        assert!((load_zoom(&dir) - 1.25).abs() < f64::EPSILON);
        let _ = fs::remove_dir_all(&dir);
    }
}
