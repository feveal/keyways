pub mod din6885;
pub mod splines;

use din6885::{hub_keyway_profile, lookup_din6885};
use serde_json::{json, Value};
use splines::{lookup_iso14, RectangularSpline, TriangularSpline};

#[derive(Debug)]
pub enum Failure {
    Input(&'static str, String),
    Command(String, String),
    Cancelled,
}

pub trait Host {
    fn run(&mut self, command: &str, args: Value) -> Result<Value, Failure>;
    fn progress(&mut self, fraction: f32, message: &str);
    fn cancelled(&mut self) -> bool;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    HubKeyway,
    ShaftKeyway,
    SplineTriShaft,
    SplineTriHub,
    SplineRectShaft,
    SplineRectHub,
}

impl Kind {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "hub" => Some(Kind::HubKeyway),
            "shaft" => Some(Kind::ShaftKeyway),
            "spline_tri_shaft" => Some(Kind::SplineTriShaft),
            "spline_tri_hub" => Some(Kind::SplineTriHub),
            "spline_rect_shaft" => Some(Kind::SplineRectShaft),
            "spline_rect_hub" => Some(Kind::SplineRectHub),
            _ => None,
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            Kind::HubKeyway => "hub",
            Kind::ShaftKeyway => "shaft",
            Kind::SplineTriShaft => "spline_tri_shaft",
            Kind::SplineTriHub => "spline_tri_hub",
            Kind::SplineRectShaft => "spline_rect_shaft",
            Kind::SplineRectHub => "spline_rect_hub",
        }
    }
}

fn num(params: &Value, key: &'static str, default: f64) -> Result<f64, Failure> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| Failure::Input(key, "Debe ser un número válido".into())),
    }
}

fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6 + 0.0
}

/// Codifica los parámetros en el nombre de la operación para recuperarlos al editar.
fn encode_tag(
    kind: Kind,
    d: f64,
    len: f64,
    off: f64,
    cl: f64,
    ang: f64,
    plane: &str,
    teeth: u32,
    minor: f64,
    width: f64,
    t_ang: f64,
    suffix: &str,
) -> String {
    format!(
        "KW|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        kind.as_str(),
        round(d),
        round(len),
        round(off),
        round(cl),
        round(ang),
        plane,
        teeth,
        round(minor),
        round(width),
        round(t_ang),
        suffix
    )
}

/// Decodifica una etiqueta `KW|...` guardada en la línea de tiempo.
#[allow(clippy::type_complexity)]
fn decode_tag(name: &str) -> Option<(Kind, f64, f64, f64, f64, f64, String, u32, f64, f64, f64)> {
    let p: Vec<&str> = name.split('|').collect();
    if p.len() < 12 || p[0] != "KW" {
        return None;
    }
    Some((
        Kind::from_str(p[1])?,
        p[2].parse().ok()?,
        p[3].parse().ok()?,
        p[4].parse().ok()?,
        p[5].parse().ok()?,
        p[6].parse().ok()?,
        p[7].to_string(),
        p[8].parse().ok()?,
        p[9].parse().ok()?,
        p[10].parse().ok()?,
        p[11].parse().ok()?,
    ))
}

/// Deduce el plano perpendicular al eje del cilindro comparando las dimensiones de su bbox.
fn detect_cylinder_plane(min: [f64; 3], max: [f64; 3]) -> &'static str {
    let dx = (max[0] - min[0]).abs();
    let dy = (max[1] - min[1]).abs();
    let dz = (max[2] - min[2]).abs();

    let diff_xy = (dx - dy).abs();
    let diff_xz = (dx - dz).abs();
    let diff_yz = (dy - dz).abs();

    if diff_yz < diff_xy && diff_yz < diff_xz {
        "YZ"
    } else if diff_xz < diff_xy && diff_xz < diff_yz {
        "XZ"
    } else {
        "XY"
    }
}

pub fn run_entry(host: &mut dyn Host, params: &Value) -> Result<Value, Failure> {
    let mode = params
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("create");
    let doc = host.run(
        "document.inspect",
        json!({"measure": true, "bodies": true, "timeline": true}),
    )?;

    let plane_param = params
        .get("plane")
        .and_then(Value::as_str)
        .unwrap_or("auto");
    if !matches!(plane_param, "auto" | "XY" | "XZ" | "YZ") {
        return Err(Failure::Input(
            "plane",
            "El plano debe ser auto, XY, XZ o YZ".into(),
        ));
    }

    // 1. Leemos la selección ANTES de borrar nada en timeline (porque timeline.delete limpia la selección)
    let sel_arr = doc["selection"].as_array();
    let first_sel = sel_arr.and_then(|a| a.first());
    let selected_body_name = first_sel
        .and_then(|s| s["body"].as_str().map(String::from))
        .or_else(|| {
            doc["bodies"]
                .as_array()
                .and_then(|bs| bs.first())
                .and_then(|b| b["name"].as_str().map(String::from))
        });
    let selected_point = first_sel.and_then(|s| s["point"].as_array()).map(|pt| {
        [
            pt[0].as_f64().unwrap_or(0.0),
            pt[1].as_f64().unwrap_or(0.0),
            pt[2].as_f64().unwrap_or(0.0),
        ]
    });

    // Extraemos geometría del cuerpo seleccionado (centro, bbox, plano automático y diámetro clicado)
    let mut auto_plane = "XY".to_string();
    let mut auto_diameter: Option<f64> = None;
    let mut auto_kind: Option<Kind> = None;
    let mut center_3d = [0.0, 0.0, 0.0];
    let mut axial_start = 0.0;

    if let Some(ref b_name) = selected_body_name {
        if let Some(body) = doc["bodies"]
            .as_array()
            .and_then(|bs| bs.iter().find(|b| b["name"] == *b_name))
        {
            if let (Some(com), Some(bmin), Some(bmax)) = (
                body["center_of_mass"].as_array(),
                body["bbox"]["min"].as_array(),
                body["bbox"]["max"].as_array(),
            ) {
                let c = [
                    com[0].as_f64().unwrap_or(0.0),
                    com[1].as_f64().unwrap_or(0.0),
                    com[2].as_f64().unwrap_or(0.0),
                ];
                let min = [
                    bmin[0].as_f64().unwrap_or(0.0),
                    bmin[1].as_f64().unwrap_or(0.0),
                    bmin[2].as_f64().unwrap_or(0.0),
                ];
                let max = [
                    bmax[0].as_f64().unwrap_or(0.0),
                    bmax[1].as_f64().unwrap_or(0.0),
                    bmax[2].as_f64().unwrap_or(0.0),
                ];
                center_3d = c;

                let detected = detect_cylinder_plane(min, max);
                auto_plane = if plane_param == "auto" {
                    detected.to_string()
                } else {
                    plane_param.to_string()
                };

                axial_start = match auto_plane.as_str() {
                    "XZ" => min[1],
                    "YZ" => min[0],
                    _ => min[2],
                };

                if let Some(p) = selected_point {
                    let (r, outer_r) = match auto_plane.as_str() {
                        "XZ" => ((p[0] - c[0]).hypot(p[2] - c[2]), (max[0] - min[0]) / 2.0),
                        "YZ" => ((p[1] - c[1]).hypot(p[2] - c[2]), (max[1] - min[1]) / 2.0),
                        _ => ((p[0] - c[0]).hypot(p[1] - c[1]), (max[0] - min[0]) / 2.0),
                    };

                    let d_raw = (2.0 * r * 20.0).round() / 20.0;
                    if d_raw > 4.0 && d_raw <= 500.0 {
                        auto_diameter = Some(d_raw);
                        auto_kind = Some(if r < outer_r - 0.5 {
                            Kind::HubKeyway
                        } else {
                            Kind::ShaftKeyway
                        });
                    }
                }
            }
        }
    }

    // 2. Si estamos en modo edición, localizamos el grupo KW|... (por selección en panel, cara 3D o último)
    let mut prev_state = None;
    if mode == "edit" {
        if let Some(tl) = doc["timeline"].as_array() {
            let mut candidates: Vec<(
                String,
                (Kind, f64, f64, f64, f64, f64, String, u32, f64, f64, f64),
            )> = Vec::new();
            for item in tl {
                if let Some(n) = item["name"].as_str() {
                    if let Some(data) = decode_tag(n) {
                        let prefix: String = n.split('|').take(12).collect::<Vec<_>>().join("|");
                        if !candidates.iter().any(|(p, _)| p == &prefix) {
                            candidates.push((prefix, data));
                        }
                    }
                }
            }

            let chosen_from_timeline = sel_arr.and_then(|arr| {
                arr.iter().find_map(|s| {
                    if let Some(n) = s["name"].as_str() {
                        if decode_tag(n).is_some() {
                            let prefix: String =
                                n.split('|').take(12).collect::<Vec<_>>().join("|");
                            return candidates.iter().find(|(p, _)| p == &prefix).cloned();
                        }
                    }
                    if let Some(sel_id) = s["id"].as_i64() {
                        if let Some(tl_item) =
                            tl.iter().find(|item| item["id"].as_i64() == Some(sel_id))
                        {
                            if let Some(n) = tl_item["name"].as_str() {
                                if decode_tag(n).is_some() {
                                    let prefix: String =
                                        n.split('|').take(12).collect::<Vec<_>>().join("|");
                                    return candidates.iter().find(|(p, _)| p == &prefix).cloned();
                                }
                            }
                        }
                    }
                    None
                })
            });

            // Filtramos candidatos que coincidan con el plano del cuerpo seleccionado (útil en conjuntos sinfín-corona)
            let plane_filtered: Vec<_> = candidates
                .iter()
                .filter(|(_, data)| data.6 == auto_plane)
                .cloned()
                .collect();
            let pool = if !plane_filtered.is_empty() {
                &plane_filtered
            } else {
                &candidates
            };

            let chosen = if chosen_from_timeline.is_some() {
                chosen_from_timeline
            } else if let Some(p) = selected_point {
                pool.iter()
                    .min_by(|(_, a), (_, b)| {
                        let score = |data: &(
                            Kind,
                            f64,
                            f64,
                            f64,
                            f64,
                            f64,
                            String,
                            u32,
                            f64,
                            f64,
                            f64,
                        )|
                         -> f64 {
                            let (k_item, _, len, off, _, ang, ref pl, _, _, _, _) = *data;
                            let (ax_click, ang_click) = match pl.as_str() {
                                "XZ" => (
                                    p[1],
                                    (-p[2] + center_3d[2])
                                        .atan2(p[0] - center_3d[0])
                                        .to_degrees(),
                                ),
                                "YZ" => (
                                    p[0],
                                    (p[2] - center_3d[2])
                                        .atan2(p[1] - center_3d[1])
                                        .to_degrees(),
                                ),
                                _ => (
                                    p[2],
                                    (p[1] - center_3d[1])
                                        .atan2(p[0] - center_3d[0])
                                        .to_degrees(),
                                ),
                            };
                            let z0 = axial_start + off;
                            let z1 = z0 + len;
                            let z_dist = if ax_click < z0 {
                                z0 - ax_click
                            } else if ax_click > z1 {
                                ax_click - z1
                            } else {
                                0.0
                            };
                            let base_offset = if k_item == Kind::ShaftKeyway {
                                0.0
                            } else {
                                90.0
                            };
                            let target_ang = (ang + base_offset).rem_euclid(360.0);
                            let mut d_ang = (ang_click.rem_euclid(360.0) - target_ang).abs();
                            if d_ang > 180.0 {
                                d_ang = 360.0 - d_ang;
                            }
                            z_dist * 20.0 + d_ang
                        };
                        score(a)
                            .partial_cmp(&score(b))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .cloned()
            } else {
                pool.last().cloned()
            };

            if let Some((prefix, data)) = chosen {
                let features_to_del: Vec<String> = tl
                    .iter()
                    .rev()
                    .filter_map(|item| item["name"].as_str())
                    .filter(|n| n.starts_with(&prefix))
                    .map(String::from)
                    .collect();

                if !features_to_del.is_empty() {
                    host.run("timeline.delete", json!({"features": features_to_del}))?;
                }
                prev_state = Some(data);
            } else {
                return Err(Failure::Input(
                    "mode",
                    "No se encontró ningún chavetero o palier creado por este complemento para editar".into(),
                ));
            }
        }
    }

    // 3. Si estamos en modo "create" y el documento está vacío, creamos eje de demostración
    let is_empty_doc = doc["bodies"].as_array().is_none_or(|bs| bs.is_empty());
    let mut plane = auto_plane;
    let mut target_body = selected_body_name;

    if mode == "create" && is_empty_doc {
        host.progress(0.1, "Creando eje base de demostración (Ø20 mm)");
        host.run(
            "sketch.create",
            json!({"plane": plane, "name": "DemoShaftSketch"}),
        )?;
        host.run(
            "sketch.circle.center",
            json!({"center": [0.0, 0.0], "radius": 10.0}),
        )?;
        host.run("sketch.finish", json!({}))?;
        host.run(
            "solid.extrude",
            json!({
                "sketch": "DemoShaftSketch",
                "distance": 30.0,
                "operation": "new"
            }),
        )?;
        let post_demo = host.run(
            "document.inspect",
            json!({"measure": false, "bodies": "names"}),
        )?;
        target_body = post_demo["bodies"]
            .as_array()
            .and_then(|bs| bs.first())
            .and_then(|b| b.as_str().or_else(|| b["name"].as_str()))
            .map(String::from);
    }

    // 4. Combinamos parámetros previos (si editamos) con los nuevos del diálogo
    let diam_in = num(params, "diameter", 0.0)?;
    let len_in = num(params, "length", 15.0)?;
    let off_in = num(params, "offset", 0.0)?;
    let cl_in = num(params, "clearance", 0.0)?;
    let ang_in = num(params, "angle", 0.0)?;

    let (
        kind,
        diameter,
        length,
        offset,
        clearance,
        angle,
        teeth_in,
        minor_in,
        width_in,
        tooth_angle,
    ) = if let Some((p_kind, p_d, p_len, p_off, p_cl, p_ang, p_plane, p_z, p_min, p_w, p_ta)) =
        prev_state
    {
        if plane_param == "auto" {
            plane = p_plane;
        }
        // Si en edición el usuario dejó diámetro = 0 pero seleccionó directamente la cara cilíndrica
        // del agujero/eje (no una cara plana del chavetero), adoptamos ese nuevo diámetro
        let edited_d = if diam_in > 0.0 {
            diam_in
        } else if let (Some(ad), Some(ak)) = (auto_diameter, auto_kind) {
            if ak == p_kind && (ad - p_d).abs() > 0.05 {
                ad
            } else {
                p_d
            }
        } else {
            p_d
        };
        (
            p_kind,
            edited_d,
            if len_in > 0.0 { len_in } else { p_len },
            if off_in >= 0.0 { off_in } else { p_off },
            if cl_in > 0.0 { cl_in } else { p_cl },
            if ang_in != 0.0 { ang_in } else { p_ang },
            p_z,
            p_min,
            p_w,
            p_ta,
        )
    } else {
        if off_in < 0.0 {
            return Err(Failure::Input(
                "offset",
                "La distancia desde el extremo no puede ser negativa".into(),
            ));
        }
        let d = if diam_in > 0.0 {
            diam_in
        } else if let Some(ad) = auto_diameter {
            ad
        } else if is_empty_doc {
            20.0
        } else {
            return Err(Failure::Input(
                "diameter",
                "Selecciona una cara cilíndrica o introduce un diámetro > 6 mm".into(),
            ));
        };
        let ty_str = params.get("type").and_then(Value::as_str).unwrap_or("auto");
        let k = match ty_str {
            "auto" => auto_kind.unwrap_or(if is_empty_doc {
                Kind::ShaftKeyway
            } else {
                Kind::HubKeyway
            }),
            other => Kind::from_str(other)
                .ok_or_else(|| Failure::Input("type", format!("Tipo desconocido: {other}")))?,
        };
        if len_in <= 0.0 {
            return Err(Failure::Input(
                "length",
                "La longitud debe ser mayor que 0".into(),
            ));
        }
        (
            k,
            d,
            len_in,
            off_in,
            cl_in,
            ang_in,
            params.get("teeth").and_then(Value::as_u64).unwrap_or(0) as u32,
            num(params, "minor_diameter", 0.0)?,
            num(params, "spline_width", 0.0)?,
            num(params, "tooth_angle", 60.0)?,
        )
    };

    let (depth_val, end_shape) = match kind {
        Kind::HubKeyway => {
            let spec = lookup_din6885(diameter).map_err(|(f, r)| Failure::Input(f, r))?;
            let sk_name = encode_tag(
                kind, diameter, length, offset, clearance, angle, &plane, 0, 0.0, 0.0, 0.0, "sk",
            );
            let ext_name = encode_tag(
                kind, diameter, length, offset, clearance, angle, &plane, 0, 0.0, 0.0, 0.0, "ext",
            );
            let mut pts = hub_keyway_profile(diameter, &spec, clearance, angle);
            let (cx, cy) = match plane.as_str() {
                "XZ" => (center_3d[0], -center_3d[2]),
                "YZ" => (center_3d[1], center_3d[2]),
                _ => (center_3d[0], center_3d[1]),
            };
            for p in &mut pts {
                p[0] += cx;
                p[1] += cy;
            }
            host.progress(0.2, "Creando boceto de chavetero en agujero");
            let mut sk_args = json!({"plane": plane, "name": sk_name});
            let total_offset = axial_start + offset;
            if total_offset != 0.0 {
                sk_args["offset"] = json!(round(total_offset));
            }
            host.run("sketch.create", sk_args)?;
            let json_pts: Vec<Value> = pts
                .iter()
                .map(|p| json!([round(p[0]), round(p[1])]))
                .collect();
            host.run("sketch.line", json!({"points": json_pts, "closed": true}))?;
            host.run("sketch.finish", json!({}))?;
            if host.cancelled() {
                return Err(Failure::Cancelled);
            }
            host.progress(0.6, "Cortando chavetero en agujero");
            let mut ext_args = json!({"sketch": sk_name, "distance": round(length), "operation": "cut", "name": ext_name});
            if let Some(target) = &target_body {
                ext_args["targets"] = json!([target]);
            }
            host.run("solid.extrude", ext_args)?;
            (spec.hub_depth, "Pasante / brocha".to_string())
        }
        Kind::ShaftKeyway => {
            let spec = lookup_din6885(diameter).map_err(|(f, r)| Failure::Input(f, r))?;
            let shape = if offset <= 1e-6 {
                "Forma C (abierto en extremo)"
            } else {
                "Forma A (redondeado ambos extremos)"
            };
            let sk_name = encode_tag(
                kind, diameter, length, offset, clearance, angle, &plane, 0, 0.0, 0.0, 0.0, "sk",
            );
            let ext_name = encode_tag(
                kind, diameter, length, offset, clearance, angle, &plane, 0, 0.0, 0.0, 0.0, "ext",
            );
            let fil_name = encode_tag(
                kind, diameter, length, offset, clearance, angle, &plane, 0, 0.0, 0.0, 0.0, "fil",
            );
            let (u, v, w, c_ax) = match plane.as_str() {
                "XZ" => (
                    [1.0, 0.0, 0.0],
                    [0.0, 0.0, -1.0],
                    [0.0, 1.0, 0.0],
                    [center_3d[0], 0.0, center_3d[2]],
                ),
                "YZ" => (
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 1.0],
                    [1.0, 0.0, 0.0],
                    [0.0, center_3d[1], center_3d[2]],
                ),
                _ => (
                    [1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 1.0],
                    [center_3d[0], center_3d[1], 0.0],
                ),
            };
            let (s, c) = angle.to_radians().sin_cos();
            let rad_dir = [0, 1, 2].map(|i| u[i] * c + v[i] * s);
            let tan_dir = [0, 1, 2].map(|i| -u[i] * s + v[i] * c);
            let r_bottom = (diameter / 2.0) - spec.shaft_depth - clearance;
            let origin = [0, 1, 2].map(|i| round(c_ax[i] + rad_dir[i] * r_bottom));
            let x_dir = [0, 1, 2].map(|i| round(w[i]));
            let y_dir = [0, 1, 2].map(|i| round(-tan_dir[i]));
            host.progress(0.2, "Creando boceto de ranura fresada");
            host.run(
                "sketch.create",
                json!({
                    "plane": { "origin": origin, "x_dir": x_dir, "y_dir": y_dir },
                    "frame": "component",
                    "name": sk_name
                }),
            )?;
            let half_w = (spec.width + clearance) / 2.0;
            let x0 = if offset <= 1e-6 {
                axial_start - 0.5
            } else {
                axial_start + offset
            };
            let x1 = axial_start + offset + length;
            let r = round(half_w);
            host.run(
                "sketch.line",
                json!({
                    "points": [
                        [round(x0), -r],
                      [round(x1), -r],
                      [round(x1), r],
                      [round(x0), r]
                    ],
                    "closed": true
                }),
            )?;
            host.run("sketch.finish", json!({}))?;
            if host.cancelled() {
                return Err(Failure::Cancelled);
            }
            host.progress(0.6, "Fresando chavetero en eje");
            let cut_height = spec.shaft_depth + clearance + 1.0;
            let mut ext_args = json!({
                "sketch": sk_name,
                "distance": round(cut_height),
                                     "operation": "cut",
                                     "name": ext_name
            });
            if let Some(target) = &target_body {
                ext_args["targets"] = json!([target]);
            }
            host.run("solid.extrude", ext_args)?;
            let fillet_r = round(half_w - 1e-4);
            if let Some(target) = &target_body {
                let x_positions: Vec<f64> = if offset <= 1e-6 {
                    vec![axial_start + length]
                } else {
                    vec![axial_start + offset, axial_start + offset + length]
                };
                let mut edge_points = Vec::new();
                let r_mid = r_bottom + spec.shaft_depth / 2.0;
                for &x_pos in &x_positions {
                    for &y_sign in &[-1.0, 1.0] {
                        let pt_3d = [0, 1, 2].map(|i| {
                            round(
                                c_ax[i]
                                    + rad_dir[i] * r_mid
                                    + w[i] * x_pos
                                    + (-tan_dir[i]) * (y_sign * half_w),
                            )
                        });
                        edge_points.push(pt_3d);
                    }
                }
                host.progress(0.85, "Redondeando extremos con radio de fresa");
                host.run(
                    "solid.fillet",
                    json!({
                        "body": target,
                        "edges": edge_points,
                        "radius": fillet_r,
                        "name": fil_name
                    }),
                )?;
            }
            (spec.shaft_depth, shape.to_string())
        }
        Kind::SplineTriShaft | Kind::SplineTriHub => {
            let is_shaft = kind == Kind::SplineTriShaft;
            let teeth = if teeth_in > 0 { teeth_in } else { 24 };
            let minor_d = if minor_in > 0.0 {
                minor_in
            } else {
                let pitch = std::f64::consts::PI * diameter / f64::from(teeth);
                (diameter - 0.85 * pitch).max(diameter * 0.7)
            };
            let spline = TriangularSpline {
                teeth,
                major_diameter: diameter,
                minor_diameter: minor_d,
                tooth_angle_deg: tooth_angle,
                clearance,
            };
            let (outer_pts, inner_pts) = if is_shaft {
                spline
                    .shaft_cut_profiles(angle)
                    .map_err(|(f, r)| Failure::Input(f, r))?
            } else {
                spline
                    .hub_cut_profiles(angle)
                    .map_err(|(f, r)| Failure::Input(f, r))?
            };
            let sk_name = encode_tag(
                kind,
                diameter,
                length,
                offset,
                clearance,
                angle,
                &plane,
                teeth,
                minor_d,
                0.0,
                tooth_angle,
                "sk",
            );
            let ext_name = encode_tag(
                kind,
                diameter,
                length,
                offset,
                clearance,
                angle,
                &plane,
                teeth,
                minor_d,
                0.0,
                tooth_angle,
                "ext",
            );
            let (cx, cy) = match plane.as_str() {
                "XZ" => (center_3d[0], -center_3d[2]),
                "YZ" => (center_3d[1], center_3d[2]),
                _ => (center_3d[0], center_3d[1]),
            };
            let shift = |pts: Vec<[f64; 2]>| -> Vec<Value> {
                pts.into_iter()
                    .map(|p| json!([round(p[0] + cx), round(p[1] + cy)]))
                    .collect()
            };
            host.progress(0.2, "Creando boceto de estriado triangular");
            let mut sk_args = json!({"plane": plane, "name": sk_name});
            let total_offset = axial_start + offset;
            if total_offset != 0.0 {
                sk_args["offset"] = json!(round(total_offset));
            }
            host.run("sketch.create", sk_args)?;
            host.run(
                "sketch.line",
                json!({"points": shift(outer_pts), "closed": true}),
            )?;
            host.run(
                "sketch.line",
                json!({"points": shift(inner_pts), "closed": true}),
            )?;
            host.run("sketch.finish", json!({}))?;
            if host.cancelled() {
                return Err(Failure::Cancelled);
            }
            host.progress(0.6, "Cortando estriado triangular");
            let mut ext_args = json!({
                "sketch": sk_name,
                "distance": round(length),
                                     "operation": "cut",
                                     "name": ext_name
            });
            if let Some(target) = &target_body {
                ext_args["targets"] = json!([target]);
            }
            host.run("solid.extrude", ext_args)?;
            (
                (diameter - minor_d) / 2.0,
                format!("Estriado triangular {tooth_angle}° z={teeth}"),
            )
        }
        Kind::SplineRectShaft | Kind::SplineRectHub => {
            let is_shaft = kind == Kind::SplineRectShaft;
            let std_iso = lookup_iso14(diameter);
            let (teeth, minor_d, spline_w, std_tag) = if let Some((n_std, d_std, b_std)) = std_iso {
                (
                    if teeth_in > 0 { teeth_in } else { n_std },
                    if minor_in > 0.0 { minor_in } else { d_std },
                    if width_in > 0.0 { width_in } else { b_std },
                    "ISO 14 / DIN 5462",
                )
            } else {
                let n = if teeth_in > 0 { teeth_in } else { 8 };
                let d_int = if minor_in > 0.0 {
                    minor_in
                } else {
                    (diameter * 0.85 * 10.0).round() / 10.0
                };
                let b = if width_in > 0.0 {
                    width_in
                } else {
                    ((std::f64::consts::PI * d_int / (2.0 * f64::from(n))) * 10.0).round() / 10.0
                };
                (n, d_int, b, "Personalizado")
            };
            let spline = RectangularSpline {
                splines: teeth,
                major_diameter: diameter,
                minor_diameter: minor_d,
                spline_width: spline_w,
                clearance,
            };
            spline.validate().map_err(|(f, r)| Failure::Input(f, r))?;
            let sk_name = encode_tag(
                kind, diameter, length, offset, clearance, angle, &plane, teeth, minor_d, spline_w,
                0.0, "sk",
            );
            let ext_name = encode_tag(
                kind, diameter, length, offset, clearance, angle, &plane, teeth, minor_d, spline_w,
                0.0, "ext",
            );
            let pat_name = encode_tag(
                kind, diameter, length, offset, clearance, angle, &plane, teeth, minor_d, spline_w,
                0.0, "pat",
            );
            let step = 2.0 * std::f64::consts::PI / f64::from(teeth);
            let slot_pts: Vec<[f64; 2]> = if is_shaft {
                let r_in = (minor_d - clearance) / 2.0;
                let r_out = diameter / 2.0 + 1.0;
                let half_tooth = (spline_w - clearance) / 2.0;
                let a_in = (half_tooth / r_in).clamp(-0.95, 0.95).asin();
                let a_out = (half_tooth / (diameter / 2.0)).clamp(-0.95, 0.95).asin();
                let g_in = (step / 2.0) - a_in;
                let g_out = (step / 2.0) - a_out;
                vec![
                    [-r_in * g_in.sin(), r_in * g_in.cos()],
                    [r_in * g_in.sin(), r_in * g_in.cos()],
                    [r_out * g_out.sin(), r_out * g_out.cos()],
                    [-r_out * g_out.sin(), r_out * g_out.cos()],
                ]
            } else {
                let r_in = (minor_d / 2.0 - 0.5).max(0.5);
                let r_out = (diameter + clearance) / 2.0;
                let half_slot = (spline_w + clearance) / 2.0;
                vec![
                    [-half_slot, r_in],
                    [half_slot, r_in],
                    [half_slot, r_out],
                    [-half_slot, r_out],
                ]
            };
            let (s_ang, c_ang) = angle.to_radians().sin_cos();
            let (cx, cy) = match plane.as_str() {
                "XZ" => (center_3d[0], -center_3d[2]),
                "YZ" => (center_3d[1], center_3d[2]),
                _ => (center_3d[0], center_3d[1]),
            };
            let json_pts: Vec<Value> = slot_pts
                .into_iter()
                .map(|[x, y]| {
                    let rx = x * c_ang - y * s_ang + cx;
                    let ry = x * s_ang + y * c_ang + cy;
                    json!([round(rx), round(ry)])
                })
                .collect();
            host.progress(0.2, "Creando boceto de vano estriado");
            let mut sk_args = json!({"plane": plane, "name": sk_name});
            let total_offset = axial_start + offset;
            if total_offset != 0.0 {
                sk_args["offset"] = json!(round(total_offset));
            }
            host.run("sketch.create", sk_args)?;
            host.run("sketch.line", json!({"points": json_pts, "closed": true}))?;
            host.run("sketch.finish", json!({}))?;
            if host.cancelled() {
                return Err(Failure::Cancelled);
            }
            host.progress(0.5, "Cortando vano base");
            let mut ext_args = json!({
                "sketch": sk_name,
                "distance": round(length),
                                     "operation": "cut",
                                     "name": ext_name
            });
            if let Some(target) = &target_body {
                ext_args["targets"] = json!([target]);
            }
            host.run("solid.extrude", ext_args)?;
            host.progress(0.8, "Aplicando patrón circular de estrías");
            let axis_dir = match plane.as_str() {
                "XZ" => [0.0, 1.0, 0.0],
                "YZ" => [1.0, 0.0, 0.0],
                _ => [0.0, 0.0, 1.0],
            };
            host.run(
                "solid.pattern.circular",
                json!({
                    "features": [ext_name],
                    "axis": {
                        "origin": [round(center_3d[0]), round(center_3d[1]), round(center_3d[2])],
                      "dir": axis_dir
                    },
                    "count": teeth,
                    "name": pat_name
                }),
            )?;
            (
                (diameter - minor_d) / 2.0,
                format!("{std_tag} ({teeth}x{minor_d}x{diameter} B={spline_w})"),
            )
        }
    };
    host.progress(1.0, "Completado");
    Ok(json!({
        "mode": mode,
        "type": kind.as_str(),
             "shape": end_shape,
             "target_body": target_body,
             "shaft_diameter_mm": diameter,
             "depth_t_mm": depth_val,
             "offset_from_end_mm": offset,
             "cut_length_mm": length,
    }))
}
#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "command-plugin", path: "wit" });
    use super::{Failure, Host};
    use craft::plugin::types::{CommandFailure, FieldFailure, PluginError};
    use craft::plugin::{commands, control, log};
    use serde_json::Value;
    struct Wasm;
    impl Host for Wasm {
        fn run(&mut self, command: &str, args: Value) -> Result<Value, Failure> {
            match commands::run(command, &args.to_string()) {
                Ok(text) => Ok(serde_json::from_str(&text).unwrap_or(Value::Null)),
                Err(e) => Err(Failure::Command(command.to_string(), format!("{e:?}"))),
            }
        }
        fn progress(&mut self, fraction: f32, message: &str) {
            control::progress(fraction, message);
        }
        fn cancelled(&mut self) -> bool {
            control::cancelled()
        }
    }
    struct Plugin;
    impl exports::craft::plugin::entry::Guest for Plugin {
        fn execute(_entry: String, params: String) -> Result<String, PluginError> {
            let params: Value = serde_json::from_str(&params).map_err(|e| {
                PluginError::InvalidInput(FieldFailure {
                    field: "params".into(),
                    reason: e.to_string(),
                })
            })?;
            match super::run_entry(&mut Wasm, &params) {
                Ok(v) => Ok(v.to_string()),
                Err(Failure::Input(field, reason)) => {
                    Err(PluginError::InvalidInput(FieldFailure {
                        field: field.into(),
                        reason,
                    }))
                }
                Err(Failure::Command(command, reason)) => {
                    log::log(log::Level::Error, &format!("{command} failed: {reason}"));
                    Err(PluginError::CommandFailed(CommandFailure {
                        command,
                        reason,
                    }))
                }
                Err(Failure::Cancelled) => Err(PluginError::Cancelled),
            }
        }
    }
    export!(Plugin);
}
