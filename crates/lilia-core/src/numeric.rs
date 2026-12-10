//! Explicit lossy numeric conversions.
//!
//! Ratios, statistics and estimates are computed in `f64`. These helpers are the
//! single place where integers are converted to and from `f64`, so every lossy
//! conversion is named and documented instead of being an ad-hoc `as` cast.

/// Converts an unsigned count to `f64`. Values above 2^53 round to the nearest
/// representable `f64`, which is harmless for statistics and ratios.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "this helper is the documented, intentional u64 -> f64 rounding point"
)]
pub const fn approx_f64(value: u64) -> f64 {
    value as f64
}

/// Converts a signed value to `f64`. Magnitudes above 2^53 round to the nearest
/// representable `f64`.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "this helper is the documented, intentional i64 -> f64 rounding point"
)]
pub const fn approx_f64_signed(value: i64) -> f64 {
    value as f64
}

/// Converts a length or index to `f64`, rounding above 2^53.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "this helper is the documented, intentional usize -> f64 rounding point"
)]
pub const fn approx_f64_usize(value: usize) -> f64 {
    value as f64
}

/// Returns `numerator / denominator` as `f64`, or `0.0` when `denominator` is zero.
#[must_use]
pub fn ratio(numerator: u64, denominator: u64) -> f64 {
    if denominator == 0 {
        0.0
    } else {
        approx_f64(numerator) / approx_f64(denominator)
    }
}

/// Rounds `value` to the nearest `u64`, saturating: negative values and NaN
/// become `0`, values above `u64::MAX` become `u64::MAX`.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "float-to-integer `as` saturates and maps NaN to 0, which is exactly the documented behavior"
)]
pub fn round_to_u64(value: f64) -> u64 {
    value.round() as u64
}

/// Rounds `value` to the nearest `i64`, saturating at the `i64` bounds; NaN becomes `0`.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "float-to-integer `as` saturates and maps NaN to 0, which is exactly the documented behavior"
)]
pub fn round_to_i64(value: f64) -> i64 {
    value.round() as i64
}

/// Rounds `value` to the nearest `usize`, saturating: negative values and NaN
/// become `0`, values above `usize::MAX` become `usize::MAX`.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "float-to-integer `as` saturates and maps NaN to 0, which is exactly the documented behavior"
)]
pub fn round_to_usize(value: f64) -> usize {
    value.round() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_handles_zero_denominator() {
        assert!((ratio(1, 4) - 0.25).abs() < f64::EPSILON);
        assert!(ratio(7, 0).abs() < f64::EPSILON);
    }

    #[test]
    fn rounding_saturates_and_maps_nan_to_zero() {
        assert_eq!(round_to_u64(2.5), 3);
        assert_eq!(round_to_u64(-4.0), 0);
        assert_eq!(round_to_u64(f64::NAN), 0);
        assert_eq!(round_to_u64(f64::INFINITY), u64::MAX);
        assert_eq!(round_to_i64(-2.5), -3);
        assert_eq!(round_to_i64(f64::NEG_INFINITY), i64::MIN);
        assert_eq!(round_to_usize(f64::NAN), 0);
    }

    #[test]
    fn approximations_are_exact_below_two_pow_53() {
        assert!((approx_f64(1 << 52) - 4_503_599_627_370_496.0).abs() < f64::EPSILON);
        assert!((approx_f64_signed(-12) + 12.0).abs() < f64::EPSILON);
        assert!((approx_f64_usize(3) - 3.0).abs() < f64::EPSILON);
    }
}
