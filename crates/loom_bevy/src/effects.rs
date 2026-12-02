//! Rendering effects applied to a finished render, in the effects list's
//! order, as the reference applies them after rendering: Lens Effects Glow,
//! Blur, Brightness and Contrast, Color Balance, File Output and Film Grain. The image is
//! sRGB RGBA; background pixels are the ones with alpha 0 ("Ignore
//! Background", "Non-Background").

use crate::environment::{Blur, ImageEffect, Ring, Secondary, Star};
use image::RgbaImage;
use loom_scene::environment::{BlurType, LensCurves};

/// Applies `effects` to `img` in order; returns the File Output errors.
pub fn apply(img: &mut RgbaImage, effects: &[ImageEffect]) -> Vec<String> {
    let mut errors = Vec::new();
    for fx in effects {
        match fx {
            ImageEffect::Glow { size, intensity, use_source_color, inner, outer, bright } => glow(img, *size, *intensity, *use_source_color, *inner, *outer, *bright),
            ImageEffect::Star(s) => star(img, s),
            ImageEffect::Ring(r) => ring(img, r),
            ImageEffect::Secondary(s) => secondary(img, s),
            ImageEffect::Blur(b) => blur(img, b),
            ImageEffect::BrightnessContrast { brightness, contrast, ignore_background } => per_pixel(img, *ignore_background, |c| brightness_contrast(c, *brightness, *contrast)),
            ImageEffect::ColorBalance { cyan_red, magenta_green, yellow_blue, preserve_luminosity, ignore_background } => {
                per_pixel(img, *ignore_background, |c| color_balance(c, [*cyan_red, *magenta_green, *yellow_blue], *preserve_luminosity))
            }
            ImageEffect::FilmGrain { grain, ignore_background } => film_grain(img, *grain, *ignore_background),
            ImageEffect::FileOutput { path, channel, affect_source } => {
                let out = file_output_channel(img, *channel);
                if let Some(path) = path {
                    if let Err(e) = out.as_ref().unwrap_or(&*img).save(path) {
                        errors.push(format!("File Output {path}: {e}"));
                    }
                }
                if let (Some(out), true) = (out, *affect_source) {
                    *img = out;
                }
            }
            // Needs the scene: the renderer applies it between the effects around it.
            ImageEffect::MotionBlur { .. } => {}
        }
    }
    errors
}

/// The same effects without writing files (previews and ActiveShade).
pub fn without_files(effects: &[ImageEffect]) -> Vec<ImageEffect> {
    effects
        .iter()
        .map(|fx| match fx {
            ImageEffect::FileOutput { channel, affect_source, .. } => ImageEffect::FileOutput { path: None, channel: *channel, affect_source: *affect_source },
            other => other.clone(),
        })
        .collect()
}

/// File Output's channel as a grey image (alpha kept for Luminance,
/// opaque for Alpha); None for Whole Image.
fn file_output_channel(img: &RgbaImage, channel: u32) -> Option<RgbaImage> {
    let grey = |v: f32, a: u8| image::Rgba([to_u8(v), to_u8(v), to_u8(v), a]);
    match channel {
        1 => Some(RgbaImage::from_fn(img.width(), img.height(), |x, y| {
            let p = img.get_pixel(x, y).0;
            grey(luma(to_f(p)), p[3])
        })),
        2 => Some(RgbaImage::from_fn(img.width(), img.height(), |x, y| grey(img.get_pixel(x, y).0[3] as f32 / 255.0, 255))),
        _ => None,
    }
}

fn to_f(p: [u8; 4]) -> [f32; 3] {
    [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]
}

fn to_u8(c: f32) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn luma(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

fn per_pixel(img: &mut RgbaImage, ignore_background: bool, f: impl Fn([f32; 3]) -> [f32; 3]) {
    for p in img.pixels_mut() {
        if ignore_background && p.0[3] == 0 {
            continue;
        }
        let c = f(to_f(p.0));
        p.0 = [to_u8(c[0]), to_u8(c[1]), to_u8(c[2]), p.0[3]];
    }
}

/// Brightness shifts every component (0.5 neutral); Contrast stretches
/// around mid grey (0.5 neutral, 0 flat grey, 1 a hard threshold).
pub fn brightness_contrast(c: [f32; 3], brightness: f32, contrast: f32) -> [f32; 3] {
    let k = if contrast >= 1.0 { 1e4 } else { contrast / (1.0 - contrast) };
    c.map(|v| (v - 0.5) * k + 0.5 + (brightness - 0.5))
}

/// Each slider (−100 to 100) moves its channel by up to half the range;
/// Preserve Luminosity scales the result back to the original's luma.
pub fn color_balance(c: [f32; 3], shift: [f32; 3], preserve_luminosity: bool) -> [f32; 3] {
    let mut o = [c[0] + shift[0] / 200.0, c[1] + shift[1] / 200.0, c[2] + shift[2] / 200.0].map(|v| v.clamp(0.0, 1.0));
    if preserve_luminosity {
        let (l0, l1) = (luma(c), luma(o));
        if l1 > 1e-5 {
            o = o.map(|v| v * l0 / l1);
        }
    }
    o
}

/// Deterministic per-pixel noise in −1..1.
fn noise(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ 0x2545_F491;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// Film Grain: grey noise of up to `grain` / 10 of the range (0–10).
fn film_grain(img: &mut RgbaImage, grain: f32, ignore_background: bool) {
    let amp = grain.max(0.0) / 10.0;
    for (x, y, p) in img.enumerate_pixels_mut() {
        if ignore_background && p.0[3] == 0 {
            continue;
        }
        let n = noise(x, y) * amp;
        let c = to_f(p.0);
        p.0 = [to_u8(c[0] + n), to_u8(c[1] + n), to_u8(c[2] + n), p.0[3]];
    }
}

/// A float RGBA copy (0–1).
fn float_image(img: &RgbaImage) -> Vec<[f32; 4]> {
    img.pixels().map(|p| [p.0[0] as f32 / 255.0, p.0[1] as f32 / 255.0, p.0[2] as f32 / 255.0, p.0[3] as f32 / 255.0]).collect()
}

/// One pass of a box blur of radius `r` along x (`horizontal`) or y.
fn box_pass(src: &[[f32; 4]], w: usize, h: usize, r: usize, horizontal: bool) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0; 4]; src.len()];
    let (n, lines) = if horizontal { (w, h) } else { (h, w) };
    let at = |line: usize, i: usize| if horizontal { line * w + i } else { i * w + line };
    let norm = 1.0 / (2 * r + 1) as f32;
    for line in 0..lines {
        let mut sum = [0.0f32; 4];
        let clamp = |i: isize| i.clamp(0, n as isize - 1) as usize;
        for i in -(r as isize)..=(r as isize) {
            let s = src[at(line, clamp(i))];
            for k in 0..4 {
                sum[k] += s[k];
            }
        }
        for i in 0..n {
            out[at(line, i)] = sum.map(|v| v * norm);
            let (add, sub) = (src[at(line, clamp(i as isize + r as isize + 1))], src[at(line, clamp(i as isize - r as isize))]);
            for k in 0..4 {
                sum[k] += add[k] - sub[k];
            }
        }
    }
    out
}

/// Gaussian-like blur (three box passes each way) of standard deviation `sigma`.
fn gaussian(src: &[[f32; 4]], w: usize, h: usize, sigma: f32) -> Vec<[f32; 4]> {
    if sigma < 0.3 {
        return src.to_vec();
    }
    // Three boxes of radius r have variance 3 · ((2r+1)² − 1) / 12.
    let r = (((4.0 * sigma * sigma + 1.0).sqrt() - 1.0) / 2.0).round().max(1.0) as usize;
    let mut v = src.to_vec();
    for _ in 0..3 {
        v = box_pass(&v, w, h, r, true);
        v = box_pass(&v, w, h, r, false);
    }
    v
}

/// Lens Effects Glow (Image source Whole, Bright filter): pixels brighter
/// than `bright` glow in the radial colours (inner near them, outer in the
/// halo) mixed with their own colour by Use Source Color; Size is a
/// percentage of the image diagonal, Intensity scales the glow.
fn glow(img: &mut RgbaImage, size: f32, intensity: f32, use_source: f32, inner: [f32; 3], outer: [f32; 3], bright: f32) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 {
        return;
    }
    let radius = size.max(0.0) / 100.0 * ((w * w + h * h) as f32).sqrt();
    let threshold = bright / 255.0;
    let mix = (use_source / 100.0).clamp(0.0, 1.0);
    let src = float_image(img);
    let source = |inner_or_outer: [f32; 3]| -> Vec<[f32; 4]> {
        src.iter()
            .map(|p| {
                let c = [p[0], p[1], p[2]];
                if p[3] == 0.0 || c.iter().cloned().fold(0.0, f32::max) <= threshold {
                    return [0.0; 4];
                }
                let g = [0, 1, 2].map(|k| inner_or_outer[k] * (1.0 - mix) + c[k] * mix);
                [g[0], g[1], g[2], 1.0]
            })
            .collect()
    };
    let near = gaussian(&source(inner), w, h, radius * 0.25);
    let far = gaussian(&source(outer), w, h, radius * 0.5);
    let k = intensity.max(0.0) / 100.0;
    for (i, p) in img.pixels_mut().enumerate() {
        let c = to_f(p.0);
        // The outer colour where the wide halo reaches past the narrow one.
        let halo = (far[i][3] - near[i][3]).max(0.0);
        let g = [0, 1, 2].map(|j| near[i][j] + far[i][j] * halo / far[i][3].max(1e-6));
        p.0 = [to_u8(c[0] + g[0] * k), to_u8(c[1] + g[1] * k), to_u8(c[2] + g[2] * k), p.0[3]];
    }
}

/// The areas brighter than `threshold` (0-1, any channel; background
/// excluded), 8-connected: each area's centre and mean colour.
fn bright_centres(img: &RgbaImage, threshold: f32) -> Vec<([f32; 2], [f32; 3])> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let bright: Vec<bool> = img.pixels().map(|p| p.0[3] != 0 && to_f(p.0).iter().cloned().fold(0.0, f32::max) > threshold).collect();
    let mut seen = vec![false; w * h];
    let mut out = Vec::new();
    for start in 0..w * h {
        if !bright[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let (mut n, mut sx, mut sy, mut col) = (0.0f32, 0.0f32, 0.0f32, [0.0f32; 3]);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            let c = to_f(img.get_pixel(x as u32, y as u32).0);
            n += 1.0;
            sx += x as f32;
            sy += y as f32;
            for k in 0..3 {
                col[k] += c[k];
            }
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let j = ny as usize * w + nx as usize;
                    if bright[j] && !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        out.push(([sx / n + 0.5, sy / n + 0.5], col.map(|c| c / n)));
    }
    out
}

/// A lens element's colour `t` of the way from its centre to its edge and
/// at angle fraction `a` (0–1 counter-clockwise from the right): the Radial
/// Color weighted by the Radial Falloff curve, mixed by Mix with the
/// Circular Color weighted across each quadrant by the Circular Falloff curve.
fn lens_color(inner: [f32; 3], outer: [f32; 3], c: &LensCurves, t: f32, a: f32) -> [f32; 3] {
    let w = LensCurves::at_curve(&c.radial_falloff, &c.radial_falloff_bezier, &c.radial_falloff_slopes, t.clamp(0.0, 1.0));
    let radial = [0, 1, 2].map(|j| inner[j] * w + outer[j] * (1.0 - w));
    let mix = (c.mix / 100.0).clamp(0.0, 1.0);
    if mix <= 0.0 {
        return radial;
    }
    let q = a.rem_euclid(1.0) * 4.0;
    let k = (q.floor() as usize).min(3);
    let w = LensCurves::at_curve(&c.circular_falloff, &c.circular_falloff_bezier, &c.circular_falloff_slopes, q - k as f32);
    let (c0, c1) = (c.circular[k], c.circular[(k + 1) % 4]);
    [0, 1, 2].map(|j| radial[j] * (1.0 - mix) + (c0[j] * w + c1[j] * (1.0 - w)) * mix)
}

/// The angle fraction (0–1 counter-clockwise from the right) of image
/// offset (dx, dy); image y runs down.
fn angle_fraction(dx: f32, dy: f32) -> f32 {
    ((-dy).atan2(dx) / std::f32::consts::TAU).rem_euclid(1.0)
}

/// Radial Size at angle fraction `a` (never below 0).
fn radial_size(c: &LensCurves, a: f32) -> f32 {
    LensCurves::at_curve(&c.radial_size, &c.radial_size_bezier, &c.radial_size_slopes, a.rem_euclid(1.0)).max(0.0)
}

/// The largest Radial Size anywhere round the element.
fn radial_size_max(c: &LensCurves) -> f32 {
    if c.radial_size.is_empty() {
        return 1.0;
    }
    // Sampled: a Bezier point's curve can rise above its points.
    (0..=256).map(|i| radial_size(c, i as f32 / 256.0)).chain(c.radial_size.iter().map(|p| p[1])).fold(0.0, f32::max)
}

/// Lens Effects Star / Streak (Image Centers): `qty` spokes from the centre
/// of each bright area, `size` % of the image diagonal long and `width` % of
/// it wide at the base, narrowing to `taper` % at the tip; `sharp` (0-10)
/// tightens the spokes' soft edge; the colour runs from inner to outer
/// along a spoke, mixed with the area's own by Use Source Color.
fn star(img: &mut RgbaImage, s: &Star) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 || s.qty == 0 {
        return;
    }
    let diag = ((w * w + h * h) as f32).sqrt();
    let len = s.size.max(0.0) / 100.0 * diag;
    let base = (s.width.max(0.0) / 100.0 * diag * 0.5).max(0.5);
    let soft = 0.25 + (10.0 - s.sharp.clamp(0.0, 10.0)) / 10.0;
    let k = s.intensity.max(0.0) / 100.0;
    let mix = (s.use_source_color / 100.0).clamp(0.0, 1.0);
    // Ray: angles and lengths from a fixed hash, so a frame renders the same each time.
    let hash = |i: u32, salt: u32| ((i.wrapping_add(s.seed.wrapping_sub(1357)).wrapping_mul(2_654_435_761) ^ salt.wrapping_mul(40_503)).wrapping_mul(2_246_822_519) >> 8) as f32 / (1u32 << 24) as f32;
    // Each spoke's direction and length (its Radial Size at its angle).
    let dirs: Vec<([f32; 2], f32)> = (0..s.qty)
        .map(|i| {
            let (step, reach) = if s.scatter { (hash(i, 1) * 360.0, 0.3 + 0.7 * hash(i, 2)) } else { (i as f32 * 360.0 / s.qty as f32, 1.0) };
            let deg = s.angle + step;
            let a = deg.to_radians();
            ([a.cos(), -a.sin()], reach * radial_size(&s.curves, deg / 360.0))
        })
        .collect();
    let longest = dirs.iter().map(|d| d.1).fold(0.0f32, f32::max);
    let mut add = vec![[0.0f32; 3]; w * h];
    for (c, src) in bright_centres(img, s.bright / 255.0) {
        let reach = len * longest + base * (1.0 + s.taper.max(0.0) / 100.0) * 2.0 * soft;
        let (x0, x1) = (((c[0] - reach).floor().max(0.0)) as usize, ((c[0] + reach).ceil().min(w as f32 - 1.0)) as usize);
        let (y0, y1) = (((c[1] - reach).floor().max(0.0)) as usize, ((c[1] + reach).ceil().min(h as f32 - 1.0)) as usize);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = [x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1]];
                let mut best = 0.0f32;
                let mut t_best = 0.0;
                for (dir, reach) in &dirs {
                    let len = len * reach;
                    if len <= 1e-6 {
                        continue;
                    }
                    let along = d[0] * dir[0] + d[1] * dir[1];
                    if along < 0.0 || along > len {
                        continue;
                    }
                    let t = along / len.max(1e-6);
                    let across = (d[0] * dir[1] - d[1] * dir[0]).abs();
                    let half = base * ((1.0 - t) + t * s.taper.max(0.0) / 100.0);
                    let a = (-0.5 * (across / (half * soft).max(0.3)).powi(2)).exp() * (1.0 - t);
                    if a > best {
                        best = a;
                        t_best = t;
                    }
                }
                if best <= 1e-4 {
                    continue;
                }
                let i = y * w + x;
                let col = lens_color(s.inner, s.outer, &s.curves, t_best, angle_fraction(d[0], d[1]));
                for j in 0..3 {
                    add[i][j] += (col[j] * (1.0 - mix) + src[j] * mix) * best * k;
                }
            }
        }
    }
    for (i, p) in img.pixels_mut().enumerate() {
        let c = to_f(p.0);
        p.0 = [to_u8(c[0] + add[i][0]), to_u8(c[1] + add[i][1]), to_u8(c[2] + add[i][2]), p.0[3]];
    }
}

/// Lens Effects Ring: a band `thickness` pixels wide, `size` % of the image
/// diagonal in radius, round each bright area's centre moved `plane` % of
/// the way towards the image centre; inner colour on its inside edge, outer
/// on its outside.
fn ring(img: &mut RgbaImage, r: &Ring) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 {
        return;
    }
    let radius = r.size.max(0.0) / 100.0 * ((w * w + h * h) as f32).sqrt();
    let half = (r.thickness.max(0.0) * 0.5).max(0.5);
    let k = r.intensity.max(0.0) / 100.0;
    let mix = (r.use_source_color / 100.0).clamp(0.0, 1.0);
    let mid = [w as f32 * 0.5, h as f32 * 0.5];
    let mut add = vec![[0.0f32; 3]; w * h];
    for (c, src) in bright_centres(img, r.bright / 255.0) {
        let t = r.plane / 100.0;
        let c = [c[0] + (mid[0] - c[0]) * t, c[1] + (mid[1] - c[1]) * t];
        let reach = radius * radial_size_max(&r.curves) + half * 3.0;
        let (x0, x1) = ((c[0] - reach).floor().max(0.0) as usize, (c[0] + reach).ceil().clamp(0.0, w as f32 - 1.0) as usize);
        let (y0, y1) = ((c[1] - reach).floor().max(0.0) as usize, (c[1] + reach).ceil().clamp(0.0, h as f32 - 1.0) as usize);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (dx, dy) = (x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1]);
                let around = angle_fraction(dx, dy);
                let d = (dx * dx + dy * dy).sqrt() - radius * radial_size(&r.curves, around);
                let a = (-0.5 * (d / half).powi(2)).exp();
                if a < 1e-3 {
                    continue;
                }
                let side = ((d / half) * 0.5 + 0.5).clamp(0.0, 1.0);
                let i = y * w + x;
                let col = lens_color(r.inner, r.outer, &r.curves, side, around);
                for j in 0..3 {
                    add[i][j] += (col[j] * (1.0 - mix) + src[j] * mix) * a * k;
                }
            }
        }
    }
    for (i, p) in img.pixels_mut().enumerate() {
        let c = to_f(p.0);
        p.0 = [to_u8(c[0] + add[i][0]), to_u8(c[1] + add[i][1]), to_u8(c[2] + add[i][2]), p.0[3]];
    }
}

/// Lens Effects secondary flares: for each bright area, discs on the line
/// from its centre through the image centre (`plane` %), `size` % of the
/// diagonal in radius, round or with `sides` sides, inner colour in the
/// middle and outer at the rim, mixed with the area's own by Use Source Color.
fn secondary(img: &mut RgbaImage, s: &Secondary) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 {
        return;
    }
    let diag = ((w * w + h * h) as f32).sqrt();
    let k = s.intensity.max(0.0) / 100.0;
    let mix = (s.use_source_color / 100.0).clamp(0.0, 1.0);
    let mid = [w as f32 * 0.5, h as f32 * 0.5];
    let n = if (3..=8).contains(&s.sides) { s.sides as f32 } else { 0.0 };
    let mut add = vec![[0.0f32; 3]; w * h];
    for (c, src) in bright_centres(img, s.bright / 255.0) {
        for &(plane, size) in &s.discs {
            let r0 = (size.max(0.0) / 100.0 * diag).max(0.5);
            let r = r0 * radial_size_max(&s.curves).max(1e-3);
            let t = plane / 100.0;
            let p = [c[0] + (mid[0] - c[0]) * t, c[1] + (mid[1] - c[1]) * t];
            let (x0, x1) = ((p[0] - r - 1.0).floor().max(0.0) as usize, (p[0] + r + 1.0).ceil().clamp(0.0, w as f32 - 1.0) as usize);
            let (y0, y1) = ((p[1] - r - 1.0).floor().max(0.0) as usize, (p[1] + r + 1.0).ceil().clamp(0.0, h as f32 - 1.0) as usize);
            if p[0] + r < 0.0 || p[1] + r < 0.0 || p[0] - r > w as f32 || p[1] - r > h as f32 {
                continue;
            }
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let q = [x as f32 + 0.5 - p[0], y as f32 + 0.5 - p[1]];
                    let around = angle_fraction(q[0], q[1]);
                    let r = (r0 * radial_size(&s.curves, around)).max(1e-3);
                    let mut d = (q[0] * q[0] + q[1] * q[1]).sqrt() / r;
                    if n > 0.0 {
                        // A regular polygon with a corner at 0 degrees: its edge
                        // lies apothem / cos(angle from the edge's normal) away.
                        let sector = std::f32::consts::TAU / n;
                        let a = q[1].atan2(q[0]).rem_euclid(sector) - sector * 0.5;
                        d *= a.cos() / (sector * 0.5).cos();
                    }
                    // A soft one-pixel rim.
                    let a = ((1.0 - d) * r).clamp(0.0, 1.0);
                    if a <= 0.0 {
                        continue;
                    }
                    let i = y * w + x;
                    let col = lens_color(s.inner, s.outer, &s.curves, d.clamp(0.0, 1.0), around);
                    for j in 0..3 {
                        add[i][j] += (col[j] * (1.0 - mix) + src[j] * mix) * a * k;
                    }
                }
            }
        }
    }
    for (i, p) in img.pixels_mut().enumerate() {
        let c = to_f(p.0);
        p.0 = [to_u8(c[0] + add[i][0]), to_u8(c[1] + add[i][1]), to_u8(c[2] + add[i][2]), p.0[3]];
    }
}

/// Samples `src` at (x, y) with bilinear filtering, clamped to the edges.
fn sample(src: &[[f32; 4]], w: usize, h: usize, x: f32, y: f32) -> [f32; 4] {
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let p = |x: usize, y: usize| src[y * w + x];
    let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
    [0, 1, 2, 3].map(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
}

/// A blur along direction `dir` (unit, pixels) of half-length `r`, the
/// trail (−100 to 100) weighting the positive side more (or less).
fn line_blur(src: &[[f32; 4]], [w, h]: [usize; 2], [x, y]: [usize; 2], dir: [f32; 2], r: f32, trail: f32) -> [f32; 4] {
    if r < 0.5 {
        return src[y * w + x];
    }
    let taps = (r.ceil() as i32).min(64);
    let t = (trail / 100.0).clamp(-1.0, 1.0);
    let mut sum = [0.0f32; 4];
    let mut weight = 0.0;
    for k in -taps..=taps {
        let off = k as f32 * r / taps as f32;
        let side = if off > 0.0 { 1.0 + t } else if off < 0.0 { 1.0 - t } else { 1.0 };
        let wgt = (-0.5 * (off / (r * 0.5)).powi(2)).exp() * side;
        let s = sample(src, w, h, x as f32 + dir[0] * off, y as f32 + dir[1] * off);
        for i in 0..4 {
            sum[i] += s[i] * wgt;
        }
        weight += wgt;
    }
    sum.map(|v| v / weight.max(1e-6))
}

fn blur(img: &mut RgbaImage, b: &Blur) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 {
        return;
    }
    let src = float_image(img);
    let blurred: Vec<[f32; 4]> = match b.blur_type {
        BlurType::Uniform => gaussian(&src, w, h, b.radius.max(0.0) * 0.5),
        BlurType::Directional => {
            let a = b.rotation.to_radians();
            let (u, v) = ([a.cos(), a.sin()], [-a.sin(), a.cos()]);
            let pass1: Vec<[f32; 4]> = (0..w * h).map(|i| line_blur(&src, [w, h], [i % w, i / w], u, b.u_radius, b.u_trail)).collect();
            (0..w * h).map(|i| line_blur(&pass1, [w, h], [i % w, i / w], v, b.v_radius, b.v_trail)).collect()
        }
        BlurType::Radial => {
            let [ox, oy] = b.origin;
            let far = [(0.0f32, 0.0f32), (w as f32, 0.0), (0.0, h as f32), (w as f32, h as f32)].iter().map(|(x, y)| ((x - ox).powi(2) + (y - oy).powi(2)).sqrt()).fold(1.0, f32::max);
            (0..w * h)
                .map(|i| {
                    let (x, y) = (i % w, i / w);
                    let (dx, dy) = (x as f32 - ox, y as f32 - oy);
                    let d = (dx * dx + dy * dy).sqrt();
                    if d < 1e-3 {
                        return src[i];
                    }
                    // The least blur at the origin, the full radius at the farthest corner.
                    line_blur(&src, [w, h], [x, y], [dx / d, dy / d], b.radius * d / far, -b.radial_trail)
                })
                .collect()
        }
    };
    let blend = (b.blend / 100.0).clamp(0.0, 1.0);
    let brighten = 1.0 + b.brighten.max(0.0) / 100.0;
    for (i, p) in img.pixels_mut().enumerate() {
        if b.non_background && p.0[3] == 0 {
            continue;
        }
        let o = src[i];
        let mut c = [0, 1, 2, 3].map(|k| blurred[i][k] * (1.0 - blend) + o[k] * blend);
        for v in c.iter_mut().take(3) {
            *v *= brighten;
        }
        let a = if b.affect_alpha { to_u8(c[3]) } else { p.0[3] };
        p.0 = [to_u8(c[0]), to_u8(c[1]), to_u8(c[2]), a];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img(f: impl Fn(u32, u32) -> [u8; 4]) -> RgbaImage {
        RgbaImage::from_fn(32, 32, |x, y| image::Rgba(f(x, y)))
    }

    /// File Output writes the image as it is at its place in the list;
    /// Luminance with Affect Source Bitmap passes grey on; previews write nothing.
    #[test]
    fn file_output_writes_the_image_at_its_place_in_the_list() {
        let dir = std::env::temp_dir().join(format!("loom-file-output-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mid.png");
        let _ = std::fs::remove_file(&path);
        let src = img(|x, _| if x < 16 { [255, 0, 0, 255] } else { [0, 0, 255, 0] });
        let out = |channel, affect_source| ImageEffect::FileOutput { path: Some(path.to_string_lossy().into_owned()), channel, affect_source };
        let mut g = src.clone();
        assert!(apply(&mut g, &without_files(&[out(0, false)])).is_empty());
        assert!(!path.exists(), "a preview writes no file");
        assert!(apply(&mut g, &[out(0, false), ImageEffect::BrightnessContrast { brightness: 1.0, contrast: 0.5, ignore_background: false }]).is_empty());
        assert_eq!(image::open(&path).unwrap().to_rgba8(), src, "written before the effects after it");
        let mut g = src.clone();
        apply(&mut g, &[out(1, true)]);
        let l = (0.299f32 * 255.0).round() as u8;
        assert_eq!(g.get_pixel(0, 0).0, [l, l, l, 255], "luminance passed on");
        assert_eq!(image::open(&path).unwrap().to_rgba8().get_pixel(0, 0).0, [l, l, l, 255]);
        let mut g = src.clone();
        apply(&mut g, &[out(2, false)]);
        assert_eq!(g, src, "without Affect Source Bitmap the image stays");
        assert_eq!(image::open(&path).unwrap().to_rgba8().get_pixel(20, 0).0, [0, 0, 0, 255], "alpha 0 as black");
        let bad = ImageEffect::FileOutput { path: Some(dir.join("no/such/dir/x.png").to_string_lossy().into_owned()), channel: 0, affect_source: false };
        assert_eq!(apply(&mut g, &[bad]).len(), 1, "a failed write is reported");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn neutral_brightness_and_contrast_leave_the_image() {
        let c = [0.2, 0.5, 0.9];
        let o = brightness_contrast(c, 0.5, 0.5);
        assert!(o.iter().zip(c).all(|(a, b)| (a - b).abs() < 1e-5));
        let o = brightness_contrast(c, 0.7, 0.5);
        assert!((o[0] - 0.4).abs() < 1e-5, "brightness adds: {o:?}");
        let flat = brightness_contrast(c, 0.5, 0.0);
        assert!(flat.iter().all(|v| (v - 0.5).abs() < 1e-5), "no contrast is flat grey");
    }

    #[test]
    fn color_balance_moves_channels_and_can_keep_luminosity() {
        let c = [0.4, 0.4, 0.4];
        let o = color_balance(c, [100.0, 0.0, -100.0], false);
        assert!((o[0] - 0.9).abs() < 1e-5 && (o[2] - 0.0).abs() < 1e-5);
        let p = color_balance(c, [60.0, 0.0, 0.0], true);
        assert!((luma(p) - luma(c)).abs() < 1e-4 && p[0] > p[1], "{p:?}");
    }

    #[test]
    fn ignore_background_leaves_alpha_zero_pixels() {
        let mut i = img(|x, _| if x < 16 { [100, 100, 100, 0] } else { [100, 100, 100, 255] });
        apply(&mut i, &[ImageEffect::BrightnessContrast { brightness: 0.8, contrast: 0.5, ignore_background: true }]);
        assert_eq!(i.get_pixel(2, 2).0, [100, 100, 100, 0]);
        assert!(i.get_pixel(20, 2).0[0] > 150);
        let mut g = img(|_, _| [128, 128, 128, 255]);
        apply(&mut g, &[ImageEffect::FilmGrain { grain: 2.0, ignore_background: false }]);
        let spread = g.pixels().map(|p| p.0[0]).max().unwrap() - g.pixels().map(|p| p.0[0]).min().unwrap();
        assert!(spread > 20, "grain adds noise: {spread}");
    }

    #[test]
    fn uniform_blur_softens_an_edge_and_non_background_keeps_the_background() {
        let mut i = img(|x, _| if x < 16 { [0, 0, 0, 255] } else { [255, 255, 255, 255] });
        let b = Blur { blur_type: BlurType::Uniform, radius: 6.0, u_radius: 0.0, v_radius: 0.0, u_trail: 0.0, v_trail: 0.0, rotation: 0.0, radial_trail: 0.0, origin: [0.0; 2], affect_alpha: false, non_background: false, brighten: 0.0, blend: 0.0 };
        apply(&mut i, &[ImageEffect::Blur(b)]);
        let edge = i.get_pixel(16, 10).0[0];
        assert!(edge > 60 && edge < 200, "the edge is soft: {edge}");
        let mut j = img(|x, _| if x < 16 { [0, 0, 0, 0] } else { [255, 255, 255, 255] });
        apply(&mut j, &[ImageEffect::Blur(Blur { non_background: true, ..b })]);
        assert_eq!(j.get_pixel(14, 10).0, [0, 0, 0, 0], "Non-Background leaves the background alone");
        assert!(j.get_pixel(16, 10).0[0] < 250, "the object's edge blurs");
    }

    #[test]
    fn directional_blur_follows_its_rotation() {
        // A vertical white line: a horizontal (0°) blur spreads it, a 90° one does not.
        let line = || img(|x, _| if x == 16 { [255, 255, 255, 255] } else { [0, 0, 0, 255] });
        let b = Blur { blur_type: BlurType::Directional, radius: 0.0, u_radius: 6.0, v_radius: 0.0, u_trail: 0.0, v_trail: 0.0, rotation: 0.0, radial_trail: 0.0, origin: [0.0; 2], affect_alpha: false, non_background: false, brighten: 0.0, blend: 0.0 };
        let mut h = line();
        apply(&mut h, &[ImageEffect::Blur(b)]);
        assert!(h.get_pixel(18, 10).0[0] > 10, "spread sideways");
        let mut v = line();
        apply(&mut v, &[ImageEffect::Blur(Blur { rotation: 90.0, ..b })]);
        assert!(v.get_pixel(18, 10).0[0] < 3 && v.get_pixel(16, 10).0[0] > 200, "a blur along the line keeps it");
    }

    #[test]
    fn star_spokes_reach_out_from_a_bright_spot_along_their_angles() {
        let mut i = RgbaImage::from_pixel(101, 101, image::Rgba([0, 0, 0, 255]));
        for y in 49..52 {
            for x in 49..52 {
                i.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
            }
        }
        let s = Star { scatter: false, seed: 1357, qty: 4, size: 30.0, intensity: 100.0, width: 2.0, angle: 0.0, taper: 0.0, sharp: 8.0, use_source_color: 0.0, inner: [1.0, 0.0, 0.0], outer: [1.0, 0.0, 0.0], bright: 200.0, curves: LensCurves::default() };
        apply(&mut i, &[ImageEffect::Star(s.clone())]);
        // On a spoke (to the right, 4 px... 15 px out) red; between spokes (45 degrees) dark.
        assert!(i.get_pixel(65, 50).0[0] > 60, "{:?}", i.get_pixel(65, 50));
        assert!(i.get_pixel(50, 35).0[0] > 60, "{:?}", i.get_pixel(50, 35));
        assert!(i.get_pixel(61, 39).0[0] < 10, "{:?}", i.get_pixel(61, 39));
        // Rotated 45 degrees the spokes run along the diagonals instead.
        let mut j = RgbaImage::from_pixel(101, 101, image::Rgba([0, 0, 0, 255]));
        j.put_pixel(50, 50, image::Rgba([255, 255, 255, 255]));
        apply(&mut j, &[ImageEffect::Star(Star { angle: 45.0, ..s.clone() })]);
        assert!(j.get_pixel(61, 39).0[0] > 40 && j.get_pixel(65, 50).0[0] < 10, "{:?} {:?}", j.get_pixel(61, 39), j.get_pixel(65, 50));
        // Ray: many thin rays all round, not the same each way.
        let mut r = RgbaImage::from_pixel(101, 101, image::Rgba([0, 0, 0, 255]));
        r.put_pixel(50, 50, image::Rgba([255, 255, 255, 255]));
        apply(&mut r, &[ImageEffect::Star(Star { scatter: true, qty: 60, width: 0.3, ..s })]);
        let ring: Vec<u8> = (0..72).map(|k| { let a = (k as f32 * 5.0).to_radians(); r.get_pixel((50.0 + 10.0 * a.cos()).round() as u32, (50.0 + 10.0 * a.sin()).round() as u32).0[0] }).collect();
        assert!(ring.iter().filter(|v| **v > 20).count() > 10 && ring.iter().filter(|v| **v < 5).count() > 5, "{ring:?}");
    }

    #[test]
    fn secondary_flares_sit_on_the_line_through_the_image_centre() {
        // A bright spot up left of the centre: Plane 200 mirrors it through the centre.
        let mut i = RgbaImage::from_pixel(101, 101, image::Rgba([0, 0, 0, 255]));
        i.put_pixel(30, 30, image::Rgba([255, 255, 255, 255]));
        let s = Secondary { discs: vec![(200.0, 5.0)], intensity: 100.0, sides: 0, use_source_color: 0.0, inner: [0.0, 1.0, 0.0], outer: [0.0, 1.0, 0.0], bright: 200.0, curves: LensCurves::default() };
        apply(&mut i, &[ImageEffect::Secondary(s.clone())]);
        assert!(i.get_pixel(70, 70).0[1] > 200, "the disc at the mirrored point: {:?}", i.get_pixel(70, 70));
        assert!(i.get_pixel(70, 78).0[1] < 5, "radius about 7 px: {:?}", i.get_pixel(70, 78));
        assert!(i.get_pixel(50, 50).0[1] < 5, "nothing at the centre");
        // Four sides: a diamond (point up at 0 degrees is a corner, the edge between is nearer).
        let mut d = RgbaImage::from_pixel(101, 101, image::Rgba([0, 0, 0, 255]));
        d.put_pixel(30, 30, image::Rgba([255, 255, 255, 255]));
        apply(&mut d, &[ImageEffect::Secondary(Secondary { sides: 4, ..s.clone() })]);
        assert!(d.get_pixel(76, 70).0[1] > 100 && d.get_pixel(75, 75).0[1] < 5, "{:?} {:?}", d.get_pixel(76, 70), d.get_pixel(75, 75));
        // Auto Secondary: Qty discs between Min and Max along the axis, the same for a seed.
        let a = crate::environment::auto_secondary_discs(5, 1.0, 4.0, 1.0, 1357);
        assert_eq!(a.len(), 5);
        assert!(a.iter().all(|(p, r)| (0.0..=200.0).contains(p) && (1.0..=4.0).contains(r)), "{a:?}");
        assert!(a.windows(2).all(|w| w[0].0 < w[1].0), "spread along the axis: {a:?}");
        assert_eq!(a, crate::environment::auto_secondary_discs(5, 1.0, 4.0, 1.0, 1357));
        assert_ne!(a, crate::environment::auto_secondary_discs(5, 1.0, 4.0, 1.0, 7));
    }

    #[test]
    fn ring_circles_a_bright_spot_at_its_radius() {
        let mut i = RgbaImage::from_pixel(101, 101, image::Rgba([0, 0, 0, 255]));
        i.put_pixel(50, 50, image::Rgba([255, 255, 255, 255]));
        // Radius 10% of the diagonal (about 14 px), 3 px thick, red.
        apply(&mut i, &[ImageEffect::Ring(Ring { size: 10.0, intensity: 100.0, plane: 0.0, thickness: 3.0, use_source_color: 0.0, inner: [1.0, 0.0, 0.0], outer: [1.0, 0.0, 0.0], bright: 200.0, curves: LensCurves::default() })]);
        for (x, y) in [(64, 50), (36, 50), (50, 64), (50, 36)] {
            assert!(i.get_pixel(x, y).0[0] > 120, "on the ring at ({x}, {y}): {:?}", i.get_pixel(x, y));
        }
        assert!(i.get_pixel(57, 50).0[0] < 10, "inside it dark: {:?}", i.get_pixel(57, 50));
    }

    fn spot() -> RgbaImage {
        let mut i = RgbaImage::from_pixel(101, 101, image::Rgba([0, 0, 0, 255]));
        i.put_pixel(50, 50, image::Rgba([255, 255, 255, 255]));
        i
    }

    fn red_ring(curves: LensCurves) -> RgbaImage {
        let mut i = spot();
        apply(&mut i, &[ImageEffect::Ring(Ring { size: 10.0, intensity: 100.0, plane: 0.0, thickness: 3.0, use_source_color: 0.0, inner: [1.0, 0.0, 0.0], outer: [0.0, 0.0, 1.0], bright: 200.0, curves })]);
        i
    }

    #[test]
    fn radial_falloff_curve_weights_the_inner_and_outer_colours() {
        // The reference's default fades inner to outer across the band.
        let d = red_ring(LensCurves::default());
        let p = d.get_pixel(64, 50).0;
        assert!(p[0] > 40 && p[2] > 40, "both colours on the default band: {p:?}");
        // A curve at 1 all the way keeps the inner colour only.
        let inner = red_ring(LensCurves { radial_falloff: vec![[0.0, 1.0], [1.0, 1.0]], ..Default::default() });
        let p = inner.get_pixel(64, 50).0;
        assert!(p[0] > 100 && p[2] < 3, "inner only: {p:?}");
        let outer = red_ring(LensCurves { radial_falloff: vec![[0.0, 0.0], [1.0, 0.0]], ..Default::default() });
        let p = outer.get_pixel(64, 50).0;
        assert!(p[2] > 100 && p[0] < 3, "outer only: {p:?}");
    }

    #[test]
    fn circular_color_and_its_falloff_colour_the_quadrants() {
        // Mix 100: the Circular Color alone; a flat falloff curve keeps each
        // quadrant's own colour (right red, up green, left blue, down white).
        let c = LensCurves { mix: 100.0, circular: [glam::Vec3::X, glam::Vec3::Y, glam::Vec3::Z, glam::Vec3::ONE], circular_falloff: vec![[0.0, 1.0], [1.0, 1.0]], ..Default::default() };
        let i = red_ring(c.clone());
        let px = |x: u32, y: u32| i.get_pixel(x, y).0;
        // Just past each quadrant's start (counter-clockwise from the right).
        let at = |deg: f32| { let a = deg.to_radians(); px((50.5 + 14.0 * a.cos()) as u32, (50.5 - 14.0 * a.sin()) as u32) };
        let (r, g, b, w) = (at(10.0), at(100.0), at(190.0), at(280.0));
        assert!(r[0] > 100 && r[1] < 3 && r[2] < 3, "{r:?}");
        assert!(g[1] > 100 && g[0] < 3 && g[2] < 3, "{g:?}");
        assert!(b[2] > 100 && b[0] < 3 && b[1] < 3, "{b:?}");
        assert!(w[0] > 100 && w[1] > 100 && w[2] > 100, "{w:?}");
        // The default falloff blends into the next quadrant's colour.
        let blend = red_ring(LensCurves { circular_falloff: LensCurves::default().circular_falloff, ..c });
        let a = 80f32.to_radians();
        let p = blend.get_pixel((50.5 + 14.0 * a.cos()) as u32, (50.5 - 14.0 * a.sin()) as u32).0;
        assert!(p[1] > p[0], "near the top mostly the next (green): {p:?}");
    }

    #[test]
    fn radial_size_curve_sizes_the_element_round_its_centre() {
        // Half size on the left half of the turn (90 to 270 degrees).
        let c = LensCurves { radial_size: vec![[0.0, 1.0], [0.24, 1.0], [0.26, 0.5], [0.74, 0.5], [0.76, 1.0], [1.0, 1.0]], ..Default::default() };
        let i = red_ring(c.clone());
        assert!(i.get_pixel(64, 50).0[0] > 40, "full radius on the right");
        assert!(i.get_pixel(36, 50).0[0] < 10 && i.get_pixel(43, 50).0[0] > 40, "half radius on the left: {:?}", i.get_pixel(43, 50));
        // Star spokes too: the left spoke is half as long.
        let mut s = spot();
        apply(&mut s, &[ImageEffect::Star(Star { scatter: false, seed: 1357, qty: 2, size: 30.0, intensity: 100.0, width: 2.0, angle: 0.0, taper: 0.0, sharp: 8.0, use_source_color: 0.0, inner: [1.0, 0.0, 0.0], outer: [1.0, 0.0, 0.0], bright: 200.0, curves: c })]);
        assert!(s.get_pixel(73, 50).0[0] > 10, "right spoke 23 px out: {:?}", s.get_pixel(73, 50));
        assert!(s.get_pixel(27, 50).0[0] < 3, "left spoke ends at about 21 px: {:?}", s.get_pixel(27, 50));
    }

    #[test]
    fn glow_spreads_light_around_bright_pixels_only() {
        let mut i = img(|x, y| if (14..18).contains(&x) && (14..18).contains(&y) { [255, 255, 255, 255] } else { [40, 40, 40, 255] });
        apply(&mut i, &[ImageEffect::Glow { size: 10.0, intensity: 100.0, use_source_color: 0.0, inner: [1.0, 0.0, 0.0], outer: [1.0, 0.0, 0.0], bright: 200.0 }]);
        let near = i.get_pixel(20, 16).0;
        assert!(near[0] > 60 && near[1] < 50, "a red glow beside the bright square: {near:?}");
        assert_eq!(i.get_pixel(0, 0).0, [40, 40, 40, 255], "far away nothing changes");
        let mut dim = img(|_, _| [150, 150, 150, 255]);
        apply(&mut dim, &[ImageEffect::Glow { size: 10.0, intensity: 100.0, use_source_color: 0.0, inner: [1.0, 0.0, 0.0], outer: [1.0, 0.0, 0.0], bright: 200.0 }]);
        assert_eq!(dim.get_pixel(16, 16).0, [150, 150, 150, 255], "nothing is above Bright");
    }
}

/// The exposure control's own step on a finished frame: Color Correction and
/// Desaturate Low Levels. `illuminance` is the frame's lighting pass (white
/// material, so 1.0 is `Exposure::physical_scale` lux); without it Desaturate
/// Low Levels has nothing to judge and is skipped.
pub fn exposure_post(img: &mut RgbaImage, illuminance: Option<&RgbaImage>, x: &crate::environment::Exposure) {
    if let Some(c) = x.correction {
        // Every colour shifts so `c` comes out white: divide by it, keeping
        // the overall brightness (its own luminance back in).
        let l = luma(c).max(1e-3);
        let gain = c.map(|v| l / v.max(1e-3));
        per_pixel(img, false, |p| [p[0] * gain[0], p[1] * gain[1], p[2] * gain[2]]);
    }
    if let Some(p) = x.pseudo {
        pseudo_color(img, illuminance, x.physical_scale, &p);
        return;
    }
    if !x.desaturate_low {
        return;
    }
    let Some(lit) = illuminance.filter(|l| l.dimensions() == img.dimensions()) else { return };
    // Reference: no effect above 5.62 footcandles, fully grey below 0.00562,
    // and 1 fc is 10.76 lux.
    let (hi, lo) = ((5.62 * 10.76f32).ln(), (0.00562 * 10.76f32).ln());
    let scale = x.physical_scale.max(1e-6);
    for (p, q) in img.pixels_mut().zip(lit.pixels()) {
        // The lighting pass is display-gamma 8-bit; back to linear light.
        let e = luma(to_f(q.0).map(|v| v.powf(2.2))) * scale;
        let t = ((e.max(1e-9).ln() - lo) / (hi - lo)).clamp(0.0, 1.0);
        if t >= 1.0 {
            continue;
        }
        let c = to_f(p.0);
        let g = luma(c);
        let c = c.map(|v| g + (v - g) * t);
        p.0 = [to_u8(c[0]), to_u8(c[1]), to_u8(c[2]), p.0[3]];
    }
}

/// The Pseudo Color spectrum, darkest to brightest: blue, cyan, green,
/// yellow, orange, red.
pub const PSEUDO_SPECTRUM: [[f32; 3]; 6] = [[0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 0.5, 0.0], [1.0, 0.0, 0.0]];

/// Where `v` falls in the Pseudo Color display range (0 at Min or below, 1
/// at Max or above), on the logarithmic or linear scale.
pub fn pseudo_position(v: f32, p: &crate::environment::PseudoColorPost) -> f32 {
    let (lo, hi) = (p.min.min(p.max), p.max.max(p.min));
    if p.linear {
        return ((v - lo) / (hi - lo).max(1e-9)).clamp(0.0, 1.0);
    }
    // Logarithmic: Min at or below zero starts a hundred-thousandth of Max up.
    let lo = if lo > 0.0 { lo } else { hi.max(1e-6) * 1e-5 };
    ((v.max(1e-12).ln() - lo.ln()) / (hi.max(lo * 1.000_001).ln() - lo.ln())).clamp(0.0, 1.0)
}

/// The display colour (sRGB 0–1) of range position `t`: along the spectrum,
/// or black to white in Grayscale.
pub fn pseudo_display(t: f32, grayscale: bool) -> [f32; 3] {
    if grayscale {
        return [t; 3];
    }
    let f = t.clamp(0.0, 1.0) * (PSEUDO_SPECTRUM.len() - 1) as f32;
    let i = (f.floor() as usize).min(PSEUDO_SPECTRUM.len() - 2);
    let k = f - i as f32;
    let (a, b) = (PSEUDO_SPECTRUM[i], PSEUDO_SPECTRUM[i + 1]);
    [0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * k)
}

/// Pseudo Color: every surface pixel shows its illuminance (lux, from the
/// lighting pass: 1.0 is `physical_scale` lux) or its luminance (cd/m²:
/// the frame's linear light × Physical Scale / π) as a spectrum or grey
/// colour. Background pixels stay.
fn pseudo_color(img: &mut RgbaImage, illuminance: Option<&RgbaImage>, physical_scale: f32, p: &crate::environment::PseudoColorPost) {
    let lit = illuminance.filter(|l| l.dimensions() == img.dimensions());
    if !p.luminance && lit.is_none() {
        return;
    }
    let scale = physical_scale.max(1e-6);
    let source: Vec<[u8; 4]> = match (p.luminance, lit) {
        (false, Some(l)) => l.pixels().map(|q| q.0).collect(),
        _ => img.pixels().map(|q| q.0).collect(),
    };
    for (px, q) in img.pixels_mut().zip(source) {
        if px.0[3] == 0 {
            continue;
        }
        // Display-gamma 8-bit back to linear light.
        let linear = luma(to_f(q).map(|v| v.powf(2.2)));
        let v = if p.luminance { linear * scale / std::f32::consts::PI } else { linear * scale };
        let c = pseudo_display(pseudo_position(v, p), p.grayscale);
        px.0 = [to_u8(c[0]), to_u8(c[1]), to_u8(c[2]), px.0[3]];
    }
}

#[cfg(test)]
mod exposure_tests {
    use super::*;
    use crate::environment::Exposure;
    use loom_scene::environment::ExposureKind;

    fn exposure() -> Exposure {
        Exposure {
            kind: ExposureKind::Logarithmic,
            process_background: false,
            brightness: 50.0,
            contrast: 50.0,
            exposure_value: 0.0,
            mid_tones: 1.0,
            physical_scale: 1500.0,
            correction: None,
            desaturate_low: false,
            pseudo: None,
        }
    }

    fn one(c: [u8; 4]) -> RgbaImage {
        RgbaImage::from_pixel(1, 1, image::Rgba(c))
    }

    /// Pseudo Color: illuminance (lighting pass × Physical Scale, lux) maps
    /// along the spectrum between Min and Max, logarithmic by default;
    /// Grayscale runs black to white; Luminance reads the frame itself.
    #[test]
    fn pseudo_color_maps_illuminance_to_the_spectrum() {
        use crate::environment::PseudoColorPost;
        let mut x = exposure();
        x.kind = ExposureKind::PseudoColor;
        x.physical_scale = 1000.0;
        let p = PseudoColorPost { luminance: false, grayscale: false, linear: false, min: 1.0, max: 1000.0 };
        x.pseudo = Some(p);
        assert!(x.post() && x.needs_illuminance());
        let run = |x: &Exposure, lit: u8, frame: [u8; 4]| {
            let mut img = one(frame);
            exposure_post(&mut img, Some(&one([lit, lit, lit, 255])), x);
            img.get_pixel(0, 0).0
        };
        // Full lighting is 1000 lux = Max: red. None: Min or below, blue.
        assert_eq!(run(&x, 255, [90, 90, 90, 255]), [255, 0, 0, 255]);
        assert_eq!(run(&x, 0, [90, 90, 90, 255]), [0, 0, 255, 255]);
        // Lighting 61 is 0.043 linear × 1000 ≈ 43 lux: past half way on the log scale, between
        // green and yellow; on the linear scale near the start (blue-cyan).
        let mid = run(&x, 61, [90, 90, 90, 255]);
        assert!(mid[1] > 200 && mid[2] < 40, "log mid is green-yellow: {mid:?}");
        let lin = Exposure { pseudo: Some(PseudoColorPost { linear: true, ..p }), ..x };
        let low = run(&lin, 61, [90, 90, 90, 255]);
        assert!(low[2] > 200 && low[0] < 10, "linear: near Min, blue: {low:?}");
        // Grayscale: Max is white.
        let grey = Exposure { pseudo: Some(PseudoColorPost { grayscale: true, ..p }), ..x };
        assert_eq!(run(&grey, 255, [90, 90, 90, 255]), [255, 255, 255, 255]);
        // Background (alpha 0) is left alone.
        assert_eq!(run(&x, 255, [10, 20, 30, 0]), [10, 20, 30, 0]);
        // Luminance: the frame's own light; white × 1000 / π ≈ 318 cd/m².
        let lum = Exposure { pseudo: Some(PseudoColorPost { luminance: true, ..p }), ..x };
        assert!(!lum.needs_illuminance());
        let mut img = one([255, 255, 255, 255]);
        exposure_post(&mut img, None, &lum);
        let c = img.get_pixel(0, 0).0;
        assert!(c[0] == 255 && c[2] == 0 && c[1] > 60, "orange-ish, below Max: {c:?}");
    }

    /// Both off, nothing changes and no illuminance is wanted.
    #[test]
    fn exposure_post_does_nothing_without_color_correction_or_desaturation() {
        let x = exposure();
        assert!(!x.post() && !x.needs_illuminance());
        let mut img = one([120, 80, 40, 255]);
        exposure_post(&mut img, None, &x);
        assert_eq!(img.get_pixel(0, 0).0, [120, 80, 40, 255]);
    }

    /// Color Correction makes the chosen colour come out neutral, keeping the
    /// overall brightness: a warm correction colour renders grey.
    #[test]
    fn color_correction_renders_its_own_colour_grey() {
        let mut x = exposure();
        x.correction = Some([1.0, 0.8, 0.6]);
        assert!(x.post() && !x.needs_illuminance());
        let mut img = one([255, 204, 153, 255]);
        exposure_post(&mut img, None, &x);
        let p = img.get_pixel(0, 0).0;
        assert!(p[0].abs_diff(p[1]) <= 2 && p[1].abs_diff(p[2]) <= 2, "neutral, got {p:?}");
        assert_eq!(p[3], 255);
    }

    /// Desaturate Low Levels leaves a brightly lit pixel alone and renders a
    /// dimly lit one grey; the lighting pass is what it judges by, so without
    /// one it does nothing.
    #[test]
    fn desaturate_low_levels_greys_only_dimly_lit_pixels() {
        let mut x = exposure();
        x.desaturate_low = true;
        assert!(x.post() && x.needs_illuminance());
        let colour = [200, 60, 60, 255];
        // 60.5 lux and up: untouched. Physical Scale 1500, so lighting 1.0
        // is 1500 lux; white lighting is far above the limit.
        let mut img = one(colour);
        exposure_post(&mut img, Some(&one([255, 255, 255, 255])), &x);
        assert_eq!(img.get_pixel(0, 0).0, colour, "bright light keeps its colour");
        // Black lighting is below 0.0605 lux: fully grey.
        let mut img = one(colour);
        exposure_post(&mut img, Some(&one([0, 0, 0, 255])), &x);
        let p = img.get_pixel(0, 0).0;
        assert!(p[0] == p[1] && p[1] == p[2], "dim light is grey, got {p:?}");
        // In between: partly desaturated.
        let mut img = one(colour);
        exposure_post(&mut img, Some(&one([20, 20, 20, 255])), &x);
        let p = img.get_pixel(0, 0).0;
        assert!(p[0] > p[1] && p[0] < colour[0], "partly desaturated, got {p:?}");
        // No lighting pass: nothing to judge by.
        let mut img = one(colour);
        exposure_post(&mut img, None, &x);
        assert_eq!(img.get_pixel(0, 0).0, colour);
    }

    /// A higher Physical Scale makes the same lighting count as more lux, so
    /// a pixel that was grey keeps its colour.
    #[test]
    fn physical_scale_sets_what_counts_as_dim() {
        let mut x = exposure();
        x.desaturate_low = true;
        let colour = [200, 60, 60, 255];
        let lit = one([8, 8, 8, 255]);
        x.physical_scale = 1.0;
        let mut dim = one(colour);
        exposure_post(&mut dim, Some(&lit), &x);
        x.physical_scale = 200_000.0;
        let mut bright = one(colour);
        exposure_post(&mut bright, Some(&lit), &x);
        assert_eq!(bright.get_pixel(0, 0).0, colour, "a large scale is bright light");
        let d = dim.get_pixel(0, 0).0;
        assert!(d[0] - d[1] < 10, "a small scale is dim light, got {d:?}");
    }
}
