//! Generación de perfiles de ejes estriados (palieres triangulares y rectangulares).

use std::f64::consts::PI;

pub struct TriangularSpline {
    pub teeth: u32,
    pub major_diameter: f64,  // Diámetro exterior (de)
    pub minor_diameter: f64,  // Diámetro interior / fondo de valle (di)
    pub tooth_angle_deg: f64, // Ángulo entre flancos (60° estándar DIN 5481, 90° fino)
    pub clearance: f64,
}

impl TriangularSpline {
    pub fn validate(&self) -> Result<(), (&'static str, String)> {
        if !(6..=120).contains(&self.teeth) {
            return Err((
                "teeth",
                "El número de dientes debe estar entre 6 y 120".into(),
            ));
        }
        if !self.major_diameter.is_finite() || self.major_diameter <= 4.0 {
            return Err((
                "diameter",
                "El diámetro exterior debe ser mayor de 4 mm".into(),
            ));
        }
        if !self.minor_diameter.is_finite()
            || self.minor_diameter <= 2.0
            || self.minor_diameter >= self.major_diameter - 0.1
        {
            return Err((
                "minor_diameter",
                "El diámetro interior debe ser menor que el exterior".into(),
            ));
        }
        if !(30.0..=110.0).contains(&self.tooth_angle_deg) {
            return Err((
                "tooth_angle",
                "El ángulo del diente debe estar entre 30° y 110°".into(),
            ));
        }
        Ok(())
    }

    /// Calcula los vértices del perfil dentado triangular (desde fondo de valle r_i hasta cresta r_e).
    fn tooth_ring(&self, r_in: f64, r_out: f64, phase_offset: f64) -> Vec<[f64; 2]> {
        let z = self.teeth;
        let step = 2.0 * PI / f64::from(z);
        // En el diámetro primitivo medio, diente y vano ocupan medio paso cada uno
        let r_mid = 0.5 * (r_in + r_out);
        let half_tooth_mid = step / 4.0;
        // Ajuste angular según la inclinación del flanco (ángulo del diente alpha)
        let alpha = (self.tooth_angle_deg / 2.0).to_radians();
        let dr = r_out - r_in;
        let d_theta = (0.5 * dr * alpha.tan()) / r_mid;

        let psi_in = (half_tooth_mid + d_theta).min(step * 0.48);
        let psi_out = (half_tooth_mid - d_theta).max(step * 0.02);

        let mut pts = Vec::with_capacity((z as usize) * 4);
        for k in 0..z {
            let th = phase_offset + step * f64::from(k);
            // Fondo izquierdo -> cresta izquierda -> cresta derecha -> fondo derecho
            pts.push([r_in * (th - psi_in).cos(), r_in * (th - psi_in).sin()]);
            pts.push([r_out * (th - psi_out).cos(), r_out * (th - psi_out).sin()]);
            pts.push([r_out * (th + psi_out).cos(), r_out * (th + psi_out).sin()]);
            pts.push([r_in * (th + psi_in).cos(), r_in * (th + psi_in).sin()]);
        }
        pts
    }

    /// Perfil cerrado de corte para EJE estriado triangular (corta los vanos entre dientes).
    /// Devuelve (contorno_exterior_corte, contorno_interior_dentado).
    pub fn shaft_cut_profiles(
        &self,
        angle_deg: f64,
    ) -> Result<(Vec<[f64; 2]>, Vec<[f64; 2]>), (&'static str, String)> {
        self.validate()?;
        let r_out = (self.major_diameter - self.clearance) / 2.0;
        let r_in = (self.minor_diameter - self.clearance) / 2.0;
        let r_bound = self.major_diameter / 2.0 + 1.0;

        let outer = circle_poly(r_bound, 64);
        let inner = self.tooth_ring(r_in, r_out, angle_deg.to_radians());
        Ok((outer, inner))
    }

    /// Perfil cerrado de corte para AGUJERO estriado triangular (talla los dientes hacia afuera desde el taladro).
    /// Devuelve (contorno_exterior_dentado, contorno_interior_libre).
    pub fn hub_cut_profiles(
        &self,
        angle_deg: f64,
    ) -> Result<(Vec<[f64; 2]>, Vec<[f64; 2]>), (&'static str, String)> {
        self.validate()?;
        let r_out = (self.major_diameter + self.clearance) / 2.0;
        let r_in = (self.minor_diameter + self.clearance) / 2.0;
        let r_hole_clear = (self.minor_diameter / 2.0 - 0.5).max(0.5);

        // Desfasamos medio paso para que los vanos del agujero coincidan con los dientes del eje
        let phase = angle_deg.to_radians() + PI / f64::from(self.teeth);
        let outer = self.tooth_ring(r_in, r_out, phase);
        let inner = circle_poly(r_hole_clear, 64);
        Ok((outer, inner))
    }
}

fn circle_poly(r: f64, n: usize) -> Vec<[f64; 2]> {
    (0..n)
        .map(|i| {
            let a = 2.0 * PI * (i as f64) / (n as f64);
            [r * a.cos(), r * a.sin()]
        })
        .collect()
}

pub struct RectangularSpline {
    pub splines: u32,        // Número de estrías (N)
    pub major_diameter: f64, // Diámetro exterior (D)
    pub minor_diameter: f64, // Diámetro interior (d)
    pub spline_width: f64,   // Ancho de estría (B)
    pub clearance: f64,
}

/// Busca medidas estándar ISO 14 (serie ligera/media) a partir del diámetro exterior D (mm).
/// Devuelve (N, d_interior, B_ancho).
pub fn lookup_iso14(major_d: f64) -> Option<(u32, f64, f64)> {
    // Tabla ISO 14: (D_ext, N_estrias, d_int, B_ancho)
    const ISO14: &[(f64, u32, f64, f64)] = &[
        (14.0, 6, 11.0, 3.0),
        (16.0, 6, 13.0, 3.5),
        (20.0, 6, 16.0, 4.0),
        (25.0, 6, 21.0, 5.0),
        (26.0, 6, 23.0, 6.0),
        (30.0, 6, 26.0, 6.0),
        (32.0, 8, 28.0, 6.0),
        (34.0, 8, 28.0, 7.0),
        (36.0, 8, 32.0, 6.0),
        (38.0, 8, 32.0, 8.0),
        (40.0, 8, 36.0, 7.0),
        (42.0, 8, 36.0, 8.0),
        (46.0, 8, 42.0, 8.0),
        (48.0, 8, 42.0, 9.0),
        (50.0, 8, 46.0, 9.0),
        (54.0, 8, 46.0, 10.0),
        (56.0, 8, 52.0, 10.0),
        (58.0, 8, 52.0, 10.0),
        (60.0, 8, 56.0, 10.0),
        (65.0, 8, 56.0, 12.0),
        (68.0, 8, 62.0, 12.0),
        (72.0, 10, 62.0, 12.0),
        (78.0, 10, 72.0, 12.0),
        (82.0, 10, 72.0, 14.0),
        (88.0, 10, 82.0, 14.0),
        (92.0, 10, 82.0, 16.0),
        (98.0, 10, 92.0, 16.0),
        (102.0, 10, 92.0, 16.0),
        (108.0, 10, 102.0, 16.0),
        (112.0, 10, 102.0, 18.0),
        (120.0, 10, 112.0, 18.0),
        (125.0, 10, 112.0, 20.0),
    ];

    ISO14
        .iter()
        .find(|&&(d_ext, _, _, _)| (d_ext - major_d).abs() < 0.15)
        .map(|&(_, n, d_int, b)| (n, d_int, b))
}

impl RectangularSpline {
    pub fn validate(&self) -> Result<(), (&'static str, String)> {
        if !(4..=48).contains(&self.splines) {
            return Err((
                "teeth",
                "El número de estrías debe estar entre 4 y 48".into(),
            ));
        }
        if !self.major_diameter.is_finite() || self.major_diameter <= 6.0 {
            return Err((
                "diameter",
                "El diámetro exterior debe ser mayor de 6 mm".into(),
            ));
        }
        if !self.minor_diameter.is_finite()
            || self.minor_diameter <= 4.0
            || self.minor_diameter >= self.major_diameter - 0.2
        {
            return Err((
                "minor_diameter",
                "El diámetro interior debe ser menor que el exterior".into(),
            ));
        }
        let max_b = PI * self.minor_diameter / f64::from(self.splines) * 0.85;
        if !self.spline_width.is_finite() || self.spline_width <= 0.5 || self.spline_width >= max_b
        {
            return Err((
                "spline_width",
                format!(
                    "El ancho de estría B debe estar entre 0.5 y {:.2} mm para este diámetro",
                    max_b
                ),
            ));
        }
        Ok(())
    }
}
