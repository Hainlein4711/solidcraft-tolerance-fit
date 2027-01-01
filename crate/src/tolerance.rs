use serde_json::{Value, json};

use crate::common::{
    OVERRUN, PlanError, Step, block_step, boolean, choice, cylinder_step, number, round,
};

#[derive(Debug, Clone, PartialEq)]
pub struct IsoFitRequest {
    pub nominal_mm: f64,
    pub fit_class: String,
    pub block_height_mm: f64,
    pub include_pin: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FitLimits {
    pub hole_es_um: f64,
    pub hole_ei_um: f64,
    pub shaft_es_um: f64,
    pub shaft_ei_um: f64,
    pub min_clearance_um: f64,
    pub max_clearance_um: f64,
    pub hole_diameter_mm: f64,
    pub pin_diameter_mm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StackupRequest {
    pub dim1_mm: f64,
    pub tol1_mm: f64,
    pub dim2_mm: f64,
    pub tol2_mm: f64,
    pub dim3_mm: f64,
    pub tol3_mm: f64,
    pub target_gap_mm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StackupResult {
    pub nominal_total_mm: f64,
    pub worst_case_tol_mm: f64,
    pub rss_3sigma_tol_mm: f64,
    pub min_gap_wc_mm: f64,
    pub max_gap_wc_mm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CombRequest {
    pub base_clearance_mm: f64,
    pub step_mm: f64,
    pub pin_diameter_mm: f64,
    pub height_mm: f64,
}

pub fn iso_fit_request(params: &Value) -> Result<IsoFitRequest, PlanError> {
    let nominal_mm = number(params, "nominal_mm", 12.0, (3.0, 80.0))?;
    let fit_class = choice(
        params,
        "fit_class",
        "H7/g6-sliding",
        &[
            "H7/g6-sliding",
            "H7/h6-locational",
            "H7/k6-transition",
            "H7/p6-press",
            "H8/f7-running",
            "fdm-loose",
            "fdm-snug",
            "fdm-press",
        ],
    )?;
    let block_height_mm = number(params, "block_height_mm", 12.0, (5.0, 40.0))?;
    let include_pin = boolean(params, "include_pin", true)?;
    Ok(IsoFitRequest {
        nominal_mm,
        fit_class,
        block_height_mm,
        include_pin,
    })
}

fn iso286_band_index(nominal_mm: f64) -> usize {
    if nominal_mm <= 3.0 {
        0
    } else if nominal_mm <= 6.0 {
        1
    } else if nominal_mm <= 10.0 {
        2
    } else if nominal_mm <= 18.0 {
        3
    } else if nominal_mm <= 30.0 {
        4
    } else if nominal_mm <= 50.0 {
        5
    } else {
        6
    }
}

/// Exact ISO 286-2:2010 fundamental deviations (es, ei) in µm for 1..=80 mm.
fn iso286_limits(nominal_mm: f64, fit_class: &str) -> (f64, f64, f64, f64) {
    let idx = iso286_band_index(nominal_mm);
    // (ES, EI) for holes
    const H7: [(f64, f64); 7] = [
        (10.0, 0.0),
        (12.0, 0.0),
        (15.0, 0.0),
        (18.0, 0.0),
        (21.0, 0.0),
        (25.0, 0.0),
        (30.0, 0.0),
    ];
    const H8: [(f64, f64); 7] = [
        (14.0, 0.0),
        (18.0, 0.0),
        (22.0, 0.0),
        (27.0, 0.0),
        (33.0, 0.0),
        (39.0, 0.0),
        (46.0, 0.0),
    ];
    // (es, ei) for shafts
    const F7: [(f64, f64); 7] = [
        (-6.0, -16.0),
        (-10.0, -22.0),
        (-13.0, -28.0),
        (-16.0, -34.0),
        (-20.0, -41.0),
        (-25.0, -50.0),
        (-30.0, -60.0),
    ];
    const G6: [(f64, f64); 7] = [
        (-2.0, -8.0),
        (-4.0, -12.0),
        (-5.0, -14.0),
        (-6.0, -17.0),
        (-7.0, -20.0),
        (-9.0, -25.0),
        (-10.0, -29.0),
    ];
    const H6: [(f64, f64); 7] = [
        (0.0, -6.0),
        (0.0, -8.0),
        (0.0, -9.0),
        (0.0, -11.0),
        (0.0, -13.0),
        (0.0, -16.0),
        (0.0, -19.0),
    ];
    const K6: [(f64, f64); 7] = [
        (6.0, 0.0),
        (9.0, 1.0),
        (10.0, 1.0),
        (12.0, 1.0),
        (15.0, 2.0),
        (18.0, 2.0),
        (21.0, 2.0),
    ];
    const P6: [(f64, f64); 7] = [
        (12.0, 6.0),
        (20.0, 12.0),
        (24.0, 15.0),
        (29.0, 18.0),
        (35.0, 22.0),
        (42.0, 26.0),
        (51.0, 32.0),
    ];

    match fit_class {
        "H7/g6-sliding" => (H7[idx].0, H7[idx].1, G6[idx].0, G6[idx].1),
        "H7/h6-locational" => (H7[idx].0, H7[idx].1, H6[idx].0, H6[idx].1),
        "H7/k6-transition" => (H7[idx].0, H7[idx].1, K6[idx].0, K6[idx].1),
        "H7/p6-press" => (H7[idx].0, H7[idx].1, P6[idx].0, P6[idx].1),
        "H8/f7-running" => (H8[idx].0, H8[idx].1, F7[idx].0, F7[idx].1),
        "fdm-loose" => (100.0, 0.0, -150.0, -250.0),
        "fdm-snug" => (60.0, 0.0, -40.0, -140.0),
        _ => (0.0, -40.0, 50.0, -50.0), // fdm-press
    }
}

pub fn compute_fit_limits(r: &IsoFitRequest) -> FitLimits {
    let (hole_es_um, hole_ei_um, shaft_es_um, shaft_ei_um) =
        iso286_limits(r.nominal_mm, r.fit_class.as_str());
    let min_clearance_um = hole_ei_um - shaft_es_um;
    let max_clearance_um = hole_es_um - shaft_ei_um;
    let hole_mid_mm = (hole_es_um + hole_ei_um) * 0.5 / 1000.0;
    let shaft_mid_mm = (shaft_es_um + shaft_ei_um) * 0.5 / 1000.0;
    let hole_diameter_mm = r.nominal_mm + hole_mid_mm;
    let pin_diameter_mm = (r.nominal_mm + shaft_mid_mm).max(1.0);
    FitLimits {
        hole_es_um,
        hole_ei_um,
        shaft_es_um,
        shaft_ei_um,
        min_clearance_um,
        max_clearance_um,
        hole_diameter_mm,
        pin_diameter_mm,
    }
}

pub fn iso_fit_steps(r: &IsoFitRequest, x0: f64) -> (Vec<Step>, FitLimits) {
    let lim = compute_fit_limits(r);
    let block_w = (lim.hole_diameter_mm * 2.4).max(24.0);
    let cx = x0 + block_w * 0.5;
    let cy = block_w * 0.5;
    let mut steps = vec![
        block_step(
            0,
            true,
            "ISO Fit Gauge",
            [x0, 0.0, 0.0],
            [x0 + block_w, block_w, r.block_height_mm],
            "new",
        ),
        cylinder_step(
            0,
            false,
            "",
            [cx, cy, -OVERRUN],
            lim.hole_diameter_mm,
            r.block_height_mm + 2.0 * OVERRUN,
            "cut",
        ),
    ];
    if r.include_pin {
        let px = x0 + block_w + 12.0 + lim.pin_diameter_mm * 0.5;
        let base_d = (lim.pin_diameter_mm + 6.0).min(block_w);
        steps.push(cylinder_step(
            1,
            true,
            "Fit Test Pin",
            [px, cy, 0.0],
            base_d,
            4.0,
            "new",
        ));
        steps.push(cylinder_step(
            1,
            false,
            "",
            [px, cy, 3.9],
            lim.pin_diameter_mm,
            r.block_height_mm + 2.0,
            "join",
        ));
    }
    (steps, lim)
}

pub fn stackup_request(params: &Value) -> Result<StackupRequest, PlanError> {
    Ok(StackupRequest {
        dim1_mm: number(params, "dim1_mm", 40.0, (2.0, 500.0))?,
        tol1_mm: number(params, "tol1_mm", 0.15, (0.01, 5.0))?,
        dim2_mm: number(params, "dim2_mm", 35.0, (2.0, 500.0))?,
        tol2_mm: number(params, "tol2_mm", 0.15, (0.01, 5.0))?,
        dim3_mm: number(params, "dim3_mm", 25.0, (2.0, 500.0))?,
        tol3_mm: number(params, "tol3_mm", 0.20, (0.01, 5.0))?,
        target_gap_mm: number(params, "target_gap_mm", 101.0, (5.0, 1600.0))?,
    })
}

pub fn compute_stackup(r: &StackupRequest) -> StackupResult {
    let nominal_total_mm = r.dim1_mm + r.dim2_mm + r.dim3_mm;
    let worst_case_tol_mm = r.tol1_mm + r.tol2_mm + r.tol3_mm;
    let rss_3sigma_tol_mm =
        (r.tol1_mm.powi(2) + r.tol2_mm.powi(2) + r.tol3_mm.powi(2)).sqrt();
    let nominal_gap = r.target_gap_mm - nominal_total_mm;
    StackupResult {
        nominal_total_mm,
        worst_case_tol_mm,
        rss_3sigma_tol_mm,
        min_gap_wc_mm: nominal_gap - worst_case_tol_mm,
        max_gap_wc_mm: nominal_gap + worst_case_tol_mm,
    }
}

pub fn stackup_steps(r: &StackupRequest, x0: f64) -> Vec<Step> {
    let w = 24.0;
    let h = 12.0;
    let x1 = x0 + r.dim1_mm;
    let x2 = x1 + r.dim2_mm;
    let x3 = x2 + r.dim3_mm;
    vec![
        block_step(
            0,
            true,
            "Tolerance Stack Bar",
            [x0, 0.0, 0.0],
            [x1, w, h],
            "new",
        ),
        block_step(
            0,
            false,
            "",
            [x1 - 0.1, 2.0, 0.0],
            [x2, w - 2.0, h * 0.85],
            "join",
        ),
        block_step(
            0,
            false,
            "",
            [x2 - 0.1, 4.0, 0.0],
            [x3, w - 4.0, h * 0.7],
            "join",
        ),
    ]
}

pub fn comb_request(params: &Value) -> Result<CombRequest, PlanError> {
    Ok(CombRequest {
        base_clearance_mm: number(params, "base_clearance_mm", 0.10, (0.05, 0.50))?,
        step_mm: number(params, "step_mm", 0.05, (0.02, 0.25))?,
        pin_diameter_mm: number(params, "pin_diameter_mm", 10.0, (4.0, 25.0))?,
        height_mm: number(params, "height_mm", 10.0, (4.0, 30.0))?,
    })
}

pub fn comb_steps(r: &CombRequest, x0: f64) -> Vec<Step> {
    let count = 5_usize;
    let pitch = r.pin_diameter_mm + 6.0;
    let len = count as f64 * pitch + 8.0;
    let wid = r.pin_diameter_mm + 12.0;
    let mut steps = vec![block_step(
        0,
        true,
        "Clearance Gauge Block",
        [x0, 0.0, 0.0],
        [x0 + len, wid, r.height_mm],
        "new",
    )];
    for i in 0..count {
        let cl = r.base_clearance_mm + (i as f64) * r.step_mm;
        let d = r.pin_diameter_mm + 2.0 * cl;
        let hx = x0 + 4.0 + pitch * (i as f64 + 0.5);
        steps.push(cylinder_step(
            0,
            false,
            "",
            [hx, wid * 0.5, -OVERRUN],
            d,
            r.height_mm + 2.0 * OVERRUN,
            "cut",
        ));
    }
    let px = x0 + len + 12.0 + r.pin_diameter_mm * 0.5;
    steps.push(cylinder_step(
        1,
        true,
        "Reference Test Peg",
        [px, wid * 0.5, 0.0],
        r.pin_diameter_mm + 5.0,
        4.0,
        "new",
    ));
    steps.push(cylinder_step(
        1,
        false,
        "",
        [px, wid * 0.5, 3.9],
        r.pin_diameter_mm,
        r.height_mm + 2.0,
        "join",
    ));
    steps
}

pub fn dialog_patches(entry: &str, values: &Value, saved_base_cl: Option<f64>) -> Value {
    match entry {
        "iso-fit-gauge" => {
            let Ok(r) = iso_fit_request(values) else {
                return json!({});
            };
            let lim = compute_fit_limits(&r);
            json!({
                "fit_class": {
                    "hint": format!(
                        "ISO 286-2 | Hole {:+.0}/{:+.0} µm | Shaft {:+.0}/{:+.0} µm | Clearance: {:.0}..{:.0} µm | Bore {:.3} mm / Pin {:.3} mm",
                        lim.hole_es_um,
                        lim.hole_ei_um,
                        lim.shaft_es_um,
                        lim.shaft_ei_um,
                        lim.min_clearance_um,
                        lim.max_clearance_um,
                        round(lim.hole_diameter_mm),
                        round(lim.pin_diameter_mm)
                    )
                }
            })
        }
        "stackup-check" => {
            let Ok(r) = stackup_request(values) else {
                return json!({});
            };
            let res = compute_stackup(&r);
            let status = if res.min_gap_wc_mm >= 0.0 {
                "NO INTERFERENCE"
            } else {
                "INTERFERENCE RISK"
            };
            json!({
                "target_gap_mm": {
                    "hint": format!(
                        "Worst-case gap: {:.2}..{:.2} mm (±{:.2}) | RSS ±{:.2} mm ({})",
                        res.min_gap_wc_mm,
                        res.max_gap_wc_mm,
                        res.worst_case_tol_mm,
                        res.rss_3sigma_tol_mm,
                        status
                    )
                }
            })
        }
        "print-clearance-comb" => {
            let mut patched = values.clone();
            if patched.get("base_clearance_mm").is_none()
                && let Some(c) = saved_base_cl
                && let Some(obj) = patched.as_object_mut()
            {
                obj.insert("base_clearance_mm".into(), json!(c));
            }
            let Ok(r) = comb_request(&patched) else {
                return json!({});
            };
            let max_cl = r.base_clearance_mm + 4.0 * r.step_mm;
            let mut out = json!({
                "base_clearance_mm": {
                    "hint": format!(
                        "5 slots: {:.2} mm to {:.2} mm radial clearance",
                        r.base_clearance_mm, max_cl
                    )
                }
            });
            if let Some(c) = saved_base_cl
                && (0.05..=0.50).contains(&c)
            {
                out["base_clearance_mm"]["default"] = json!(c);
            }
            out
        }
        _ => json!({}),
    }
}
