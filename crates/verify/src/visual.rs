use crate::Result;
use image::{Rgb, RgbImage};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    width: u32,
    height: u32,
    #[serde(default)]
    tolerance: u8,
    #[serde(default)]
    allowed_pixels: u64,
    #[serde(default)]
    region: Option<[u32; 4]>,
}

#[derive(Serialize)]
struct Difference {
    changed_pixels: u64,
    mean_absolute_rgb: f64,
    max_channel_delta: u8,
    passed: bool,
}

fn diff(case: &Case, baseline: &RgbImage, candidate: &RgbImage) -> Result<(Difference, RgbImage)> {
    let size = (case.width, case.height);
    if baseline.dimensions() != size || candidate.dimensions() != size {
        return Err(format!(
            "expected {size:?}, reference {:?}, candidate {:?}",
            baseline.dimensions(),
            candidate.dimensions()
        )
        .into());
    }
    let [x, y, w, h] = case.region.unwrap_or([0, 0, size.0, size.1]);
    if w == 0
        || h == 0
        || x.checked_add(w).is_none_or(|r| r > size.0)
        || y.checked_add(h).is_none_or(|b| b > size.1)
        || case.allowed_pixels >= u64::from(w) * u64::from(h)
        || case.tolerance == 255
    {
        return Err("Invalid region or vacuous comparison threshold".into());
    }
    let mut changed_pixels = 0;
    let mut total = 0u64;
    let mut peak = 0;
    let mut heatmap = RgbImage::new(w, h);
    for (dx, dy, pixel) in heatmap.enumerate_pixels_mut() {
        let a = baseline.get_pixel(x + dx, y + dy);
        let b = candidate.get_pixel(x + dx, y + dy);
        let mut delta = 0;
        for c in 0..3 {
            let d = a[c].abs_diff(b[c]);
            delta = delta.max(d);
            total += u64::from(d);
        }
        peak = peak.max(delta);
        let changed = delta > case.tolerance;
        changed_pixels += u64::from(changed);
        *pixel = if changed {
            Rgb([255, delta, 0])
        } else {
            Rgb([0, 0, delta])
        };
    }
    Ok((
        Difference {
            changed_pixels,
            mean_absolute_rgb: total as f64 / (3.0 * f64::from(w) * f64::from(h)),
            max_channel_delta: peak,
            passed: changed_pixels <= case.allowed_pixels,
        },
        heatmap,
    ))
}

pub fn compare(suite: &Path, reference: &Path, candidate: &Path, output: &Path) -> Result<()> {
    let cases: Vec<Case> = serde_json::from_slice(&fs::read(suite)?)?;
    if cases.is_empty() || reference.canonicalize()? == candidate.canonicalize()? {
        return Err("Supply cases and separate reference and candidate directories".into());
    }
    // Do not leave a successful report from a previous run in this directory.
    fs::create_dir(output)?;
    let mut seen = BTreeSet::new();
    let mut passed = true;
    let mut results = Vec::new();
    for case in cases {
        let name = &case.name;
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            || !seen.insert(name.to_lowercase())
        {
            return Err("Use unique alphanumeric, dash or underscore case names".into());
        }
        let load = |dir: &Path| -> Result<RgbImage> {
            let path = dir.join(format!("{name}.png"));
            let img = image::open(&path)?;
            if img.color().has_alpha() && img.to_rgba8().pixels().any(|p| p[3] != 255) {
                return Err("Expected opaque screen capture".into());
            }
            Ok(img.into_rgb8())
        };
        let comparison = (|| diff(&case, &load(reference)?, &load(candidate)?))();
        match comparison {
            Ok((result, heatmap)) => {
                heatmap.save(output.join(format!("{name}-diff.png")))?;
                passed &= result.passed;
                results.push(serde_json::json!({"case":name,"result":result}));
            }
            Err(e) => {
                passed = false;
                results.push(serde_json::json!({"case":name,"error":e.to_string()}));
            }
        }
    }
    let report =
        serde_json::to_string_pretty(&serde_json::json!({"passed":passed,"cases":results}))?;
    fs::write(output.join("report.json"), &report)?;
    println!("{report}");
    if !passed {
        return Err("Screenshot gate failed or evidence missing".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_bad_pixel_cannot_hide_in_the_average() {
        let mut case = Case {
            name: "test".into(),
            width: 100,
            height: 100,
            tolerance: 1,
            allowed_pixels: 0,
            region: None,
        };
        let reference = RgbImage::new(100, 100);
        let mut changed = reference.clone();
        changed.put_pixel(18, 20, Rgb([0, 2, 0]));
        let (result, _) = diff(&case, &reference, &changed).unwrap();
        assert!(!result.passed && result.mean_absolute_rgb < 0.01);
        assert_eq!(result.changed_pixels, 1);
        case.region = Some([0, 0, 18, 21]);
        assert!(diff(&case, &reference, &changed).unwrap().0.passed);
        case.region = Some([99, 99, 2, 2]);
        assert!(diff(&case, &reference, &changed).is_err());
        assert!(diff(&case, &reference, &RgbImage::new(90, 90)).is_err());
    }
}
