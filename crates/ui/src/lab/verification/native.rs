//! Native feature contracts. Only static semantic names, not editor text,
//! titles, identities or row contents, may enter an inspection report.
use super::{Check, Frame, RenderState, Status, Tokens, Tone, probe::Capture};
use crabtime_domain::lab::Theme;
use gpui::{AnyElement, ClipboardItem, Window, div, prelude::*, px, rgb};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Serialize)]
#[repr(u16)]
pub(crate) enum Region {
    Library = 1,
    NewPost,
    Title,
    Toolbar,
    Body,
    Save,
    Preview,
    Publish,
    Reader,
    Header = 20,
    Content,
    Operation,
    Signup,
    Bulletin,
    Squadron,
    Contracts,
    Schedule,
    Sidebar,
    OperationsFrame,
    MobileMenu,
}

#[derive(Default)]
pub(crate) struct NativeFrame {
    frame: Frame,
    surface: &'static str,
    viewport: [f32; 2],
    expected: BTreeMap<u16, Region>,
    checks: Vec<Check>,
}

#[derive(Serialize)]
pub(crate) struct NativeReport {
    surface: &'static str,
    viewport: [f32; 2],
    regions: BTreeMap<u16, Region>,
    inspection: Capture,
    checks: Vec<Check>,
}

impl NativeFrame {
    pub fn begin(&mut self, surface: &'static str, window: &Window, required: &[Region]) {
        let size = window.viewport_size();
        *self = Self {
            surface,
            viewport: [size.width.into(), size.height.into()],
            ..Self::default()
        };
        self.expect(required);
    }

    pub fn expect(&mut self, required: &[Region]) {
        self.expected
            .extend(required.iter().map(|&region| (region as u16, region)));
    }

    pub fn check(&mut self, rule: &'static str, result: Result<(), &'static str>) {
        self.checks.push(Check::require(rule, result));
    }

    pub fn region(&self, region: Region, child: impl IntoElement) -> AnyElement {
        self.control(region, None, child)
    }

    pub fn control(
        &self,
        region: Region,
        enabled: Option<bool>,
        child: impl IntoElement,
    ) -> AnyElement {
        self.frame.mount(1);
        self.frame.probe(
            1,
            1,
            region as u16,
            RenderState {
                enabled,
                ..Default::default()
            },
            child.into_any_element(),
        )
    }

    pub fn snapshot(&self) -> NativeReport {
        let mut report = NativeReport {
            surface: self.surface,
            viewport: self.viewport,
            regions: self.expected.clone(),
            inspection: self.frame.capture(),
            checks: self.checks.clone(),
        };
        report.check_geometry();
        report
    }
}

impl Check {
    fn require(rule: &'static str, result: Result<(), &'static str>) -> Self {
        Self {
            location: None,
            rule,
            status: Status::from(result.is_ok()),
            evidence: result.err().unwrap_or("Satisfied").into(),
        }
    }
}

impl NativeReport {
    pub fn check(&mut self, rule: &'static str, result: Result<(), &'static str>) {
        self.checks.push(Check::require(rule, result));
    }

    fn check_geometry(&mut self) {
        for (id, region) in &self.regions {
            let mut matches = self.inspection.painted.iter().filter(|o| o.node == *id);
            let (status, evidence) = match matches.next() {
                None => (Status::Unverified, "not painted in this frame".into()),
                Some(_) if matches.next().is_some() => (Status::Failed, "duplicate region".into()),
                Some(o) => {
                    let [x, y, w, h] = o.bounds;
                    let status = if w <= 0. || h <= 0. || !o.bounds.iter().all(|v| v.is_finite()) {
                        Status::Failed
                    } else if o.clipped_bounds[2] + 0.5 < w || o.clipped_bounds[3] + 0.5 < h {
                        Status::Unverified
                    } else {
                        Status::Verified
                    };
                    let enabled = o
                        .state
                        .enabled
                        .map_or("", |v| if v { " · enabled" } else { " · disabled" });
                    let focus = if o.contains_focus {
                        " · contains focus"
                    } else {
                        ""
                    };
                    (
                        status,
                        format!(
                            "{w:.0} × {h:.0} at {x:.0}, {y:.0} · inside clip {:.0} × {:.0}{enabled}{focus}",
                            o.clipped_bounds[2], o.clipped_bounds[3]
                        ),
                    )
                }
            };
            self.checks.push(Check {
                location: None,
                rule: "Paint bounds",
                status,
                evidence: format!("{region:?} · {evidence}"),
            });
        }
    }

    pub fn panel(&self) -> AnyElement {
        let kit = Tokens::from(Theme::Operations);
        let json = serde_json::to_string_pretty(self).expect("serializable verification snapshot");
        div().id("native-verification").flex_1().min_h(px(0.)).overflow_y_scroll()
            .bg(rgb(kit.canvas)).text_color(rgb(kit.text))
            .child(div().max_w(px(1040.)).mx_auto().p_4().flex().flex_col().gap_3()
                .child(kit.toolbar().child(kit.title(format!("Verify · {}", self.surface)))
                    .child(kit.control("native-copy", "Copy report JSON", Tone::Neutral, false, true,
                        move |_,_,cx| cx.write_to_clipboard(ClipboardItem::new_string(json.clone())))))
                .child(kit.secondary(format!("Snapshot at {:.0} × {:.0} · Clipped or missing regions need inspection. Bounds do not test occlusion.", self.viewport[0], self.viewport[1])))
                .children(self.checks.iter().map(|check| {
                    let tone = match check.status { Status::Verified => Tone::Success, Status::Unverified => Tone::Warning, Status::Failed => Tone::Danger };
                    kit.panel().p_3().flex().flex_col().items_start().gap_1()
                        .child(kit.badge(format!("{:?} / {}", check.status, check.rule), tone))
                        .child(kit.secondary(check.evidence.clone()))
                })))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_native_region_is_not_a_pass() {
        let mut frame = NativeFrame::default();
        frame.expect(&[Region::Toolbar, Region::Body]);
        frame.check("Content", Err("Missing body"));
        let report = frame.snapshot();
        assert_eq!(report.checks[0].status, Status::Failed);
        assert_eq!(
            report
                .checks
                .iter()
                .filter(|c| c.status == Status::Unverified)
                .count(),
            2
        );
    }
}
