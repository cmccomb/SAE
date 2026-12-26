#![doc = include_str!("../README.md")]

mod constants;
mod parameters;

pub use parameters::{ParameterError, PARAMETER_COUNT};

use crate::constants::{Catalogs, CONST_BOUNDS};
use crate::parameters::{check_intervals, interval_residuals, CATALOG_START, COUPLED_START};
use rand::Rng;
use std::convert::TryInto;

use uom::si::{
    angle::radian,
    f64::{Angle, Length, Mass, MassDensity, Power, Pressure, Torque},
    length::meter,
    mass::kilogram,
    mass_density::kilogram_per_cubic_meter,
    pressure::bar,
};

// Car stores physical quantities with uom. The existing model equations take
// their SI base-unit f64 values at the calculation boundary (`.value`);
// the legacy tire-pressure equations explicitly take bar instead.
const V_CAR: f64 = 26.8;
const W_E: f64 = 3600.0 * 2.0 * std::f64::consts::PI / 60.0;
const RHO_AIR: f64 = 1.225;
const R_TRACK: f64 = 9.0;
const P_BRAKE: f64 = 10_000_000.0;
const C_DC: f64 = 0.04;
const GRAVITY: f64 = 9.81;
const Y_SUSPENSION: f64 = 0.05;
const DYDT_SUSPENSION: f64 = 0.025;

const EVEN_WEIGHTS: [f64; 11] = [1.0; 11];

// Characteristic magnitudes rounded from a sample of feasible designs.
// Negative divisors turn maximization metrics into contributions to a minimized cost.
const OBJECTIVE_DIVISORS: [f64; 11] = [
    1000.0,
    0.6,
    100.0,
    -500.0,
    -0.1,
    15_000_000.0,
    0.03,
    -10.0,
    100.0,
    10.0,
    3000.0,
];

/// A design in the 39-parameter Formula SAE optimization benchmark.
pub struct Car {
    rear_wing_material_index: usize,
    front_wing_material_index: usize,
    side_wing_material_index: usize,
    cabin_material_index: usize,
    impact_attenuator_material_index: usize,
    rear_tire_index: usize,
    front_tire_index: usize,
    brake_index: usize,
    motor_index: usize,
    suspension_index: usize,
    rear_wing_height: Length,
    rear_wing_length: Length,
    rear_wing_angle_of_attack: Angle,
    front_wing_height: Length,
    front_wing_length: Length,
    front_wing_width: Length,
    front_wing_angle_of_attack: Angle,
    side_wings_height: Length,
    side_wings_length: Length,
    side_wings_width: Length,
    side_wings_angle_of_attack: Angle,
    rear_tire_pressure: Pressure,
    front_tire_pressure: Pressure,
    cabin_height: Length,
    cabin_length: Length,
    cabin_width: Length,
    cabin_thickness: Length,
    impact_attenuator_height: Length,
    impact_attenuator_width: Length,
    rear_wing_density: MassDensity,
    front_wing_density: MassDensity,
    side_wing_density: MassDensity,
    cabin_density: MassDensity,
    impact_attenuator_density: MassDensity,
    impact_attenuator_modulus: Pressure,
    rear_tire_radius: Length,
    rear_tire_mass: Mass,
    front_tire_radius: Length,
    front_tire_mass: Mass,
    engine_power: Power,
    engine_torque: Torque,
    engine_mass: Mass,
    brake_radius: Length,
    brake_density: MassDensity,
    brake_length: Length,
    brake_height: Length,
    brake_width: Length,
    rear_suspension_spring_constant: f64,
    rear_suspension_damping_coefficient: f64,
    rear_suspension_mass: Mass,
    front_suspension_spring_constant: f64,
    front_suspension_damping_coefficient: f64,
    front_suspension_mass: Mass,
    rear_wing_width: Length,
    rear_wing_y_position: Length,
    front_wing_y_position: Length,
    side_wing_y_position: Length,
    engine_y_position: Length,
    cabin_y_position: Length,
    impact_attenuator_length: Length,
    impact_attenuator_y_position: Length,
    rear_suspension_y_position: Length,
    front_suspension_y_position: Length,
}

impl Car {
    // The front-wing Y parameter is its center. Using half its height on both
    // sides keeps the wing inside the 0.03–0.25 m clearance envelope. The
    // source workbook used a full height on the lower side, which can invert
    // the range for otherwise valid front-wing heights.
    fn front_wing_center_y_bounds(height: Length) -> (f64, f64) {
        let half_height_m = height.get::<meter>() / 2.0;
        (0.03 + half_height_m, 0.25 - half_height_m)
    }

    /// Samples a feasible design using uniform choices within each interval and catalog.
    pub fn new() -> Self {
        let mut rng = rand::thread_rng();
        let indices = Catalogs::shared()
            .index_counts()
            .map(|len| rng.gen_range(0..len));
        Self::select_design(indices, |[min, max]| rng.gen_range(min..=max.max(min)))
    }

    fn select_design(indices: [usize; 10], mut select: impl FnMut([f64; 2]) -> f64) -> Self {
        let mut p = [0.0; PARAMETER_COUNT];
        for (value, bounds) in p[..CATALOG_START].iter_mut().zip(CONST_BOUNDS) {
            *value = select(bounds);
        }
        for (value, index) in p[CATALOG_START..COUPLED_START].iter_mut().zip(indices) {
            *value = index as f64;
        }
        let coupled_bounds = Self::coupled_bounds(&p);
        for (value, bounds) in p[COUPLED_START..].iter_mut().zip(coupled_bounds) {
            *value = select(bounds);
        }
        Self::from_parameter_array(&p)
    }

    // Bounds from the bundled parameter workbook, with the corrected
    // front-wing center-height interval.
    fn coupled_bounds(p: &[f64; PARAMETER_COUNT]) -> [[f64; 2]; 10] {
        let catalogs = Catalogs::shared();
        let rear_radius = catalogs.tires[&(p[24] as usize)]["radius"];
        let front_radius = catalogs.tires[&(p[25] as usize)]["radius"];
        let engine_height = catalogs.motors[p[27] as usize].height.value;
        let (front_y_min, front_y_max) =
            Self::front_wing_center_y_bounds(Length::new::<meter>(p[3]));
        [
            [0.3, 9.0 - 2.0 * rear_radius],
            [0.5 + p[0] / 2.0, 1.2 - p[0] / 2.0],
            [front_y_min, front_y_max],
            [0.03 + p[7] / 2.0, 0.25 - p[7] / 2.0],
            [0.03 + engine_height / 2.0, 0.5 - engine_height / 2.0],
            [0.03 + p[13] / 2.0, 1.2 - p[13] / 2.0],
            [0.2, 0.7 - p[4]],
            [0.03 + p[17] / 2.0, 1.2 - p[17] / 2.0],
            [rear_radius, 2.0 * rear_radius],
            [front_radius, 2.0 * front_radius],
        ]
    }

    /// Returns 39 optimizer parameters in this fixed order:
    ///
    /// - 0–2: rear-wing height (m), length (m), angle (rad)
    /// - 3–6: front-wing height (m), length (m), width (m), angle (rad)
    /// - 7–10: side-wing height (m), length (m), width (m), angle (rad)
    /// - 11–12: rear and front tire pressure (bar)
    /// - 13–16: cabin height, length, width, thickness (m)
    /// - 17–18: impact-attenuator height and width (m)
    /// - 19–23: rear-wing, front-wing, side-wing, cabin, impact material indices
    /// - 24–28: rear tire, front tire, brake, motor, suspension indices
    /// - 29–34: rear-wing width and rear-wing, front-wing, side-wing, engine,
    ///   cabin center Y positions (m)
    /// - 35–38: impact-attenuator length and center Y, rear and front
    ///   suspension center Y positions (m)
    pub fn get_parameter_vector(&self) -> Vec<f64> {
        self.parameters().to_vec()
    }

    fn parameters(&self) -> [f64; PARAMETER_COUNT] {
        [
            self.rear_wing_height.value,
            self.rear_wing_length.value,
            self.rear_wing_angle_of_attack.value,
            self.front_wing_height.value,
            self.front_wing_length.value,
            self.front_wing_width.value,
            self.front_wing_angle_of_attack.value,
            self.side_wings_height.value,
            self.side_wings_length.value,
            self.side_wings_width.value,
            self.side_wings_angle_of_attack.value,
            self.rear_tire_pressure.get::<bar>(),
            self.front_tire_pressure.get::<bar>(),
            self.cabin_height.value,
            self.cabin_length.value,
            self.cabin_width.value,
            self.cabin_thickness.value,
            self.impact_attenuator_height.value,
            self.impact_attenuator_width.value,
            self.rear_wing_material_index as f64,
            self.front_wing_material_index as f64,
            self.side_wing_material_index as f64,
            self.cabin_material_index as f64,
            self.impact_attenuator_material_index as f64,
            self.rear_tire_index as f64,
            self.front_tire_index as f64,
            self.brake_index as f64,
            self.motor_index as f64,
            self.suspension_index as f64,
            self.rear_wing_width.value,
            self.rear_wing_y_position.value,
            self.front_wing_y_position.value,
            self.side_wing_y_position.value,
            self.engine_y_position.value,
            self.cabin_y_position.value,
            self.impact_attenuator_length.value,
            self.impact_attenuator_y_position.value,
            self.rear_suspension_y_position.value,
            self.front_suspension_y_position.value,
        ]
    }

    /// Reconstructs a design for inspection, including designs outside the geometric bounds.
    ///
    /// Use [`Self::try_from_parameters`] for checked optimizer inputs.
    ///
    /// # Panics
    ///
    /// Panics if the length differs from [`PARAMETER_COUNT`], any entry is nonfinite,
    /// or any catalog index is fractional or unavailable.
    pub fn new_from_parameters(p: &[f64]) -> Self {
        let p = Self::decode_parameters(p).unwrap_or_else(|error| panic!("{}", error));
        Self::from_parameter_array(p)
    }

    /// Reconstructs a feasible design from [`Self::get_parameter_vector`]'s order and units.
    ///
    /// Requires exactly [`PARAMETER_COUNT`] finite values and whole, zero-based catalog
    /// indices. Continuous values must lie within the fixed and coupled intervals,
    /// with a rounding tolerance of 1e-12 in the parameter's units.
    ///
    /// # Errors
    ///
    /// Returns a [`ParameterError`] identifying the first failed validation check.
    pub fn try_from_parameters(p: &[f64]) -> Result<Self, ParameterError> {
        let p = Self::decode_parameters(p)?;
        check_intervals(p, &CONST_BOUNDS, 0)?;
        check_intervals(p, &Self::coupled_bounds(p), COUPLED_START)?;
        Ok(Self::from_parameter_array(p))
    }

    fn decode_parameters(p: &[f64]) -> Result<&[f64; PARAMETER_COUNT], ParameterError> {
        let p: &[f64; PARAMETER_COUNT] = p
            .try_into()
            .map_err(|_| ParameterError::Length { actual: p.len() })?;
        for (index, &value) in p.iter().enumerate() {
            if !value.is_finite() {
                return Err(ParameterError::NonFinite { index, value });
            }
        }

        for (offset, count) in Catalogs::shared()
            .index_counts()
            .iter()
            .copied()
            .enumerate()
        {
            let index = CATALOG_START + offset;
            let value = p[index];
            if value < 0.0 || value >= count as f64 || value.fract() != 0.0 {
                return Err(ParameterError::CatalogIndex {
                    index,
                    value,
                    count,
                });
            }
        }
        Ok(p)
    }

    fn from_parameter_array(p: &[f64; PARAMETER_COUNT]) -> Self {
        let Catalogs {
            tires,
            brakes,
            motors,
            materials,
            suspensions,
        } = Catalogs::shared();

        // Pull out indices
        let rear_wing_material_index = p[19] as usize;
        let front_wing_material_index = p[20] as usize;
        let side_wing_material_index = p[21] as usize;
        let cabin_material_index = p[22] as usize;
        let impact_attenuator_material_index = p[23] as usize;
        let rear_tire_index = p[24] as usize;
        let front_tire_index = p[25] as usize;
        let brake_index = p[26] as usize;
        let motor_index = p[27] as usize;
        let suspension_index = p[28] as usize;

        Car {
            rear_wing_material_index,
            front_wing_material_index,
            side_wing_material_index,
            cabin_material_index,
            impact_attenuator_material_index,
            rear_tire_index,
            front_tire_index,
            brake_index,
            motor_index,
            suspension_index,
            rear_wing_height: Length::new::<meter>(p[0]),
            rear_wing_length: Length::new::<meter>(p[1]),
            rear_wing_angle_of_attack: Angle::new::<radian>(p[2]),
            front_wing_height: Length::new::<meter>(p[3]),
            front_wing_length: Length::new::<meter>(p[4]),
            front_wing_width: Length::new::<meter>(p[5]),
            front_wing_angle_of_attack: Angle::new::<radian>(p[6]),
            side_wings_height: Length::new::<meter>(p[7]),
            side_wings_length: Length::new::<meter>(p[8]),
            side_wings_width: Length::new::<meter>(p[9]),
            side_wings_angle_of_attack: Angle::new::<radian>(p[10]),
            rear_tire_pressure: Pressure::new::<bar>(p[11]),
            front_tire_pressure: Pressure::new::<bar>(p[12]),
            cabin_height: Length::new::<meter>(p[13]),
            cabin_length: Length::new::<meter>(p[14]),
            cabin_width: Length::new::<meter>(p[15]),
            cabin_thickness: Length::new::<meter>(p[16]),
            impact_attenuator_height: Length::new::<meter>(p[17]),
            impact_attenuator_width: Length::new::<meter>(p[18]),
            rear_wing_density: materials[rear_wing_material_index].density,
            front_wing_density: materials[front_wing_material_index].density,
            side_wing_density: materials[side_wing_material_index].density,
            cabin_density: materials[cabin_material_index].density,
            impact_attenuator_density: materials[impact_attenuator_material_index].density,
            impact_attenuator_modulus: materials[impact_attenuator_material_index].modulus,
            rear_tire_radius: Length::new::<meter>(tires[&rear_tire_index]["radius"]),
            rear_tire_mass: Mass::new::<kilogram>(tires[&rear_tire_index]["mass"]),
            front_tire_radius: Length::new::<meter>(tires[&front_tire_index]["radius"]),
            front_tire_mass: Mass::new::<kilogram>(tires[&front_tire_index]["mass"]),
            engine_power: motors[motor_index].power,
            engine_torque: motors[motor_index].torque,
            engine_mass: motors[motor_index].mass,
            brake_radius: Length::new::<meter>(brakes[&brake_index]["radius"]),
            brake_density: MassDensity::new::<kilogram_per_cubic_meter>(
                brakes[&brake_index]["density"],
            ),
            brake_length: Length::new::<meter>(brakes[&brake_index]["length"]),
            brake_height: Length::new::<meter>(brakes[&brake_index]["height"]),
            brake_width: Length::new::<meter>(brakes[&brake_index]["width"]),
            rear_suspension_spring_constant: suspensions[suspension_index]
                .rear_spring_constant_newtons_per_meter,
            rear_suspension_damping_coefficient: suspensions[suspension_index]
                .rear_damping_coefficient_newton_seconds_per_meter,
            rear_suspension_mass: suspensions[suspension_index].rear_mass,
            front_suspension_spring_constant: suspensions[suspension_index]
                .front_spring_constant_newtons_per_meter,
            front_suspension_damping_coefficient: suspensions[suspension_index]
                .front_damping_coefficient_newton_seconds_per_meter,
            front_suspension_mass: suspensions[suspension_index].front_mass,
            rear_wing_width: Length::new::<meter>(p[29]),
            rear_wing_y_position: Length::new::<meter>(p[30]),
            front_wing_y_position: Length::new::<meter>(p[31]),
            side_wing_y_position: Length::new::<meter>(p[32]),
            engine_y_position: Length::new::<meter>(p[33]),
            cabin_y_position: Length::new::<meter>(p[34]),
            impact_attenuator_length: Length::new::<meter>(p[35]),
            impact_attenuator_y_position: Length::new::<meter>(p[36]),
            rear_suspension_y_position: Length::new::<meter>(p[37]),
            front_suspension_y_position: Length::new::<meter>(p[38]),
        }
    }

    /// Returns the dimensionless cost to minimize.
    ///
    /// Each raw metric is divided by the characteristic scale documented in
    /// [`Self::objectives`] and given a negative sign when higher is better.
    /// Use finite nonnegative weights for relative importance. Equal weights
    /// give equal importance to a one-scale change, and a weight of zero
    /// excludes that metric for feasible designs.
    pub fn objective(&self, weights: [f64; 11]) -> f64 {
        self.objectives()
            .iter()
            .zip(OBJECTIVE_DIVISORS)
            .zip(weights)
            .map(|((&value, divisor), weight)| weight * (value / divisor))
            .sum()
    }

    /// Returns the eleven raw performance metrics in weight-vector order.
    ///
    /// | Index | Metric | Units | Desired direction | Characteristic scale |
    /// |---:|---|---|---|---:|
    /// | 0 | Mass | kg | Minimize | 1,000 |
    /// | 1 | Center-of-gravity height | m | Minimize | 0.6 |
    /// | 2 | Aerodynamic drag | N | Minimize | 100 |
    /// | 3 | Aerodynamic downforce | N | Maximize | 500 |
    /// | 4 | Longitudinal acceleration | m/s² | Maximize | 0.1 |
    /// | 5 | Crash force | N | Minimize | 15,000,000 |
    /// | 6 | Impact attenuator volume | m³ | Minimize | 0.03 |
    /// | 7 | Corner speed | m/s | Maximize | 10 |
    /// | 8 | Braking distance | m | Minimize | 100 |
    /// | 9 | Suspension acceleration | m/s² | Minimize | 10 |
    /// | 10 | Pitch moment magnitude | N·m | Minimize | 3,000 |
    ///
    /// Scales are fixed across designs so scores remain comparable.
    pub fn objectives(&self) -> [f64; 11] {
        [
            self.mass(),
            self.center_of_gravity(),
            self.total_drag_force(),
            self.total_downward_force(),
            self.acceleration(),
            self.crash_force(),
            self.impact_attenuator_volume(),
            self.corner_velocity(),
            self.braking_distance(),
            self.suspension_acceleration(),
            self.pitch_moment(),
        ]
    }

    /// Signed interval residuals for parameters 0 through 28 in vector order.
    ///
    /// Each parameter contributes the pair `[lower - value, value - upper]`
    /// in its native units. Positive means outside that limit. Residuals
    /// within 1e-12 of zero are reported as zero. Construction checks catalog
    /// integrality separately.
    pub fn check_bounds(&self) -> Vec<f64> {
        let p = self.parameters();
        let catalog_bounds = Catalogs::shared()
            .index_counts()
            .map(|count| [0.0, (count - 1) as f64]);
        CONST_BOUNDS
            .iter()
            .chain(&catalog_bounds)
            .zip(p)
            .flat_map(|(&bounds, value)| interval_residuals(value, bounds))
            .collect()
    }

    /// Catalog-dependent residuals for the rear-wing width and the engine,
    /// rear-suspension and front-suspension heights (indices 29, 33, 37, 38).
    ///
    /// Each limit uses the selected engine height or tire radius. Residuals
    /// are in meters and use [`Self::check_bounds`]'s sign convention.
    pub fn check_nonlinear_constraints(&self) -> Vec<f64> {
        self.coupled_residuals(&[29, 33, 37, 38])
    }

    /// Affine geometric residuals for the rear-wing, front-wing, side-wing and
    /// cabin heights and the impact attenuator's length and height
    /// (indices 30, 31, 32, 34, 35, 36).
    ///
    /// These are placement limits for the center Y coordinates and the combined
    /// front-wing and attenuator length. Residuals are in meters and use
    /// [`Self::check_bounds`]'s sign convention.
    pub fn check_linear_constraints(&self) -> Vec<f64> {
        self.coupled_residuals(&[30, 31, 32, 34, 35, 36])
    }

    fn coupled_residuals(&self, indices: &[usize]) -> Vec<f64> {
        let p = self.parameters();
        let bounds = Self::coupled_bounds(&p);
        indices
            .iter()
            .flat_map(|&i| interval_residuals(p[i], bounds[i - COUPLED_START]))
            .collect()
    }

    pub fn center_of_gravity(&self) -> f64 {
        let total_mass = self.mass();
        let t1 = (self.mass_rear_wing() * self.rear_wing_y_position.value
            + self.mass_front_wing() * self.front_wing_y_position.value
            + self.engine_mass.value * self.engine_y_position.value
            + self.mass_cabin() * self.cabin_y_position.value
            + self.mass_impact_attenuator() * self.impact_attenuator_y_position.value)
            / total_mass;
        let t2 = 2.0
            * (self.mass_side_wings() * self.side_wing_y_position.value
                + self.rear_tire_mass.value * self.rear_tire_radius.value
                + self.front_tire_mass.value * self.front_tire_radius.value
                + self.mass_brake() * self.front_tire_radius.value
                + self.rear_suspension_mass.value * self.rear_suspension_y_position.value
                + self.front_suspension_mass.value * self.front_suspension_y_position.value)
            / total_mass;
        return t1 + t2;
    }

    pub fn mass(&self) -> f64 {
        self.mass_rear_wing()
            + self.mass_front_wing()
            + 2.0 * self.mass_side_wings()
            + 2.0 * self.rear_tire_mass.value
            + 2.0 * self.front_tire_mass.value
            + self.engine_mass.value
            + self.mass_cabin()
            + self.mass_impact_attenuator()
            + 4.0 * self.mass_brake()
            + 2.0 * self.rear_suspension_mass.value
            + 2.0 * self.front_suspension_mass.value
    }

    fn mass_rear_wing(&self) -> f64 {
        self.rear_wing_length.value
            * self.rear_wing_width.value
            * self.rear_wing_height.value
            * self.rear_wing_density.value
    }

    fn mass_front_wing(&self) -> f64 {
        self.front_wing_length.value
            * self.front_wing_width.value
            * self.front_wing_height.value
            * self.front_wing_density.value
    }

    fn mass_side_wings(&self) -> f64 {
        self.side_wings_length.value
            * self.side_wings_width.value
            * self.side_wings_height.value
            * self.side_wing_density.value
    }
    fn mass_impact_attenuator(&self) -> f64 {
        self.impact_attenuator_length.value
            * self.impact_attenuator_width.value
            * self.impact_attenuator_height.value
            * self.impact_attenuator_density.value
    }
    // Thin-walled closed rectangular shell with six uniform panels.
    fn mass_cabin(&self) -> f64 {
        let height = self.cabin_height.value;
        let length = self.cabin_length.value;
        let width = self.cabin_width.value;
        let area = 2.0 * (height * length + height * width + length * width);
        area * self.cabin_thickness.value * self.cabin_density.value
    }

    fn mass_brake(&self) -> f64 {
        self.brake_length.value
            * self.brake_width.value
            * self.brake_height.value
            * self.brake_density.value
    }

    // aspect ratio of wing
    fn aspect_ratio(w: f64, alpha: f64, l: f64) -> f64 {
        w * alpha.cos() / l
    }

    // lift co-effecient
    fn lift_coefficient(aspect_ratio: f64, alpha: f64) -> f64 {
        2.0 * std::f64::consts::PI * (aspect_ratio / (aspect_ratio + 2.0)) * alpha
    }

    // drag co-efficient
    fn drag_coefficient(lift_coefficient: f64, aspect_ratio: f64) -> f64 {
        return lift_coefficient.powi(2) / (std::f64::consts::PI * aspect_ratio);
    }

    // wing downforce
    fn wing_down_force(&self, w: f64, h: f64, l: f64, alpha: f64) -> f64 {
        let wing_aspect_ratio = Car::aspect_ratio(w, alpha, l);
        let c_lift = Car::lift_coefficient(wing_aspect_ratio, alpha);
        0.5 * alpha * h * w * RHO_AIR * (V_CAR.powi(2)) * c_lift
    }

    // wing drag
    fn wing_drag_force(&self, w: f64, h: f64, l: f64, alpha: f64) -> f64 {
        let wing_aspect_ratio = Car::aspect_ratio(w, alpha, l);
        let c_lift = Car::lift_coefficient(wing_aspect_ratio, alpha);
        let c_drag = Car::drag_coefficient(c_lift, wing_aspect_ratio);
        Car::drag_force(w, h, c_drag)
    }

    // drag
    fn drag_force(w: f64, h: f64, c_drag: f64) -> f64 {
        return 0.5 * w * h * RHO_AIR * V_CAR.powi(2) * c_drag;
    }
    // # objective 3 - total drag (minimize)
    fn total_drag_force(&self) -> f64 {
        let cabin_drag = Car::drag_force(self.cabin_width.value, self.cabin_height.value, C_DC);
        let rear_wing_drag = self.wing_drag_force(
            self.rear_wing_width.value,
            self.rear_wing_height.value,
            self.rear_wing_length.value,
            self.rear_wing_angle_of_attack.value,
        );
        let front_wing_drag = self.wing_drag_force(
            self.front_wing_width.value,
            self.front_wing_height.value,
            self.front_wing_length.value,
            self.front_wing_angle_of_attack.value,
        );
        let side_wing_drag = self.wing_drag_force(
            self.side_wings_width.value,
            self.side_wings_height.value,
            self.side_wings_length.value,
            self.side_wings_angle_of_attack.value,
        );
        rear_wing_drag + front_wing_drag + 2.0 * side_wing_drag + cabin_drag
    }

    // # objective 4 - total downforce (maximize)
    fn total_downward_force(&self) -> f64 {
        let rear_wing_downforce = self.wing_down_force(
            self.rear_wing_width.value,
            self.rear_wing_height.value,
            self.rear_wing_length.value,
            self.rear_wing_angle_of_attack.value,
        );
        let front_wing_downforce = self.wing_down_force(
            self.front_wing_width.value,
            self.front_wing_height.value,
            self.front_wing_length.value,
            self.front_wing_angle_of_attack.value,
        );
        let side_wing_downforce = self.wing_down_force(
            self.side_wings_width.value,
            self.side_wings_height.value,
            self.side_wings_length.value,
            self.side_wings_angle_of_attack.value,
        );
        rear_wing_downforce + front_wing_downforce + 2.0 * side_wing_downforce
    }

    // rolling resistance
    fn rolling_resistance(&self, tire_pressure_bar: f64) -> f64 {
        let c = 0.005 + 1.0 / tire_pressure_bar * (0.01 + 0.0095 * ((V_CAR * 3.6 / 100.0).powi(2)));
        return c * self.mass() * GRAVITY;
    }
    // # objective 5 - acceleration (maximize)
    fn acceleration(&self) -> f64 {
        let total_resistance =
            self.total_drag_force() + self.rolling_resistance(self.rear_tire_pressure.get::<bar>());

        let w_wheels = V_CAR / self.rear_tire_radius.value;
        let efficiency = total_resistance * V_CAR / self.engine_power.value;
        let torque = self.engine_torque.value;

        let f_wheels = torque * efficiency * W_E / (self.rear_tire_radius.value * w_wheels);

        (f_wheels - total_resistance) / self.mass()
    }

    // # objective 6 - crash force (minimize)
    fn crash_force(&self) -> f64 {
        (self.mass()
            * V_CAR.powi(2)
            * self.impact_attenuator_width.value
            * self.impact_attenuator_height.value
            * self.impact_attenuator_modulus.value
            / (2.0 * self.impact_attenuator_length.value))
            .sqrt()
    }

    // # objective 7 - impact attenuator volume (minimize)
    fn impact_attenuator_volume(&self) -> f64 {
        self.impact_attenuator_length.value
            * self.impact_attenuator_height.value
            * self.impact_attenuator_width.value
    }

    fn suspension_force(k: f64, c: f64) -> f64 {
        k * Y_SUSPENSION + c * DYDT_SUSPENSION
    }
    // # objective 8 - corner velocity in skid pad (maximize)
    fn corner_velocity(&self) -> f64 {
        let front_suspension_force = Car::suspension_force(
            self.front_suspension_spring_constant,
            self.front_suspension_damping_coefficient,
        );
        let rear_suspension_force = Car::suspension_force(
            self.rear_suspension_spring_constant,
            self.rear_suspension_damping_coefficient,
        );
        let downforce = self.total_downward_force();
        let mass = self.mass();

        let lateral_grip = 1.6;
        let forces =
            downforce + mass * GRAVITY - 2.0 * front_suspension_force - 2.0 * rear_suspension_force;

        return if forces < 0.0 {
            0.0
        } else {
            (forces * lateral_grip * R_TRACK / mass).sqrt()
        };
    }
    // # objective 9 - (minimize)
    fn braking_distance(&self) -> f64 {
        let mass = self.mass();
        let rolling_coefficient = 0.005
            + 1.0 / self.rear_tire_pressure.get::<bar>()
                * (0.01 + 0.0095 * ((V_CAR * 3.6 / 100.0).powi(2)));

        let pad_area = self.brake_height.value * self.brake_width.value;
        let c_brk = 0.37;
        let brake_torque = 2.0 * c_brk * P_BRAKE * pad_area * self.brake_radius.value;

        let front_suspension_force = Car::suspension_force(
            self.front_suspension_spring_constant,
            self.front_suspension_damping_coefficient,
        );
        let rear_suspension_force = Car::suspension_force(
            self.rear_suspension_spring_constant,
            self.rear_suspension_damping_coefficient,
        );
        let mut normal_force = mass * GRAVITY + self.total_downward_force()
            - 2.0 * rear_suspension_force
            - 2.0 * front_suspension_force;
        if normal_force <= 0.0 {
            normal_force = 1e-10;
        }
        let a_brk = normal_force * rolling_coefficient / mass
            + 4.0 * brake_torque / (self.rear_tire_radius.value * mass);
        return V_CAR.powi(2) / (2.0 * a_brk);
    }

    // # objective 10 - (minimize)
    fn suspension_acceleration(&self) -> f64 {
        let front_suspension_force = Car::suspension_force(
            self.front_suspension_spring_constant,
            self.front_suspension_damping_coefficient,
        );
        let rear_suspension_force = Car::suspension_force(
            self.rear_suspension_spring_constant,
            self.rear_suspension_damping_coefficient,
        );
        let mass = self.mass();
        let downforce = self.total_downward_force();
        return -(2.0 * front_suspension_force
            - 2.0 * rear_suspension_force
            - mass * GRAVITY
            - downforce)
            / mass;
    }

    // # objective 11 - (minimize)
    fn pitch_moment(&self) -> f64 {
        let front_suspension_force = Car::suspension_force(
            self.front_suspension_spring_constant,
            self.front_suspension_damping_coefficient,
        );
        let rear_suspension_force = Car::suspension_force(
            self.rear_suspension_spring_constant,
            self.rear_suspension_damping_coefficient,
        );
        let rear_wing_downforce = self.wing_down_force(
            self.rear_wing_width.value,
            self.rear_wing_height.value,
            self.rear_wing_length.value,
            self.rear_wing_angle_of_attack.value,
        );
        let front_wing_downforce = self.wing_down_force(
            self.front_wing_width.value,
            self.front_wing_height.value,
            self.front_wing_length.value,
            self.front_wing_angle_of_attack.value,
        );
        let side_wing_downforce = self.wing_down_force(
            self.side_wings_width.value,
            self.side_wings_height.value,
            self.side_wings_length.value,
            self.side_wings_angle_of_attack.value,
        );
        let lcg = self.cabin_length.value;
        let lf = 0.5;
        return (2.0 * front_suspension_force * lf
            + 2.0 * rear_suspension_force * lf
            + rear_wing_downforce * (lcg - self.rear_wing_length.value)
            - front_wing_downforce * (lcg - self.front_wing_length.value)
            - 2.0 * side_wing_downforce * (lcg - self.side_wings_length.value))
            .abs();
    }
}

impl Default for Car {
    /// Uses the first entry of each catalog and the midpoint of each interval.
    fn default() -> Self {
        Self::select_design([0; 10], |[min, max]| (min + max) / 2.0)
    }
}

impl argmin::prelude::ArgminOp for Car {
    type Param = Vec<f64>;
    type Output = f64;
    type Hessian = ();
    type Jacobian = ();
    type Float = f64;

    fn apply(&self, param: &Self::Param) -> Result<Self::Output, argmin::prelude::Error> {
        Ok(Car::try_from_parameters(param)?.objective(EVEN_WEIGHTS))
    }
}

impl std::fmt::Display for Car {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "SAE car ({:.1} kg, center-of-gravity height {:.3} m)",
            self.mass(),
            self.center_of_gravity(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uom::si::pressure::pascal;

    #[test]
    fn tire_pressure_uses_bar_in_the_parameter_vector_and_legacy_equation() {
        let mut parameters = Car::new().get_parameter_vector();
        parameters[11] = 1.0;
        parameters[12] = 0.8;
        let car = Car::new_from_parameters(&parameters);

        assert_eq!(car.rear_tire_pressure.get::<pascal>(), 100_000.0);
        assert_eq!(car.get_parameter_vector()[11], 1.0);
        assert_eq!(car.get_parameter_vector()[12], 0.8);

        let rolling_coefficient = 0.005 + (0.01 + 0.0095 * ((V_CAR * 3.6 / 100.0).powi(2))) / 1.0;
        let resistance = car.total_drag_force() + rolling_coefficient * car.mass() * GRAVITY;
        let wheel_speed = V_CAR / car.rear_tire_radius.value;
        let efficiency = resistance * V_CAR / car.engine_power.value;
        let wheel_force =
            car.engine_torque.value * efficiency * W_E / (car.rear_tire_radius.value * wheel_speed);
        let expected_acceleration = (wheel_force - resistance) / car.mass();
        assert!((car.acceleration() - expected_acceleration).abs() < 1e-10);
    }

    #[test]
    fn front_wing_center_bounds_are_feasible_at_both_height_limits() {
        for height_m in constants::CONST_BOUNDS[3] {
            let (lower, upper) = Car::front_wing_center_y_bounds(Length::new::<meter>(height_m));
            assert!((lower - (0.03 + height_m / 2.0)).abs() < 1e-12);
            assert!((upper - (0.25 - height_m / 2.0)).abs() < 1e-12);
            assert!(lower <= upper, "height {} m inverted its Y range", height_m);
        }
    }

    #[test]
    fn reconstruction_refreshes_catalog_derived_fields() {
        let mut parameters = Car::new().get_parameter_vector();
        parameters[19..29].copy_from_slice(&[
            12.0, 1.0, 2.0, 3.0, 4.0, // material indices
            6.0, 0.0, 33.0, 20.0, 4.0, // tire, brake, motor, suspension indices
        ]);
        let car = Car::new_from_parameters(&parameters);
        let materials = constants::get_materials();
        let motors = constants::get_motors();
        let suspensions = constants::get_suspensions();
        let brakes = constants::get_brakes();
        let tires = constants::get_tires();

        assert_eq!(car.rear_wing_density, materials[12].density);
        assert_eq!(car.front_wing_density, materials[1].density);
        assert_eq!(car.side_wing_density, materials[2].density);
        assert_eq!(car.cabin_density, materials[3].density);
        assert_eq!(car.impact_attenuator_density, materials[4].density);
        assert_eq!(car.impact_attenuator_modulus, materials[4].modulus);
        assert_eq!(car.rear_tire_radius.get::<meter>(), tires[&6]["radius"]);
        assert_eq!(car.front_tire_mass.get::<kilogram>(), tires[&0]["mass"]);
        assert_eq!(car.engine_power, motors[20].power);
        assert_eq!(car.engine_torque, motors[20].torque);
        assert_eq!(car.engine_mass, motors[20].mass);
        assert_eq!(car.brake_radius.get::<meter>(), brakes[&33]["radius"]);
        assert_eq!(
            car.rear_suspension_spring_constant,
            suspensions[4].rear_spring_constant_newtons_per_meter
        );
        assert_eq!(
            car.front_suspension_damping_coefficient,
            suspensions[4].front_damping_coefficient_newton_seconds_per_meter
        );
        assert_eq!(car.rear_suspension_mass, suspensions[4].rear_mass);
        assert_eq!(car.front_suspension_mass, suspensions[4].front_mass);
    }

    #[test]
    fn cabin_mass_includes_three_distinct_panel_pairs() {
        let mut p = Car::default().get_parameter_vector();
        p[13..17].copy_from_slice(&[0.8, 2.0, 1.2, 0.003]);
        let car = Car::try_from_parameters(&p).unwrap();
        // Six panels totaling 9.92 m², 3 mm thick, made of 900 kg/m³ HDPE.
        assert!((car.mass_cabin() - 26.784).abs() < 1e-10);
    }
}
