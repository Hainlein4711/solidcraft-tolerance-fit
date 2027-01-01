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

pub fn compute_fit_limits(r: &IsoFitRequest) -> FitLimits {
    // Standard IT7 / IT6 band scaling with diameter (ISO 286 approximation + FDM presets)
    let it6 = 6.0 + 0.45 * r.nominal_mm.powf(0.45);
    let it7 = it6 * 1.6;
    let (shaft_es, shaft_ei) = match r.fit_class.as_str() {
        "H7/g6-sliding" => (-6.0, -6.0 - it6),
        "H7/h6-locational" => (0.0, -it6),
        "H7/k6-transition" => (1.5 + it6, 1.5),
        "H7/p6-press" => (18.0 + it6, 18.0),
        "fdm-loose" => (-250.0, -350.0),
        "fdm-snug" => (-100.0, -200.0),
        _ => (50.0, -50.0), // fdm-press
    };
    let min_clearance_um = 0.0 - shaft_es;
    let max_clearance_um = it7 - shaft_ei;
    let mid_clearance_mm = ((min_clearance_um + max_clearance_um) * 0.5) / 1000.0;
    let hole_diameter_mm = r.nominal_mm;
    let pin_diameter_mm = (r.nominal_mm - mid_clearance_mm).max(1.0);
    FitLimits {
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
                        "Clearance: {:.0}..{:.0} µm | Hole: {:.3} mm | Pin: {:.3} mm",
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
