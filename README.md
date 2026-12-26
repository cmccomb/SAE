# Formula SAE optimization benchmark

[![CI](https://github.com/cmccomb/SAE/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/cmccomb/SAE/actions/workflows/ci.yml)

SAE evaluates car designs using 39 mixed continuous and catalog parameters and 11 performance metrics. The benchmark follows the Formula SAE problem introduced by [Soria Zurita et al. (2018)](https://doi.org/10.1115/1.4038158). The objective directions follow Rismiller, Cagan, and McComb (2023). The [benchmark comparison](https://github.com/cmccomb/SAE/blob/main/docs/benchmark-comparison.md) traces the model choices and reports a matched-design check against the Python implementations.

## Evaluate a design

```rust
use sae::{Car, ParameterError};

fn main() -> Result<(), ParameterError> {
    let baseline = Car::default();
    let mut parameters = baseline.get_parameter_vector();
    parameters[2] = 0.3; // Rear-wing angle in radians.

    let design = Car::try_from_parameters(&parameters)?;
    let metrics = design.objectives();
    let cost = design.objective([1.0; 11]);

    println!("Mass {:.1} kg, cost {:.3}", metrics[0], cost);
    Ok(())
}
```

`Car::default()` uses the first catalog entries and the interval midpoints. `Car::new()` samples a feasible design. `get_parameter_vector()` documents the fixed parameter order and units.

`try_from_parameters()` rejects malformed vectors, violated geometry limits, and negative total tire normal load. Use `new_from_parameters()` with a well-formed vector to inspect an infeasible design. The constraint methods return signed residuals. Positive values indicate violations.

`objectives()` returns metrics in physical units. `normalized_objectives()` gives dimensionless terms oriented for minimization using the CMU Python calibration. `objective(weights)` is their weighted sum. Argmin uses equal weights and returns a parameter error for infeasible designs.
