//! Capacity of the volume holding a path: total, used and available space.

use std::path::Path;

/// Space of one volume, as the system reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    pub total: u64,
    /// Space a user can still write (blocks reserved to root excluded).
    pub available: u64,
}

impl Space {
    /// Everything not available: data, plus space reserved by the system. On
    /// APFS this is the whole container, every volume sharing it included.
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }

    /// Share of the volume in use, between 0 and 1.
    pub fn used_ratio(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.used() as f64 / self.total as f64) as f32
        }
    }
}

/// Space of the volume holding `path`; `None` when it cannot be queried.
pub fn space(path: &Path) -> Option<Space> {
    // Windows reports the drive's space even for a path that does not exist.
    if !path.try_exists().unwrap_or(false) {
        return None;
    }
    let stats = fs4::statvfs(path).ok()?;
    (stats.total_space() > 0).then(|| Space {
        total: stats.total_space(),
        available: stats.available_space().min(stats.total_space()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_volume_of_a_folder() {
        let dir = crate::system::fs::test_dir();
        let s = space(dir.path()).unwrap();
        assert!(s.total > 0);
        assert!(s.available <= s.total);
        assert_eq!(s.used() + s.available, s.total);
        assert!((0.0..=1.0).contains(&s.used_ratio()));
    }

    #[test]
    fn missing_path_has_no_space() {
        let dir = crate::system::fs::test_dir();
        assert_eq!(space(&dir.path().join("n-existe-pas")), None);
    }

    #[test]
    fn used_never_underflows() {
        let s = Space {
            total: 10,
            available: 10,
        };
        assert_eq!(s.used(), 0);
        assert_eq!(s.used_ratio(), 0.0);
        let empty = Space {
            total: 0,
            available: 0,
        };
        assert_eq!(empty.used_ratio(), 0.0);
    }
}
