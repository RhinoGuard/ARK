//! Format-independent checked arithmetic for future bounded Storage parsers.
//!
//! These helpers deliberately do not define wire encodings, field widths, or policy limits.
//! Callers must supply limits from an accepted format/API contract.

#![cfg_attr(not(test), allow(dead_code))]

use core::ops::Range;

/// Failure while validating an untrusted size or range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoundsError {
    /// The requested arithmetic operation overflowed.
    ArithmeticOverflow,
    /// The requested value exceeds the caller-provided limit.
    ExceedsLimit,
    /// A valid integer cannot be represented by this platform's `usize`.
    NotRepresentable,
}

/// Computes the exclusive end of a range, rejecting overflow and values beyond `limit`.
pub(crate) fn checked_end(
    offset: u64,
    length: u64,
    limit: u64,
) -> Result<u64, BoundsError> {
    let end = offset
        .checked_add(length)
        .ok_or(BoundsError::ArithmeticOverflow)?;

    if end > limit {
        return Err(BoundsError::ExceedsLimit);
    }

    Ok(end)
}

/// Converts a bounded 64-bit range into a platform range without unchecked casts.
pub(crate) fn checked_range(
    offset: u64,
    length: u64,
    limit: u64,
) -> Result<Range<usize>, BoundsError> {
    let end = checked_end(offset, length, limit)?;
    let start = usize::try_from(offset).map_err(|_| BoundsError::NotRepresentable)?;
    let end = usize::try_from(end).map_err(|_| BoundsError::NotRepresentable)?;

    Ok(start..end)
}

/// Computes a count multiplied by an element size under a caller-provided byte budget.
pub(crate) fn checked_count_bytes(
    count: u64,
    element_size: u64,
    byte_limit: u64,
) -> Result<u64, BoundsError> {
    let total = count
        .checked_mul(element_size)
        .ok_or(BoundsError::ArithmeticOverflow)?;

    if total > byte_limit {
        return Err(BoundsError::ExceedsLimit);
    }

    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::{BoundsError, checked_count_bytes, checked_range};

    #[test]
    fn accepts_bounded_ranges_including_empty_range_at_end() {
        assert_eq!(checked_range(4, 3, 7), Ok(4..7));
        assert_eq!(checked_range(7, 0, 7), Ok(7..7));
    }

    #[test]
    fn rejects_ranges_outside_limit() {
        assert_eq!(
            checked_range(6, 2, 7),
            Err(BoundsError::ExceedsLimit)
        );
        assert_eq!(
            checked_range(8, 0, 7),
            Err(BoundsError::ExceedsLimit)
        );
    }

    #[test]
    fn rejects_range_addition_overflow() {
        assert_eq!(
            checked_range(u64::MAX, 1, u64::MAX),
            Err(BoundsError::ArithmeticOverflow)
        );
    }

    #[test]
    fn checks_count_multiplication_and_budget() {
        assert_eq!(checked_count_bytes(4, 8, 32), Ok(32));
        assert_eq!(
            checked_count_bytes(4, 8, 31),
            Err(BoundsError::ExceedsLimit)
        );
        assert_eq!(
            checked_count_bytes(u64::MAX, 2, u64::MAX),
            Err(BoundsError::ArithmeticOverflow)
        );
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn rejects_ranges_not_representable_on_32_bit_targets() {
        assert_eq!(
            checked_range(u64::from(u32::MAX) + 1, 0, u64::MAX),
            Err(BoundsError::NotRepresentable)
        );
    }
}
