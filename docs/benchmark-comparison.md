# Formula SAE benchmark comparison

SAE 0.3 evaluates a 39-parameter design at a fixed 26.8 m/s. The test case derives from the cooperative design benchmark in Soria Zurita et al. The Rismiller et al. study groups the design work into six subproblems and uses pitch moment to vary the strength of coordination. [Soria Zurita et al., 2018](https://doi.org/10.1115/1.4038158) · [Rismiller et al., 2023](https://doi.org/10.1017/S0890060423000112)

## Reference implementations

| Implementation | Design and scoring scope | Source |
|---|---|---|
| CMU Python SAE | Mixed and commercial off-the-shelf variants, cost, part-worth objectives, and eleven metrics with min–max calibration. | [CMU evaluator at 5b8325a](https://github.com/cmudrc/sae/blob/5b8325a0cf81b21ddbaf5dc51ae2865ff5545d37/sae/__init__.py) |
| SAE-fmincon fork | The reviewed default branch uses the same Python evaluator and tests as the CMU snapshot. | [Fork at 17d7bef](https://github.com/cmccomb/SAE-fmincon/blob/17d7bef7468ec3f3fef94136a5d6aea49249e74c/sae/__init__.py) |
| SBCE simulator | Six design subproblems, separately selected suspensions, a negative-load penalty, and the 2023 study's raw-metric weights divided by 100. | [SBCE evaluator at 7e6f3df](https://github.com/cmudrc/SBCE-simulator/blob/7e6f3dfe59a751eaad8908c5db3ca839e93fb7a2/comms_problem.py) |
| OpenLAP | Distance-based point-mass lap simulation with a track, gearing, and engine and tire models. Hernandez and Valdivia used OpenLAP alongside ChassisSim for Formula SAE endurance sensitivity analysis. | [OpenLAP](https://github.com/mc12027/OpenLAP-Lap-Time-Simulator) · [Hernandez and Valdivia, 2025](https://doi.org/10.4271/2025-01-0380) |

Rust exposes the fixed-speed benchmark through one shared front/rear suspension catalog choice. Lap times and vehicle setup sensitivity in OpenLAP concern a separate simulation problem.

## Model choices

| Model term | SAE 0.3 choice and evidence |
|---|---|
| Rear-wing span | Use the CMU Python benchmark limit of 3 m less two rear tire radii. The earlier Rust workbook and SBCE used the 9 m skidpad radius for this calculation. |
| Cabin and brakes | Use the three distinct rectangular panel pairs in the SBCE cabin model. Convert the brake catalog's density by the factor of 1,000 used in CMU Python. Include two front brakes at the front axle height and two rear brakes at the rear axle height in the center-of-gravity numerator, as in Equation 4 of the 2018 paper. |
| Impact attenuator | Use the CMU material catalog's Young's moduli in pascals while keeping the Rust material indices. For example, the aluminum entry is 73 GPa. The 0.2 Rust table assigned each modulus as one million times its density and gave aluminum 2.7 GPa. |
| Acceleration | At the prescribed speed, use the smaller of rated power and engine torque times angular speed, divided by vehicle speed, for the available driving force. Subtract drag and rolling resistance, and report zero when the car has no available forward acceleration at that speed. The inherited resistance-based efficiency made acceleration grow with added resistance because torque times angular speed exceeds rated power for all 21 catalog engines. The CMU Python evaluator uses unit efficiency without the rated-power limit. |
| Tire load | Reject designs whose weight and downforce fall below the combined four suspension reactions. The 2018 paper uses two reactions per axle, the Python evaluator checks that load, and SBCE penalizes negative load with a different reaction count. Rust's final nonlinear residual is the negative load in newtons. |
| Braking, suspension, and pitch | Use the brake-torque term from both Python evaluators. Equation 27 in the 2018 paper applies an additional coefficient to that term. Use the Python implementation's prescribed suspension deflection and rate. The 2018 paper derives a time-dependent suspension response. Measure pitch-moment magnitude as in the 2023 study, so both pitch directions contribute to the cost. |
| Objective scaling | Map each metric through the CMU Python calibration range, with the better anchor mapped to zero. Values beyond the anchors extrapolate. The Rust API accepts relative weights over those terms, giving a different scalar score from the raw-weighted SBCE sum. |

The archived workbook records the original parameter layout. Rust indices 26 and 27 mean brake and motor. The Python vector places motor at 26 and brake at 27. Fix the catalog IDs and physical dimensions when transferring vectors. [Workbook](https://github.com/cmccomb/SAE/blob/a69c80124cea9988084bc67ca819016ef3d162a1/src/data/params.xlsx)

## Matched-design check

The regression fixture uses the same design in all runs. It selects aluminum for the attenuator, uses different front and rear tires, and maps the catalog choices into each evaluator's vector order. The SBCE evaluator uses the pinned CMU catalog files and receives the same spring choice for both axles. The Python column uses the raw objective vector from `objectives(tominimize_and_scaled=False)`. The table compares raw outputs from the pinned reference code and the two Rust revisions.

| Metric | Rust 0.2 | CMU Python and fork | SBCE | Rust 0.3 |
|---|---:|---:|---:|---:|
| Mass (kg) | 233.8595 | 230.2052 | 233.2595 | 234.5252 |
| Center-of-gravity height (m) | 0.39740 | 0.39250 | 0.39750 | 0.39698 |
| Drag (N) | 31.8224 | 31.8224 | 31.8224 | 31.8224 |
| Downforce (N) | 72.0555 | 72.0555 | 72.0555 | 72.0555 |
| Acceleration (m/s²) | 0.04578 | 2.30161 | 0.04582 | 1.97819 |
| Crash force (N) | 7,886,435 | 40,685,569 | 40,954,578 | 41,065,545 |
| Attenuator volume (m³) | 0.021504 | 0.021504 | 0.021504 | 0.021504 |
| Corner speed (m/s) | 9.6305 | 9.5904 | 10.9164 | 9.6376 |
| Braking distance (m) | 14.5645 | 14.3393 | 14.4993 | 14.6056 |
| Suspension acceleration (m/s²) | 10.1181 | 10.1230 | 9.8117 | 10.1172 |
| Pitch-moment magnitude (N·m) | 515.6360 | 515.6360 | 300.6360 | 515.6360 |

The Rust regression test compares all eleven metrics with values calculated from the CMU reference output and independent corrections for the six-panel shell, brake placement, power limit, and per-wheel suspension reactions. A second test keeps the dimensions fixed and changes the suspension to check rejection of a negative tire load. The published optimization tables report study outcomes, while this fixture provides a fully specified input for a numerical regression. [Regression fixture](../tests/maintenance.rs)
