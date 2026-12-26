/// Number of entries in a Formula SAE design vector.
pub const PARAMETER_COUNT: usize = 39;
pub(crate) const CATALOG_START: usize = crate::constants::CONST_BOUNDS.len();
pub(crate) const COUPLED_START: usize = CATALOG_START + 10;
const BOUND_TOLERANCE: f64 = 1e-12;

/// A design vector failed validation. All indices are zero-based.
#[derive(Debug, PartialEq)]
pub enum ParameterError {
    /// The vector has a different length than [`PARAMETER_COUNT`].
    Length { actual: usize },
    /// The entry is NaN or infinite.
    NonFinite { index: usize, value: f64 },
    /// The entry must be an integer in `0..count`.
    CatalogIndex {
        index: usize,
        value: f64,
        count: usize,
    },
    /// A continuous entry lies outside its allowed interval.
    OutOfBounds {
        index: usize,
        value: f64,
        min: f64,
        max: f64,
    },
    /// The design's net tire normal load is below zero.
    NegativeNormalLoad { newtons: f64 },
}

impl std::fmt::Display for ParameterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::Length { actual } => {
                write!(f, "expected {} parameters, got {}", PARAMETER_COUNT, actual)
            }
            Self::NonFinite { index, value } => {
                write!(f, "parameter {} must be finite, got {}", index, value)
            }
            Self::CatalogIndex {
                index,
                value,
                count,
            } => write!(
                f,
                "parameter {} must be a catalog index in 0..{}, got {}",
                index, count, value
            ),
            Self::OutOfBounds {
                index,
                value,
                min,
                max,
            } => write!(
                f,
                "parameter {} must be in [{}, {}], got {}",
                index, min, max, value
            ),
            Self::NegativeNormalLoad { newtons } => {
                write!(f, "tire normal load must be nonnegative, got {} N", newtons)
            }
        }
    }
}

impl std::error::Error for ParameterError {}

pub(crate) fn interval_residuals(value: f64, [min, max]: [f64; 2]) -> [f64; 2] {
    [min - value, value - max].map(|residual| {
        if residual.abs() <= BOUND_TOLERANCE {
            0.0
        } else {
            residual
        }
    })
}

pub(crate) fn check_intervals(
    p: &[f64; PARAMETER_COUNT],
    bounds: &[[f64; 2]],
    start: usize,
) -> Result<(), ParameterError> {
    for (offset, &[min, max]) in bounds.iter().enumerate() {
        let index = start + offset;
        let value = p[index];
        if interval_residuals(value, [min, max])
            .iter()
            .any(|&r| r > 0.0)
        {
            return Err(ParameterError::OutOfBounds {
                index,
                value,
                min,
                max,
            });
        }
    }
    Ok(())
}
