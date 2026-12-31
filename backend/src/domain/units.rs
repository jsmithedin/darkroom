//! Arithmetic for derived figures: no database, no I/O, and no floats for money or lengths.

use std::str::FromStr;

use rust_decimal::{Decimal, RoundingStrategy, prelude::ToPrimitive};

/// Stops over (+) or under (-) the box speed, `log2(ei / box_iso)`, to one decimal place with
/// halves away from zero. Both must be above zero.
#[must_use]
pub fn stops_vs_box(ei: Decimal, box_iso: i32) -> Decimal {
    let stops = (ei.to_f64().unwrap_or_default() / f64::from(box_iso)).log2();
    let stops = Decimal::from_str(&stops.to_string()).unwrap_or_default();
    let stops = stops.round_dp_with_strategy(1, RoundingStrategy::MidpointAwayFromZero);
    if stops.is_zero() { Decimal::ZERO } else { stops.normalize() } // not a zero with a minus sign
}

/// `+1`, `-2`, `0`, `-0.7`: a sign, and a decimal only when there is one to show.
#[must_use]
pub fn format_stops(stops: Decimal) -> String {
    if stops.is_zero() { "0".into() } else { format!("{:+}", stops.normalize()) }
}

/// Film used to fill one cassette: a leader, and one frame pitch per exposure.
#[must_use]
pub fn cassette_mm(leader_mm: i32, pitch_mm: i32, exposures: i32) -> i64 {
    i64::from(leader_mm) + i64::from(exposures) * i64::from(pitch_mm)
}

/// A bulk spool as it was bought.
#[derive(Debug, Clone, Copy)]
pub struct Spool {
    pub length_mm: i32,
    pub cost_pence: Option<i32>,
    pub used_before_mm: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkDerived {
    pub used_mm: i64,
    /// Negative when more was loaded than the spool held, so that the shortfall shows.
    pub left_mm: i64,
    pub exposures_left: i64,
    /// `None` when the spool has no price.
    pub cost_per_36_pence: Option<i64>,
}

/// What is left of a spool after `loaded_mm` of film has been taken from it.
#[must_use]
pub fn bulk_derived(spool: Spool, loaded_mm: i64, leader_mm: i32, pitch_mm: i32) -> BulkDerived {
    let length = i64::from(spool.length_mm);
    let used_mm = i64::from(spool.used_before_mm) + loaded_mm;
    let left_mm = length - used_mm;
    let cassette = cassette_mm(leader_mm, pitch_mm, 36);
    BulkDerived {
        used_mm,
        left_mm,
        exposures_left: ((left_mm - i64::from(leader_mm)) / i64::from(pitch_mm)).max(0),
        // cost / (length / cassette), rounded half up without a float
        cost_per_36_pence: spool
            .cost_pence
            .map(|cost| (2 * i64::from(cost) * cassette + length) / (2 * length)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEADER: i32 = 250;
    const PITCH: i32 = 38;

    #[test]
    fn stops_are_rounded_to_a_tenth_and_shown_with_a_sign() {
        for (ei, box_iso, stops, shown) in [
            ("400", 400, "0", "0"),
            ("800", 400, "1", "+1"),
            ("100", 400, "-2", "-2"),
            ("3200", 400, "3", "+3"),
            ("250", 400, "-0.7", "-0.7"),
            ("320", 400, "-0.3", "-0.3"),
            ("560", 400, "0.5", "+0.5"),
            ("50", 100, "-1", "-1"),
            ("402", 400, "0", "0"), // never "+0" or "-0"
            ("398", 400, "0", "0"),
            ("200.5", 400, "-1", "-1"),
        ] {
            let found = stops_vs_box(ei.parse().unwrap(), box_iso);
            assert_eq!(found, stops.parse().unwrap(), "{ei} on {box_iso}");
            assert_eq!(format_stops(found), shown, "{ei} on {box_iso}");
        }
        assert!(stops_vs_box("398".parse().unwrap(), 400).is_sign_positive());
    }

    #[test]
    fn a_cassette_is_a_leader_and_its_frames() {
        for (exposures, mm) in [(36, 1618), (24, 1162), (12, 706), (0, 250), (1, 288)] {
            assert_eq!(cassette_mm(LEADER, PITCH, exposures), mm);
        }
    }

    fn left(length_mm: i32, used_before_mm: i32, loaded_mm: i64) -> BulkDerived {
        let spool = Spool { length_mm, cost_pence: None, used_before_mm };
        bulk_derived(spool, loaded_mm, LEADER, PITCH)
    }

    #[test]
    fn a_spool_shrinks_as_it_is_loaded() {
        let sheet = BulkDerived {
            used_mm: 9_700,
            left_mm: 7_300,
            exposures_left: 185,
            cost_per_36_pence: None,
        };
        assert_eq!(left(17_000, 9_700, 0), sheet);
        let two = left(17_000, 9_700, 2 * 1618);
        assert_eq!((two.used_mm, two.left_mm, two.exposures_left), (12_936, 4_064, 100));
        let over = left(17_000, 9_700, 5 * 1618);
        assert_eq!((over.used_mm, over.left_mm, over.exposures_left), (17_790, -790, 0));
    }

    #[test]
    fn exposures_left_are_whole_frames_after_the_leader() {
        for (mm, frames) in [(288, 1), (287, 0), (250, 0), (249, 0), (0, 0), (538, 7), (539, 7)] {
            assert_eq!(left(17_000, 17_000 - mm, 0).exposures_left, frames, "{mm}");
        }
    }

    #[test]
    fn the_cost_of_a_cassette_is_rounded_to_the_penny() {
        let cost = |length_mm, pence, leader, pitch| {
            let spool = Spool { length_mm, cost_pence: Some(pence), used_before_mm: 0 };
            bulk_derived(spool, 0, leader, pitch).cost_per_36_pence
        };
        for (length, pence, expected) in [
            (17_000, 1_700, 162), // 161.8
            (17_000, 0, 0),
            (30_480, 3_000, 159), // 159.25
            (1_618, 500, 500),    // exactly one cassette
            (3_236, 1_001, 501),  // 500.5 rounds up
        ] {
            assert_eq!(cost(length, pence, LEADER, PITCH), Some(expected), "{length} {pence}");
        }
        assert_eq!(cost(17_000, 1_700, 100, 30), Some(118), "with other settings");
        assert_eq!(cost(1, i32::MAX, 10_000, 1_000), Some(98_784_247_762_000), "nothing overflows");
    }
}
