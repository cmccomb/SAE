# Changelog

## 0.3.0

- Compare the benchmark with the Python SAE library, SAE-fmincon, the SBCE simulator, and published studies. Record the model differences and a matched-design numerical fixture.
- Use the Python benchmark's 3 m rear-wing envelope, calibrated objective ranges, brake density units, and impact attenuator moduli. Include both axles' brakes in center-of-gravity height.
- Reject negative total tire normal load during checked construction and sampling. The ninth nonlinear residual reports the negative load in newtons.
- Compute acceleration at the benchmark speed from available engine power less drag and rolling resistance. This removes the inherited increase in available acceleration as resistance rises.
- Recheck saved vectors against the revised span and tire-load constraints. Recompute objective values and optimizer thresholds against the new model and calibration.

## 0.2.0

- Add checked reconstruction of the 39-parameter design vector. Invalid lengths, nonfinite values, unavailable catalog indices, and violated geometric limits produce a parameter error.
- Report signed lower and upper residuals for fixed bounds, affine geometry limits, and catalog-dependent geometry limits. Use `Car::new_from_parameters` to inspect a well-formed vector outside those limits.
- Minimize a normalized weighted cost. Greater downforce, acceleration, and corner speed now reduce the cost. The eleven raw metrics remain available in their documented order and units.
- Count all six panels of the thin-walled rectangular cabin. The corrected cabin mass also affects the center of gravity and other mass-dependent metrics.
- Make `Car::default()` a feasible deterministic design and implement display formatting. The Argmin adapter evaluates the normalized cost and returns errors for infeasible inputs.
- Replace Travis with Linux and Windows CI covering formatting, compilation, tests, and documentation. Linux CI also verifies the Cargo package.
