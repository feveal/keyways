//! Tablas normalizadas DIN 6885-1 / ISO 773 (chavetas paralelas).

pub struct KeywaySpec {
    pub width: f64,       // Ancho de chaveta (b)
    pub height: f64,      // Altura de chaveta (h)
    pub shaft_depth: f64, // Profundidad en eje (t1)
    pub hub_depth: f64,   // Profundidad en agujero/cubo (t2)
}

/// Devuelve las dimensiones nominales DIN 6885-1 según el diámetro d (6..=150 mm).
pub fn lookup_din6885(d: f64) -> Result<KeywaySpec, (&'static str, String)> {
    if !d.is_finite() || d <= 6.0 || d > 150.0 {
        return Err((
            "diameter",
            "El diámetro debe estar entre > 6 mm y 150 mm según DIN 6885-1".into(),
        ));
    }

    // Tabla: (d_max, b, h, t1, t2)
    const TABLE: &[(f64, f64, f64, f64, f64)] = &[
        (8.0, 2.0, 2.0, 1.2, 1.0),
        (10.0, 3.0, 3.0, 1.8, 1.4),
        (12.0, 4.0, 4.0, 2.5, 1.8),
        (17.0, 5.0, 5.0, 3.0, 2.3),
        (22.0, 6.0, 6.0, 3.5, 2.8),
        (30.0, 8.0, 7.0, 4.0, 3.3),
        (38.0, 10.0, 8.0, 5.0, 3.3),
        (44.0, 12.0, 8.0, 5.0, 3.3),
        (50.0, 14.0, 9.0, 5.5, 3.8),
        (58.0, 16.0, 10.0, 6.0, 4.3),
        (65.0, 18.0, 11.0, 7.0, 4.4),
        (75.0, 20.0, 12.0, 7.5, 4.9),
        (85.0, 22.0, 14.0, 9.0, 5.4),
        (95.0, 25.0, 14.0, 9.0, 5.4),
        (110.0, 28.0, 16.0, 10.0, 6.4),
        (130.0, 32.0, 18.0, 11.0, 7.4),
        (150.0, 36.0, 20.0, 12.0, 8.4),
    ];

    for &(d_max, width, height, shaft_depth, hub_depth) in TABLE {
        if d <= d_max {
            return Ok(KeywaySpec {
                width,
                height,
                shaft_depth,
                hub_depth,
            });
        }
    }
    unreachable!()
}

/// Perfil rectangular 2D centrado en +Y para cortar en agujero (cubo).
/// Extiende el borde inferior dentro del hueco para garantizar un corte booleano limpio.
pub fn hub_keyway_profile(
    d: f64,
    spec: &KeywaySpec,
    clearance: f64,
    angle_deg: f64,
) -> Vec<[f64; 2]> {
    let r = d / 2.0;
    let half_w = (spec.width + clearance) / 2.0;
    let y_top = r + spec.hub_depth + clearance;
    // Bajamos por debajo de la cuerda del círculo para evitar caras coplanares
    let chord_y = (r * r - half_w * half_w).max(0.0).sqrt();
    let y_bot = chord_y - 0.5;

    let pts = [
        [-half_w, y_bot],
        [half_w, y_bot],
        [half_w, y_top],
        [-half_w, y_top],
    ];
    rotate_pts(&pts, angle_deg)
}

/// Perfil rectangular 2D centrado en +Y para cortar en eje exterior.
/// Extiende el borde superior fuera del eje para garantizar un corte limpio.
pub fn shaft_keyway_profile(
    d: f64,
    spec: &KeywaySpec,
    clearance: f64,
    angle_deg: f64,
) -> Vec<[f64; 2]> {
    let r = d / 2.0;
    let half_w = (spec.width + clearance) / 2.0;
    let y_bot = r - spec.shaft_depth - clearance;
    let y_top = r + 0.5;

    let pts = [
        [-half_w, y_bot],
        [half_w, y_bot],
        [half_w, y_top],
        [-half_w, y_top],
    ];
    rotate_pts(&pts, angle_deg)
}

fn rotate_pts(pts: &[[f64; 2]], angle_deg: f64) -> Vec<[f64; 2]> {
    let (s, c) = angle_deg.to_radians().sin_cos();
    pts.iter()
        .map(|&[x, y]| [x * c - y * s, x * s + y * c])
        .collect()
}
