//! Turning a byte rate into short text such as `12.4 MB/s`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// KB/s, MB/s, GB/s (1 KB = 1024 bytes, as in Windows Explorer).
    Bytes,
    /// Kbps, Mbps, Gbps (1 Kbps = 1000 bits/s, as internet plans are sold).
    Bits,
}

/// The widest text `rate` produces, used to size the widget so it never jitters.
pub fn widest(unit: Unit) -> &'static str {
    match unit {
        Unit::Bytes => "88.8 MB/s",
        Unit::Bits => "88.8 Mbps",
    }
}

pub fn rate(bytes_per_sec: f64, unit: Unit) -> String {
    let (step, mut value, names) = match unit {
        Unit::Bytes => (1024.0, bytes_per_sec, ["KB/s", "MB/s", "GB/s"]),
        Unit::Bits => (1000.0, bytes_per_sec * 8.0, ["Kbps", "Mbps", "Gbps"]),
    };
    value /= step;
    let mut name = 0;
    // 999.5 would print as "1000", so move up a unit just before that.
    while value >= 999.5 && name + 1 < names.len() {
        value /= step;
        name += 1;
    }
    let decimals = if value < 99.95 { 1 } else { 0 };
    format!("{value:.decimals$} {}", names[name])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes() {
        assert_eq!(rate(0.0, Unit::Bytes), "0.0 KB/s");
        assert_eq!(rate(1536.0, Unit::Bytes), "1.5 KB/s");
        assert_eq!(rate(250.0 * 1024.0, Unit::Bytes), "250 KB/s");
        assert_eq!(rate(12.4 * 1024.0 * 1024.0, Unit::Bytes), "12.4 MB/s");
        assert_eq!(rate(2.0 * 1024f64.powi(3), Unit::Bytes), "2.0 GB/s");
    }

    #[test]
    fn bits() {
        assert_eq!(rate(125_000.0, Unit::Bits), "1.0 Mbps");
        assert_eq!(rate(12_500_000.0, Unit::Bits), "100 Mbps");
        assert_eq!(rate(1_250.0, Unit::Bits), "10.0 Kbps");
    }

    #[test]
    fn never_longer_than_the_reserved_width() {
        for unit in [Unit::Bytes, Unit::Bits] {
            let mut bps = 1.0;
            while bps < 100e9 {
                let text = rate(bps, unit);
                assert!(text.len() <= widest(unit).len(), "{bps}: {text}");
                bps *= 1.0007;
            }
        }
    }
}
