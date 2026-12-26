# Formula SAE optimization benchmark

[![CI](https://github.com/cmccomb/SAE/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/cmccomb/SAE/actions/workflows/ci.yml)

SAE evaluates car designs using 39 mixed continuous and catalog parameters and 11 performance metrics. The benchmark follows the Formula SAE problem introduced by [Soria Zurita et al. (2018)](https://doi.org/10.1115/1.4038158). The [objective directions](https://doi.org/10.1017/S0890060423000112) follow Rismiller, Cagan, and McComb (2023).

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

`try_from_parameters()` rejects incorrect lengths, nonfinite values, invalid catalog choices, and violated bounds. Use `new_from_parameters()` with a well-formed vector to inspect a geometrically infeasible design. The three `check_*` methods report lower and upper residuals for each interval. Positive values indicate violations. Geometric constraints come from the bundled [parameter workbook](https://github.com/cmccomb/SAE/blob/main/src/data/params.xlsx) and use the corrected front-wing center-height limits. The cabin is modeled as a closed, thin-walled rectangular shell with six panels of uniform thickness.

`objectives()` returns metrics in their physical units. `objective(weights)` minimizes their dimensionless weighted sum using fixed characteristic scales. Downforce, acceleration, and corner speed contribute with a negative sign so that higher values lower the cost. Argmin uses the same cost with equal weights and returns a parameter error for invalid designs.
