use argmin::prelude::ArgminOp;
use sae::{Car, ParameterError, PARAMETER_COUNT};
const EQUAL_WEIGHTS: [f64; 11] = [1.0; 11];

fn assert_close(actual: f64, expected: f64, context: &str) {
    let tolerance = 1e-10 * expected.abs().max(1.0);
    assert!(
        (actual - expected).abs() <= tolerance,
        "{}: expected {}, got {}",
        context,
        expected,
        actual
    );
}

fn assert_vector_matches(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), PARAMETER_COUNT);
    assert_eq!(expected.len(), PARAMETER_COUNT);
    for (index, (&actual, &expected)) in actual.iter().zip(expected).enumerate() {
        assert_close(actual, expected, &format!("parameter {index}"));
    }
}

#[test]
fn generated_cars_have_finite_parameters_and_objectives() {
    for _ in 0..128 {
        let car = Car::new();
        let parameters = car.get_parameter_vector();
        assert_eq!(parameters.len(), PARAMETER_COUNT);
        assert!(parameters.iter().all(|value| value.is_finite()));
        assert!(car.objectives().iter().all(|value| value.is_finite()));
        assert!(car.objective(EQUAL_WEIGHTS).is_finite());
        assert!(Car::try_from_parameters(&parameters).is_ok());
        assert!(car.check_bounds().iter().all(|&r| r <= 0.0));
        assert!(car.check_linear_constraints().iter().all(|&r| r <= 0.0));
        assert!(car.check_nonlinear_constraints().iter().all(|&r| r <= 0.0));
    }
}

#[test]
fn parameter_vector_round_trips_with_distinct_rear_wing_dimensions() {
    let car = Car::default();
    let original = car.get_parameter_vector();
    let reconstructed = Car::try_from_parameters(&original).unwrap();
    assert_vector_matches(&reconstructed.get_parameter_vector(), &original);
    for (index, (&actual, &expected)) in reconstructed
        .objectives()
        .iter()
        .zip(car.objectives().iter())
        .enumerate()
    {
        assert_close(actual, expected, &format!("objective {index}"));
    }

    // Both values are within their respective bounds and expose an index swap.
    let mut distinct = original;
    distinct[0] = 0.11; // rear-wing height, m
    distinct[1] = 0.22; // rear-wing length, m
    let reconstructed = Car::try_from_parameters(&distinct).unwrap();
    assert_vector_matches(&reconstructed.get_parameter_vector(), &distinct);
}

#[test]
fn generated_front_wings_stay_inside_the_clearance_envelope() {
    for _ in 0..128 {
        let parameters = Car::new().get_parameter_vector();
        let height = parameters[3];
        let center_y = parameters[31];
        let lowest_center = 0.03 + height / 2.0;
        let highest_center = 0.25 - height / 2.0;
        assert!(lowest_center <= highest_center);
        assert!(
            center_y >= lowest_center - 1e-12 && center_y <= highest_center + 1e-12,
            "front wing height {} m has center {} m outside [{}, {}] m",
            height,
            center_y,
            lowest_center,
            highest_center
        );
    }
}

#[test]
fn rejects_malformed_and_out_of_range_vectors() {
    let reference = Car::default().get_parameter_vector();
    assert!(matches!(
        Car::try_from_parameters(&reference[..38]),
        Err(ParameterError::Length { actual: 38 })
    ));
    let mut oversized = reference.clone();
    oversized.push(0.0);
    assert!(matches!(
        Car::try_from_parameters(&oversized),
        Err(ParameterError::Length { actual: 40 })
    ));

    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut p = reference.clone();
        p[35] = value;
        assert!(matches!(
            Car::try_from_parameters(&p),
            Err(ParameterError::NonFinite { index: 35, .. })
        ));
    }

    for value in [-1.0, 1.5, 7.0, f64::MAX] {
        let mut p = reference.clone();
        p[24] = value; // Rear tire catalog has entries 0 through 6.
        assert!(matches!(
            Car::try_from_parameters(&p),
            Err(ParameterError::CatalogIndex {
                index: 24,
                count: 7,
                ..
            })
        ));
    }

    let mut p = reference;
    p[11] = 0.5; // Below the 0.758 bar minimum.
    assert!(matches!(
        Car::try_from_parameters(&p),
        Err(ParameterError::OutOfBounds { index: 11, .. })
    ));
    let residuals = Car::new_from_parameters(&p).check_bounds();
    assert_eq!(residuals.len(), 58);
    assert_close(residuals[22], 0.258, "rear tire pressure lower limit");
    assert_close(residuals[23], -0.53, "rear tire pressure upper limit");
}

#[test]
fn accepts_closed_intervals_and_floating_point_endpoints() {
    let mut p = Car::default().get_parameter_vector();
    p[0] = 0.7;
    p[30] = 0.85; // The rear wing exactly fits its vertical envelope.
    p[4] = 0.5;
    p[35] = 0.2; // The front wing and attenuator exactly fill 0.7 m.
    p[13] = 1.17;
    p[34] = 0.615; // The cabin exactly fits its vertical envelope.
    let car = Car::try_from_parameters(&p).unwrap();
    assert_vector_matches(&car.get_parameter_vector(), &p);
    let residuals = car.check_linear_constraints();
    assert_eq!(&residuals[0..2], &[0.0, 0.0]);
    assert_eq!(&residuals[6..10], &[0.0; 4]);
}

#[test]
fn reports_affine_placement_and_length_violations() {
    let mut p = Car::default().get_parameter_vector();
    p[3] = 0.2;
    p[31] = 0.1;
    p[4] = 0.4;
    p[35] = 0.35;
    let car = Car::new_from_parameters(&p);
    let residuals = car.check_linear_constraints();
    assert_eq!(residuals.len(), 12);
    assert_close(residuals[2], 0.03, "front-wing lower clearance");
    assert_close(residuals[3], -0.05, "front-wing upper clearance");
    assert_close(
        residuals[9],
        0.05,
        "front wing and attenuator combined length",
    );
    assert!(matches!(
        Car::try_from_parameters(&p),
        Err(ParameterError::OutOfBounds { index: 31, .. })
    ));
    p[31] = 0.14;
    assert!(matches!(
        Car::try_from_parameters(&p),
        Err(ParameterError::OutOfBounds { index: 35, .. })
    ));
}

#[test]
fn reports_constraints_from_the_selected_catalog_entries() {
    let mut p = Car::default().get_parameter_vector();
    p[29] = 2.50;
    p[37] = 0.24;
    assert!(Car::try_from_parameters(&p).is_ok());

    p[24] = 6.0; // Rear tire radius grows from 0.2286 to 0.2667 m.
    let car = Car::new_from_parameters(&p);
    let residuals = car.check_nonlinear_constraints();
    assert_eq!(residuals.len(), 9);
    assert_close(residuals[1], 0.0334, "rear-wing width limit");
    assert_close(residuals[4], 0.0267, "rear-suspension lower height limit");
    assert!(car.check_linear_constraints().iter().all(|&r| r <= 0.0));
    assert!(matches!(
        Car::try_from_parameters(&p),
        Err(ParameterError::OutOfBounds { index: 29, .. })
    ));
}

#[test]
fn individual_weights_reward_improvement_in_the_documented_direction() {
    let mut low = Car::default().get_parameter_vector();
    low[2] = 0.0; // Rear-wing angle.
    low[16] = 0.001; // Cabin thickness.
    low[27] = 20.0; // Use the higher-powered motor so both designs can accelerate.
    let mut high = low.clone();
    high[2] = 0.7;
    high[16] = 0.009;
    let low = Car::try_from_parameters(&low).unwrap();
    let high = Car::try_from_parameters(&high).unwrap();
    let low_metrics = low.objectives();
    let high_metrics = high.objectives();
    for (i, divisor) in [
        (0, 5593.26140 - 95.4413093),
        (3, 0.00629879814 - 3211.15722),
        (4, -4.35020445),
        (7, 0.0190828686 - 15.0651984),
    ] {
        assert!((high_metrics[i] - low_metrics[i]).abs() > 1e-6);
        let mut weights = [0.0; 11];
        weights[i] = 2.0;
        assert_close(
            high.objective(weights) - low.objective(weights),
            2.0 * (high_metrics[i] - low_metrics[i]) / divisor,
            &format!("objective metric {}", i),
        );
    }
}

#[test]
fn argmin_uses_checked_parameters_and_normalized_cost() {
    let car = Car::default();
    let mut p = car.get_parameter_vector();
    assert_vector_matches(&Car::default().get_parameter_vector(), &p);
    assert_close(
        car.apply(&p).unwrap(),
        car.objective(EQUAL_WEIGHTS),
        "Argmin cost",
    );
    assert!(car.to_string().contains("center-of-gravity height"));
    p[24] = 1.5;
    let error = car.apply(&p).unwrap_err();
    assert!(matches!(
        error.downcast_ref::<ParameterError>(),
        Some(ParameterError::CatalogIndex { index: 24, .. })
    ));
}

fn research_fixture() -> [f64; PARAMETER_COUNT] {
    [
        0.16, 0.18, 0.30, 0.12, 0.27, 1.1, 0.22, 0.10, 0.25, 0.22, 0.17, 0.89, 0.98, 0.8, 2.0, 1.2,
        0.003, 0.24, 0.32, 0.0, 0.0, 0.0, 0.0, 8.0, 6.0, 1.0, 33.0, 20.0, 0.0, 1.8, 0.80, 0.14,
        0.14, 0.265, 0.615, 0.28, 0.30, 0.36, 0.36,
    ]
}

#[test]
fn matches_the_research_comparison_fixture() {
    // The CMU evaluator's raw outputs, adjusted independently for the
    // choices documented in docs/benchmark-comparison.md.
    let expected = [
        234.525214,
        0.39698118318310116,
        31.82235398532768,
        72.05551261968209,
        1.9781854124301936,
        41_065_545.012840606,
        0.021504,
        9.637618910441825,
        14.605575541212843,
        10.117239939751988,
        515.6360178635048,
    ];
    let car = Car::try_from_parameters(&research_fixture()).unwrap();
    for (i, (&value, expected)) in car.objectives().iter().zip(expected).enumerate() {
        assert_close(value, expected, &format!("research fixture metric {}", i));
    }
    assert_close(
        car.check_nonlinear_constraints()[8],
        -1512.7478619596823,
        "tire-load residual",
    );
    assert_close(
        car.normalized_objectives()[4],
        (4.35020445 - expected[4]) / 4.35020445,
        "normalized acceleration",
    );
}

#[test]
fn rejects_an_unloaded_design_that_passes_all_geometric_checks() {
    let mut p = research_fixture();
    p[28] = 4.0; // Stiffer suspension unloads the tires with the same geometry.
    let car = Car::new_from_parameters(&p);
    assert!(car.check_bounds().iter().all(|&r| r <= 0.0));
    assert!(car.check_linear_constraints().iter().all(|&r| r <= 0.0));
    let residuals = car.check_nonlinear_constraints();
    assert!(residuals[..8].iter().all(|&r| r <= 0.0));
    assert_close(residuals[8], 3477.2521380403177, "tire unloading");
    match Car::try_from_parameters(&p) {
        Err(ParameterError::NegativeNormalLoad { newtons }) => {
            assert_close(newtons, -residuals[8], "tire-load error");
        }
        _ => panic!("expected a negative normal-load error"),
    }
}

#[test]
fn increasing_only_drag_reduces_acceleration_at_fixed_power_and_mass() {
    let mut p = research_fixture();
    p[2] = 0.0;
    let low = Car::try_from_parameters(&p).unwrap().objectives();
    p[2] = 0.70;
    let high = Car::try_from_parameters(&p).unwrap().objectives();
    assert_close(low[0], high[0], "mass at both rear-wing angles");
    assert!(high[2] > low[2]);
    assert!(high[4] > 0.0);
    assert_close(
        low[4] - high[4],
        (high[2] - low[2]) / low[0],
        "drag-induced acceleration loss",
    );
}
