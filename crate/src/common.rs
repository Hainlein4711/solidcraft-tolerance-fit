use serde_json::{Value, json};

pub const OVERRUN: f64 = 0.5;
pub const SKETCH_CREATE: &str = "sketch.create";
pub const SKETCH_REF: &str = "$sketch";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    Field { field: &'static str, reason: String },
}

pub fn field(field: &'static str, reason: impl Into<String>) -> PlanError {
    PlanError::Field {
        field,
        reason: reason.into(),
    }
}

pub fn round(v: f64) -> f64 {
    let r = (v * 1e9).round() / 1e9;
    if r == 0.0 { 0.0 } else { r }
}

pub fn object(params: &Value) -> Result<(), PlanError> {
    if params.is_object() {
        Ok(())
    } else {
        Err(field("params", "must be an object"))
    }
}

pub fn number(
    params: &Value,
    key: &'static str,
    default: f64,
    range: (f64, f64),
) -> Result<f64, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            let n = v.as_f64().ok_or_else(|| field(key, "must be a number"))?;
            if n.is_finite() && n >= range.0 && n <= range.1 {
                Ok(n)
            } else {
                Err(field(
                    key,
                    format!("must be between {} and {}", range.0, range.1),
                ))
            }
        }
    }
}

pub fn integer(
    params: &Value,
    key: &'static str,
    default: u32,
    range: (u32, u32),
) -> Result<u32, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            let n = v
                .as_f64()
                .filter(|n| n.is_finite() && n.fract() == 0.0)
                .ok_or_else(|| field(key, "must be a whole number"))?;
            if n >= f64::from(range.0) && n <= f64::from(range.1) {
                Ok(n as u32)
            } else {
                Err(field(
                    key,
                    format!("must be between {} and {}", range.0, range.1),
                ))
            }
        }
    }
}

pub fn boolean(params: &Value, key: &'static str, default: bool) -> Result<bool, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| field(key, "must be true or false")),
    }
}

pub fn choice(
    params: &Value,
    key: &'static str,
    default: &str,
    allowed: &[&str],
) -> Result<String, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default.to_string()),
        Some(v) => {
            let s = v.as_str().ok_or_else(|| field(key, "must be a string"))?;
            if allowed.contains(&s) {
                Ok(s.to_string())
            } else {
                Err(field(
                    key,
                    format!("must be one of: {}", allowed.join(", ")),
                ))
            }
        }
    }
}

pub fn selection_bodies(params: &Value, key: &'static str) -> Result<Vec<String>, PlanError> {
    let arr = params
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| field(key, "select at least one body"))?;
    let mut names = Vec::new();
    for item in arr {
        if let Some(s) = item.as_str() {
            if !s.is_empty() {
                names.push(s.to_string());
            }
        } else if let Some(obj) = item.as_object()
            && let Some(s) = obj.get("name").and_then(Value::as_str)
            && !s.is_empty()
        {
            names.push(s.to_string());
        }
    }
    if names.is_empty() {
        return Err(field(key, "select at least one body"));
    }
    Ok(names)
}

#[derive(Debug, Clone)]
pub struct MeasuredBody {
    pub name: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub com: [f64; 3],
    pub volume_mm3: f64,
    pub area_mm2: f64,
}

pub fn measured_bodies(measure: &Value) -> Vec<MeasuredBody> {
    let Some(arr) = measure.get("bodies").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for b in arr {
        let Some(name) = b.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(min_a) = b.get("bbox").and_then(|x| x.get("min")).and_then(Value::as_array) else {
            continue;
        };
        let Some(max_a) = b.get("bbox").and_then(|x| x.get("max")).and_then(Value::as_array) else {
            continue;
        };
        if min_a.len() < 3 || max_a.len() < 3 {
            continue;
        }
        let (Some(x0), Some(y0), Some(z0)) = (min_a[0].as_f64(), min_a[1].as_f64(), min_a[2].as_f64()) else {
            continue;
        };
        let (Some(x1), Some(y1), Some(z1)) = (max_a[0].as_f64(), max_a[1].as_f64(), max_a[2].as_f64()) else {
            continue;
        };
        let com_a = b.get("center_of_mass").and_then(Value::as_array);
        let com = if let Some(ca) = com_a
            && ca.len() >= 3
        {
            [
                ca[0].as_f64().unwrap_or((x0 + x1) * 0.5),
                ca[1].as_f64().unwrap_or((y0 + y1) * 0.5),
                ca[2].as_f64().unwrap_or((z0 + z1) * 0.5),
            ]
        } else {
            [(x0 + x1) * 0.5, (y0 + y1) * 0.5, (z0 + z1) * 0.5]
        };
        let volume_mm3 = b.get("volume_mm3").and_then(Value::as_f64).unwrap_or(0.0);
        let area_mm2 = b.get("area_mm2").and_then(Value::as_f64).unwrap_or(0.0);
        out.push(MeasuredBody {
            name: name.to_string(),
            min: [x0, y0, z0],
            max: [x1, y1, z1],
            com,
            volume_mm3,
            area_mm2,
        });
    }
    out
}

pub fn origin_x(bodies: &[MeasuredBody]) -> f64 {
    round(
        bodies
            .iter()
            .map(|b| b.max[0])
            .reduce(f64::max)
            .map(|x| x + 20.0)
            .unwrap_or(0.0),
    )
}

pub fn sketch_id(reply: &Value) -> Option<Value> {
    reply
        .get("sketch")
        .or_else(|| reply.get("id"))
        .or_else(|| reply.get("name"))
        .cloned()
}

pub fn resolve_sketch_refs(val: &mut Value, sketches: &[Value]) -> Result<(), PlanError> {
    match val {
        Value::String(s) if s == SKETCH_REF => {
            *val = sketches
                .last()
                .cloned()
                .ok_or_else(|| field("sketch", "no open sketch"))?;
        }
        Value::String(s) if s.starts_with("$sketch:") => {
            let idx: usize = s[8..]
                .parse()
                .map_err(|_| field("sketch", "invalid sketch index"))?;
            *val = sketches
                .get(idx)
                .cloned()
                .ok_or_else(|| field("sketch", format!("missing sketch #{idx}")))?;
        }
        Value::Array(arr) => {
            for item in arr {
                resolve_sketch_refs(item, sketches)?;
            }
        }
        Value::Object(map) => {
            for (_, v) in map.iter_mut() {
                resolve_sketch_refs(v, sketches)?;
            }
        }
        _ => {}
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub command: &'static str,
    pub params: Value,
    pub part: usize,
    pub creates: bool,
}

pub const NO_BODY: usize = usize::MAX;

pub fn block_step(
    part: usize,
    creates: bool,
    name: &str,
    min: [f64; 3],
    max: [f64; 3],
    op: &str,
) -> Step {
    let mut params = json!({
        "length": round(max[0] - min[0]),
        "width": round(max[1] - min[1]),
        "height": round(max[2] - min[2]),
        "corner": min.map(round),
    });
    if creates {
        params["body_name"] = json!(name);
    } else {
        params["operation"] = json!(op);
    }
    Step {
        command: "solid.box",
        params,
        part,
        creates,
    }
}

pub fn cylinder_step(
    part: usize,
    creates: bool,
    name: &str,
    base: [f64; 3],
    diameter: f64,
    height: f64,
    op: &str,
) -> Step {
    let mut params = json!({
        "base": base.map(round),
        "diameter": round(diameter),
        "height": round(height),
    });
    if creates {
        params["body_name"] = json!(name);
    } else {
        params["operation"] = json!(op);
    }
    Step {
        command: "solid.cylinder",
        params,
        part,
        creates,
    }
}
