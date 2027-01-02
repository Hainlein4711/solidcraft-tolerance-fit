#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

#[allow(dead_code)]
mod common;
mod tolerance;

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ path: "wit", world: "command-dialog-plugin" });

    use craft::plugin::types::{FieldFailure, PluginError};
    use craft::plugin::{commands, forms, storage, user_storage};
    use exports::craft::plugin::dialog_provider;
    use exports::craft::plugin::entry::Guest;
    use serde_json::{Value, json};

    use crate::common::{self, MeasuredBody, PlanError, Step};
    use crate::tolerance;

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            let params: Value =
                serde_json::from_str(&params).map_err(|e| invalid("params", e.to_string()))?;
            common::object(&params).map_err(from_plan)?;
            let result = match entry.as_str() {
                "iso-fit-gauge" => run_iso_fit(&params),
                "stackup-check" => run_stackup(&params),
                "print-clearance-comb" => run_comb(&params),
                "edit-last" => run_edit_last(false),
                "replace-last" => run_edit_last(true),
                other => Err(invalid("entry", format!("unknown entry: {other}"))),
            };
            if result.is_ok() && !matches!(entry.as_str(), "edit-last" | "replace-last") {
                let _ = commands::run("view.fit", "{}");
                if !is_preview() {
                    let saved = json!({ "entry": entry, "params": params });
                    let _ = storage::put_blob(
                        "last_run.json",
                        saved.to_string().as_bytes(),
                        false,
                        false,
                    );
                    if let Some(cl) = params.get("base_clearance_mm").and_then(Value::as_f64) {
                        let _ = user_storage::set("base_clearance_mm", &json!(cl).to_string());
                    }
                }
            }
            result
        }
    }

    impl dialog_provider::Guest for Plugin {
        fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
            let parsed: Value =
                serde_json::from_str(&values).map_err(|e| invalid("values", e.to_string()))?;
            let saved_cl = user_storage::get("base_clearance_mm")
                .ok()
                .flatten()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v.as_f64());
            Ok(tolerance::dialog_patches(&entry, &parsed, saved_cl).to_string())
        }
    }

    fn is_preview() -> bool {
        commands::run("plugin.preview", "{}")
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("preview")?.as_bool())
            .unwrap_or(false)
    }

    /// Reopens the last dialog. With `replace` SolidCraft also takes back the step that made the
    /// part. It does so only while that step is the newest one, so later work is never lost.
    fn run_edit_last(replace: bool) -> Result<String, PluginError> {
        let Ok(bytes) = storage::get_blob(None, "last_run.json", 0, 1_048_576) else {
            return Err(invalid(
                "edit-last",
                "no previous tolerance analysis found in this design yet: run one first",
            ));
        };
        if bytes.is_empty() {
            return Err(invalid(
                "edit-last",
                "no previous tolerance analysis found in this design yet: run one first",
            ));
        }
        let text = String::from_utf8(bytes)
            .map_err(|e| invalid("edit-last", format!("invalid stored UTF-8: {e}")))?;
        let saved: Value = serde_json::from_str(&text)
            .map_err(|e| invalid("edit-last", format!("invalid stored JSON: {e}")))?;
        let entry = saved
            .get("entry")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid("edit-last", "stored run has no entry name"))?;
        let params = saved.get("params").cloned().unwrap_or_else(|| json!({}));
        if replace && is_preview() {
            return Ok(json!({"opened": false, "entry": entry}).to_string());
        }
        match forms::open(entry, &params.to_string()) {
            Ok(()) if replace => {
                commands::run("plugin.undo_own", "{}")?;
                Ok(json!({"opened": true, "replaces": true, "entry": entry, "params": params}).to_string())
            }
            Ok(()) => Ok(json!({"opened": true, "entry": entry, "params": params}).to_string()),
            Err(_) => Ok(json!({
                "opened": false,
                "entry": entry,
                "params": params,
                "note": "Run Edit Last Tolerance interactively in SolidCraft to reopen the pre-filled dialog."
            })
            .to_string()),
        }
    }

    fn run_steps(steps: &[Step], mut names: Vec<String>) -> Result<Vec<String>, PluginError> {
        let mut sketches: Vec<Value> = Vec::new();
        for step in steps {
            let mut call = step.params.clone();
            common::resolve_sketch_refs(&mut call, &sketches).map_err(from_plan)?;
            if !step.creates
                && let Some(target) = names.get(step.part)
            {
                call["targets"] = json!([target]);
            }
            let reply = commands::run(step.command, &call.to_string())?;
            if step.command == common::SKETCH_CREATE {
                let id = common::sketch_id(&parse(&reply)?)
                    .ok_or_else(|| invalid("reply", "sketch.create gave no sketch id"))?;
                sketches.push(id);
            }
            if step.creates
                && let Some(slot) = names.get_mut(step.part)
            {
                *slot = created(&reply, slot);
            }
        }
        Ok(names)
    }

    fn measure_bodies() -> Result<Vec<MeasuredBody>, PluginError> {
        let measure = parse(&commands::run("inspect.measure", "{}")?)?;
        Ok(common::measured_bodies(&measure))
    }

    fn first(names: &[String]) -> &str {
        names.first().map(String::as_str).unwrap_or_default()
    }

    fn run_iso_fit(params: &Value) -> Result<String, PluginError> {
        let r = tolerance::iso_fit_request(params).map_err(from_plan)?;
        let bodies = measure_bodies()?;
        let x = common::origin_x(&bodies);
        let (steps, lim) = tolerance::iso_fit_steps(&r, x);
        let init = if r.include_pin {
            vec!["ISO Fit Gauge".into(), "Fit Test Pin".into()]
        } else {
            vec!["ISO Fit Gauge".into()]
        };
        let names = run_steps(&steps, init)?;
        Ok(json!({
            "bodies": names,
            "fit_class": r.fit_class,
            "hole_es_um": lim.hole_es_um,
            "hole_ei_um": lim.hole_ei_um,
            "shaft_es_um": lim.shaft_es_um,
            "shaft_ei_um": lim.shaft_ei_um,
            "min_clearance_um": common::round(lim.min_clearance_um),
            "max_clearance_um": common::round(lim.max_clearance_um),
            "print_orientation": "flat_z_up",
            "next_step": "Print flat on the build plate (Z-up) and verify fit with the mating pin; adjust horizontal expansion if needed."
        })
        .to_string())
    }

    fn run_stackup(params: &Value) -> Result<String, PluginError> {
        let r = tolerance::stackup_request(params).map_err(from_plan)?;
        let res = tolerance::compute_stackup(&r);
        let bodies = measure_bodies()?;
        let x = common::origin_x(&bodies);
        let names = run_steps(&tolerance::stackup_steps(&r, x), vec!["Tolerance Stack Bar".into()])?;
        Ok(json!({
            "body": first(&names),
            "nominal_total_mm": common::round(res.nominal_total_mm),
            "worst_case_tol_mm": common::round(res.worst_case_tol_mm),
            "rss_3sigma_tol_mm": common::round(res.rss_3sigma_tol_mm),
            "min_gap_wc_mm": common::round(res.min_gap_wc_mm),
            "max_gap_wc_mm": common::round(res.max_gap_wc_mm),
        })
        .to_string())
    }

    fn run_comb(params: &Value) -> Result<String, PluginError> {
        let r = tolerance::comb_request(params).map_err(from_plan)?;
        let bodies = measure_bodies()?;
        let x = common::origin_x(&bodies);
        let names = run_steps(
            &tolerance::comb_steps(&r, x),
            vec!["Clearance Gauge Block".into(), "Reference Test Peg".into()],
        )?;
        Ok(json!({
            "bodies": names,
            "base_clearance_mm": r.base_clearance_mm,
            "step_mm": r.step_mm,
        })
        .to_string())
    }

    fn parse(reply: &str) -> Result<Value, PluginError> {
        serde_json::from_str(reply).map_err(|e| invalid("reply", e.to_string()))
    }

    fn created(reply: &str, default: &str) -> String {
        parse(reply)
            .ok()
            .and_then(|v| {
                v.get("created_bodies")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(Value::as_str)
                    .map(String::from)
            })
            .unwrap_or_else(|| default.to_string())
    }

    fn invalid(field: &str, reason: impl Into<String>) -> PluginError {
        PluginError::InvalidInput(FieldFailure {
            field: field.into(),
            reason: reason.into(),
        })
    }

    fn from_plan(err: PlanError) -> PluginError {
        match err {
            PlanError::Field { field, reason } => PluginError::InvalidInput(FieldFailure {
                field: field.into(),
                reason,
            }),
        }
    }

    export!(Plugin);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::tolerance;

    #[test]
    fn iso_fit_sliding_has_positive_clearance() {
        let r = tolerance::iso_fit_request(&json!({
            "nominal_mm": 12.0,
            "fit_class": "H7/g6-sliding"
        }))
        .unwrap();
        let lim = tolerance::compute_fit_limits(&r);
        assert!(lim.min_clearance_um > 0.0);
        assert!(lim.max_clearance_um > lim.min_clearance_um);
    }

    #[test]
    fn iso_fit_press_has_negative_min_clearance() {
        let r = tolerance::iso_fit_request(&json!({
            "nominal_mm": 20.0,
            "fit_class": "H7/p6-press"
        }))
        .unwrap();
        let lim = tolerance::compute_fit_limits(&r);
        assert!(lim.min_clearance_um < 0.0);
    }

    #[test]
    fn iso_fit_builds_gauge_and_pin_steps() {
        let r = tolerance::iso_fit_request(&json!({ "include_pin": true })).unwrap();
        let (steps, _) = tolerance::iso_fit_steps(&r, 0.0);
        assert_eq!(steps.len(), 4);
    }

    #[test]
    fn stackup_computes_worst_case_and_rss() {
        let r = tolerance::stackup_request(&json!({
            "dim1_mm": 40.0, "tol1_mm": 0.3,
            "dim2_mm": 35.0, "tol2_mm": 0.4,
            "dim3_mm": 25.0, "tol3_mm": 0.0,
            "target_gap_mm": 101.0
        }))
        .unwrap_err();
        assert!(matches!(r, crate::common::PlanError::Field { field: "tol3_mm", .. }));

        let valid = tolerance::stackup_request(&json!({
            "dim1_mm": 40.0, "tol1_mm": 0.3,
            "dim2_mm": 35.0, "tol2_mm": 0.4,
            "dim3_mm": 25.0, "tol3_mm": 0.05,
            "target_gap_mm": 101.0
        }))
        .unwrap();
        let res = tolerance::compute_stackup(&valid);
        assert!((res.nominal_total_mm - 100.0).abs() < 1e-6);
        assert!((res.worst_case_tol_mm - 0.75).abs() < 1e-6);
        assert!(res.rss_3sigma_tol_mm < res.worst_case_tol_mm);
    }

    #[test]
    fn stackup_builds_three_stepped_blocks() {
        let r = tolerance::stackup_request(&json!({})).unwrap();
        assert_eq!(tolerance::stackup_steps(&r, 0.0).len(), 3);
    }

    #[test]
    fn comb_builds_five_clearance_holes_and_peg() {
        let r = tolerance::comb_request(&json!({})).unwrap();
        // 1 block + 5 hole cuts + 2 peg steps = 8
        assert_eq!(tolerance::comb_steps(&r, 0.0).len(), 8);
    }

    #[test]
    fn dialog_hook_returns_iso_fit_and_stackup_hints() {
        let p1 = tolerance::dialog_patches("iso-fit-gauge", &json!({}), None);
        assert!(p1["fit_class"]["hint"].as_str().unwrap().contains("µm"));
        let p2 = tolerance::dialog_patches("stackup-check", &json!({}), None);
        assert!(p2["target_gap_mm"]["hint"].as_str().unwrap().contains("RSS"));
    }

    #[test]
    fn dialog_hook_restores_saved_base_clearance() {
        let p = tolerance::dialog_patches("print-clearance-comb", &json!({}), Some(0.15));
        assert_eq!(p["base_clearance_mm"]["default"], 0.15);
    }

    #[test]
    fn iso286_exact_12mm_h7_g6_band() {
        let r = tolerance::iso_fit_request(&json!({
            "nominal_mm": 12.0,
            "fit_class": "H7/g6-sliding"
        }))
        .unwrap();
        let lim = tolerance::compute_fit_limits(&r);
        assert_eq!(lim.hole_es_um, 18.0);
        assert_eq!(lim.hole_ei_um, 0.0);
        assert_eq!(lim.shaft_es_um, -6.0);
        assert_eq!(lim.shaft_ei_um, -17.0);
        assert_eq!(lim.min_clearance_um, 6.0);
        assert_eq!(lim.max_clearance_um, 35.0);
    }

    #[test]
    fn iso286_exact_25mm_h7_p6_and_40mm_h8_f7_and_5mm_65mm_bands() {
        let r25 = tolerance::iso_fit_request(&json!({
            "nominal_mm": 25.0,
            "fit_class": "H7/p6-press"
        }))
        .unwrap();
        let l25 = tolerance::compute_fit_limits(&r25);
        assert_eq!(l25.min_clearance_um, -35.0);
        assert_eq!(l25.max_clearance_um, -1.0);

        let r40 = tolerance::iso_fit_request(&json!({
            "nominal_mm": 40.0,
            "fit_class": "H8/f7-running"
        }))
        .unwrap();
        let l40 = tolerance::compute_fit_limits(&r40);
        assert_eq!(l40.hole_es_um, 39.0);
        assert_eq!(l40.shaft_es_um, -25.0);
        assert_eq!(l40.min_clearance_um, 25.0);
        assert_eq!(l40.max_clearance_um, 89.0);

        let r5 = tolerance::iso_fit_request(&json!({
            "nominal_mm": 5.0,
            "fit_class": "H7/h6-locational"
        }))
        .unwrap();
        let l5 = tolerance::compute_fit_limits(&r5);
        assert_eq!(l5.hole_es_um, 12.0);
        assert_eq!(l5.shaft_ei_um, -8.0);

        let r65 = tolerance::iso_fit_request(&json!({
            "nominal_mm": 65.0,
            "fit_class": "H7/k6-transition"
        }))
        .unwrap();
        let l65 = tolerance::compute_fit_limits(&r65);
        assert_eq!(l65.hole_es_um, 30.0);
        assert_eq!(l65.shaft_es_um, 21.0);
        assert_eq!(l65.shaft_ei_um, 2.0);
    }
}
