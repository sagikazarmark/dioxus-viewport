/// Display-only settings. Hosts reserve one equal share per mounted view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
    pub scale: f64,
    /// Request 4× multisampling when it fits at native resolution (on by default).
    /// Set to false to reduce render target memory and bandwidth.
    pub msaa: bool,
    /// Width of visible wgpu feature edges in CSS pixels (0.25–8).
    pub edge_width: f32,
    pub views: u32,
    pub budget_mib: u32,
    /// Ambient, key, fill and rim weights. None preserves Classic.
    pub lights: Option<[f32; 4]>,
    pub camera_light: bool,
    pub specular: f32,
    pub shadow: bool,
    pub directional: bool,
    pub clip_z: Option<f32>,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            scale: 1.,
            msaa: true,
            edge_width: 1.,
            views: 1,
            budget_mib: 320,
            lights: None,
            camera_light: false,
            specular: 0.09,
            shadow: false,
            directional: false,
            clip_z: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Targets {
    pub requested: [u32; 2],
    pub pixels: [u32; 2],
    pub samples: u32,
    pub bytes: u64,
    /// Reason for a reduced resolution, or the MSAA fallback if the size fits.
    pub limit: &'static str,
    /// Requested MSAA is unsupported, independent of resolution limits.
    pub unsupported: bool,
}

impl Appearance {
    /// Validate the host's reservation against its current mounted surface count.
    pub fn validate(self, mounted: u32) -> Result<(), &'static str> {
        if self.views == 0 || self.views != mounted {
            return Err("views must match the nonzero mounted canvas count");
        }
        if !(128..=512).contains(&self.budget_mib)
            || !(0.5..=1.5).contains(&self.scale)
            || !(0.25..=8.).contains(&self.edge_width)
            || self.clip_z.is_some_and(|z| !z.is_finite())
            || !self
                .lights
                .into_iter()
                .flatten()
                .chain([self.specular])
                .all(|x| (0.0..=1.).contains(&x))
        {
            return Err("invalid scale, edge width, target budget, clip height or light weights");
        }
        Ok(())
    }

    pub fn casts(self) -> bool {
        self.directional && self.lights.is_some() && self.clip_z.is_none()
    }

    /// Preferred sample count before applying the per-view memory budget.
    pub fn sample_count(self, resolve: bool) -> u32 {
        if self.msaa && resolve { 4 } else { 1 }
    }

    /// RGBA8 surface + depth, or 4× colour/depth and a resolved surface.
    /// Reserve two complete generations during resize. No postprocess buffers.
    pub fn targets(self, css: [f64; 2], dpr: f64, max_side: u32, resolve: bool) -> Targets {
        let unavailable = |limit| Targets {
            requested: [0; 2],
            pixels: [0; 2],
            bytes: 0,
            samples: 1,
            limit,
            unsupported: self.msaa && !resolve,
        };
        if let Err(message) = self.validate(self.views) {
            return unavailable(message);
        }
        if !dpr.is_finite()
            || dpr <= 0.
            || max_side == 0
            || css
                .iter()
                .any(|&v| !v.is_finite() || v < 0. || v * dpr * self.scale > f64::from(u32::MAX))
        {
            return unavailable("invalid canvas size, device limit or DPR");
        }
        if css.contains(&0.) {
            return unavailable("hidden canvas");
        }
        if self.casts() && max_side < 1024 {
            return unavailable("disable directional shadows: depth map exceeds device limit");
        }
        let share = u64::from(self.budget_mib.clamp(128, 512)) * 1024 * 1024
            / u64::from(self.views.max(1))
            / 2;
        let cap = if self.msaa { 6_000_000 } else { 4_000_000 };
        let map = if self.casts() { 1024 * 1024 * 4 } else { 0 };
        let requested = css.map(|n| (n * dpr * self.scale).round().max(1.) as u32);
        let [w, h] = requested.map(f64::from);
        let side = f64::from(max_side.min(4096)) / w.max(h);
        // Prioritize native pixels over MSAA, then spend any spare capacity on
        // supersampling. Dropping MSAA cannot lift the side or area ceilings.
        let native_scale = side.min(1. / self.scale.max(1.));
        let native = (w * h * native_scale.powi(2)).min(cap as f64);
        let available = share.saturating_sub(map);
        let preferred = self.sample_count(resolve);
        let drop_msaa = preferred == 4 && native > (available / 36) as f64;
        let samples = if drop_msaa { 1 } else { preferred };
        let bpp = if samples == 4 { 36 } else { 8 };
        let budget = available / bpp;
        let pixels = budget.min(cap);
        if pixels == 0 {
            return Targets {
                requested,
                ..unavailable("target budget exhausted: reduce views or disable shadows")
            };
        }
        let area = (pixels as f64 / (w * h)).sqrt();
        let scale = 1_f64.min(side).min(area);
        // Quantising a very thin dimension to one pixel must still fit the share.
        let actual = [w, h].map(|n| ((n * scale).floor() as u32).clamp(1, pixels as u32));
        Targets {
            requested,
            pixels: actual,
            samples,
            bytes: actual.into_iter().map(u64::from).product::<u64>() * bpp + map,
            limit: if scale < 1. {
                if side <= area {
                    "texture dimension limit (device or 4096)"
                } else if budget < cap {
                    "target budget including resize reserve"
                } else {
                    "per-view pixel ceiling"
                }
            } else if self.msaa && !resolve {
                "4x colour/depth resolve unsupported"
            } else if drop_msaa {
                "target budget: disabled 4x MSAA to prioritize resolution"
            } else {
                "as requested"
            },
            unsupported: self.msaa && !resolve,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_and_thin_reservations() {
        let mut a = Appearance::default();
        assert!(a.validate(2).is_err());
        for bad in [f64::NAN, f64::INFINITY, -1.] {
            assert_eq!(a.targets([bad, 1.], 1., 4096, true).bytes, 0);
            assert_eq!(a.targets([1.; 2], bad, 4096, true).bytes, 0);
            assert!(Appearance { scale: bad, ..a }.validate(1).is_err());
            assert!(
                Appearance {
                    edge_width: bad as f32,
                    ..a
                }
                .validate(1)
                .is_err()
            );
        }
        assert!(
            Appearance {
                lights: Some([f32::NAN; 4]),
                ..a
            }
            .validate(1)
            .is_err()
        );
        assert_eq!(a.targets([0., 12.], 1., 4096, true).bytes, 0);
        assert_eq!(a.targets([0.1, 1e8], 1., 4096, true).pixels, [1, 4096]);
        a.views = u32::MAX;
        assert_eq!(a.targets([1.; 2], 1., 4096, true).bytes, 0);
        a.views = 16;
        a.lights = Some([0.5; 4]);
        a.directional = true;
        a.budget_mib = 128;
        assert_eq!(a.targets([10.; 2], 1., 4096, true).bytes, 0);
    }
    #[test]
    fn sizing_limit_takes_precedence_over_msaa_fallback() {
        let a = Appearance::default();
        let full = a.targets([800., 600.], 1., 4096, false);
        assert!(full.unsupported);
        assert_eq!(full.limit, "4x colour/depth resolve unsupported");
        for (views, side, expected) in [
            (1, 2048, "texture dimension limit (device or 4096)"),
            (1, 4096, "per-view pixel ceiling"),
            (8, 4096, "target budget including resize reserve"),
        ] {
            for resolve in [false, true] {
                let t = Appearance { views, ..a }.targets([3200., 2400.], 1., side, resolve);
                assert_ne!(t.pixels, t.requested);
                assert_eq!(t.unsupported, !resolve);
                assert_eq!(t.limit, expected);
            }
        }
    }

    #[test]
    fn retina() {
        let mut a = Appearance::default();
        let view = |a: Appearance, resolve| a.targets([1200., 800.], 2., 8192, resolve);
        let default = view(a, true);
        assert_eq!(default.pixels, [2400, 1600]);
        assert_eq!(default.samples, 4);
        let off = view(Appearance { msaa: false, ..a }, true);
        assert_eq!(off.samples, 1);
        assert_eq!(off.pixels, default.pixels);
        assert!(off.bytes < default.bytes);
        let linked = view(Appearance { views: 3, ..a }, true);
        assert_eq!(linked.pixels, linked.requested);
        assert_eq!(linked.samples, 1);
        assert!(!linked.unsupported);
        assert!(linked.limit.contains("budget"));
        a.scale = 1.25;
        let t = view(a, true);
        assert_eq!(t.requested, [3000, 2000]);
        assert_eq!(t.samples, 4);
        assert!(t.pixels[0] >= 2400);
        a.budget_mib = 512;
        assert_eq!(view(a, true).pixels, [3000, 2000]);
        assert!(view(a, false).unsupported);
        assert_eq!(view(a, false).samples, 1);
        for n in [1, 2, 3] {
            a.views = n;
            for budget in [128, 320, 512] {
                a.budget_mib = budget;
                for dpr in [1., 1.5, 2., 4.] {
                    let t = a.targets([1200., 800.], dpr, 3000, true);
                    assert!(t.bytes * 2 * u64::from(n) <= u64::from(budget) << 20);
                    assert!(t.pixels[0] <= 3000);
                    if t.samples == 1 {
                        assert!(t.limit.contains("budget") || t.pixels != t.requested);
                    } else {
                        assert_eq!(t.samples, 4);
                    }
                }
            }
        }
    }
}
