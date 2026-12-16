//! The computer: trash and folder sizes, quick locations, volume capacities,
//! the clock.

pub mod fs;
pub mod places;
pub mod volume;

/// The system clock, in unix seconds (0 if it is before 1970).
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
