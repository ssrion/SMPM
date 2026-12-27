//! Settings, kept in `%APPDATA%\SpeedMonitorProMax\settings.ini`.

use crate::format::Unit;
use std::{fs, io, path::PathBuf};

pub const INTERVALS: [u32; 3] = [1, 2, 5];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub unit: Unit,
    /// Seconds between updates, one of `INTERVALS`.
    pub interval: u32,
    /// Adapter GUID, or `None` to follow whichever one carries the internet.
    pub adapter: Option<String>,
    /// How far the widget was dragged from its home position, in DIPs.
    pub offset: i32,
}

impl Default for Config {
    fn default() -> Self {
        Self { unit: Unit::Bytes, interval: 1, adapter: None, offset: 0 }
    }
}

impl Config {
    fn path() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("SpeedMonitorProMax").join("settings.ini"))
    }

    pub fn load() -> Self {
        Self::path().and_then(|p| fs::read_to_string(p).ok()).map(|s| Self::parse(&s)).unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        let path = Self::path().ok_or(io::ErrorKind::NotFound)?;
        fs::create_dir_all(path.parent().expect("the path has a folder"))?;
        fs::write(path, self.to_text())
    }

    /// Unknown keys and bad values are ignored, so a damaged file never stops the app.
    fn parse(text: &str) -> Self {
        let mut c = Self::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let value = value.trim();
            match key.trim() {
                "unit" if value == "bits" => c.unit = Unit::Bits,
                "interval" => {
                    c.interval = value.parse().ok().filter(|v| INTERVALS.contains(v)).unwrap_or(c.interval)
                }
                "adapter" if value.starts_with('{') => c.adapter = Some(value.to_owned()),
                "offset" => c.offset = value.parse().unwrap_or(0).clamp(-20_000, 20_000),
                _ => {}
            }
        }
        c
    }

    fn to_text(&self) -> String {
        let unit = match self.unit {
            Unit::Bytes => "bytes",
            Unit::Bits => "bits",
        };
        let adapter = self.adapter.as_deref().unwrap_or("auto");
        format!("unit={unit}\ninterval={}\nadapter={adapter}\noffset={}\n", self.interval, self.offset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let c = Config {
            unit: Unit::Bits,
            interval: 5,
            adapter: Some("{4D36E972-E325-11CE-BFC1-08002BE10318}".into()),
            offset: -40,
        };
        assert_eq!(Config::parse(&c.to_text()), c);
        assert_eq!(Config::parse(&Config::default().to_text()), Config::default());
    }

    #[test]
    fn bad_values_fall_back() {
        let c = Config::parse("unit=parsecs\ninterval=0\nadapter=\noffset=abc\nnonsense\n=\n");
        assert_eq!(c, Config::default());
    }
}
