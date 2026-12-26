# Changelog

## 0.2.0

- Add checked reconstruction of the 39-parameter design vector. Invalid lengths, nonfinite values, unavailable catalog indices, and violated geometric limits produce a parameter error.
- Report signed lower and upper residuals for fixed bounds, affine geometry limits, and catalog-dependent geometry limits. Use `Car::new_from_parameters` to inspect a well-formed vector outside those limits.
- Minimize a normalized weighted cost. Greater downforce, acceleration, and corner speed now reduce the cost. The eleven raw metrics remain available in their documented order and units.
- Count all six panels of the thin-walled rectangular cabin. The corrected cabin mass also affects the center of gravity and other mass-dependent metrics.
- Make `Car::default()` a feasible deterministic design and implement display formatting. The Argmin adapter evaluates the normalized cost and returns errors for infeasible inputs.
- Replace Travis with Linux and Windows CI covering formatting, compilation, tests, and documentation. Linux CI also verifies the Cargo package.
