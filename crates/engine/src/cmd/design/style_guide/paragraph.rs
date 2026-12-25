//! Apply only the requested paragraph properties. Preview resolves inherited values,
//! while export reads the named style itself so it does not flatten inheritance.

use craft_style_guide::{Alignment, LineSpacing, Paragraph};
use wordcraft_doc::props::LineSpacing as DocLine;
use wordcraft_doc::{Align, ParaProps, StyleKind};

use super::{GuideStyle, ROLES};
use crate::{CmdError, Session};

fn points(n: f64) -> f64 {
    (n * 20.0).round() / 20.0
}

fn line(value: LineSpacing) -> LineSpacing {
    match value {
        LineSpacing::Multiple(v) => LineSpacing::Multiple((v * 240.0).round() / 240.0),
        LineSpacing::Exactly(v) => LineSpacing::Exactly(points(v)),
        LineSpacing::AtLeast(v) => LineSpacing::AtLeast(points(v)),
    }
}

// Match DOCX precision on the first application, not just after a save.
pub(super) fn normalize(mut p: Paragraph) -> Paragraph {
    p.line_spacing = p.line_spacing.map(line);
    p.left_indent_pt = p.left_indent_pt.map(points);
    p.right_indent_pt = p.right_indent_pt.map(points);
    p.space_before_pt = p.space_before_pt.map(points);
    p.space_after_pt = p.space_after_pt.map(points);
    p.first_line_indent_pt = p.first_line_indent_pt.map(points);
    p.hanging_indent_pt = p.hanging_indent_pt.map(points);
    p
}

fn alignment(a: Align) -> Alignment {
    match a {
        Align::Left => Alignment::Left,
        Align::Center => Alignment::Center,
        Align::Right => Alignment::Right,
        Align::Justify => Alignment::Justify,
        Align::Distribute => Alignment::Distribute,
    }
}

fn spacing(s: DocLine) -> LineSpacing {
    line(match s {
        DocLine::Multiple(n) => LineSpacing::Multiple(n.into()),
        DocLine::Exactly(n) => LineSpacing::Exactly(n.into()),
        DocLine::AtLeast(n) => LineSpacing::AtLeast(n.into()),
    })
}

fn first_indent(p: &mut Paragraph, v: f32) {
    if v < 0.0 {
        p.hanging_indent_pt = Some(points(-f64::from(v)));
    } else {
        p.first_line_indent_pt = Some(points(v.into()));
    }
}

pub(super) fn current(s: &Session, id: &str) -> Paragraph {
    // A new Body Text style starts with the formatting of Normal.
    let old = s.doc.styles.resolve_para(&ParaProps { style: Some(id.into()), ..Default::default() });
    let mut result = Paragraph::default();
    result.alignment = Some(alignment(old.align));
    result.line_spacing = Some(spacing(old.line_spacing));
    result.space_before_pt = (!old.before_auto).then(|| points(old.space_before.into()));
    result.space_after_pt = (!old.after_auto).then(|| points(old.space_after.into()));
    result.left_indent_pt = Some(points(old.indent_left.into()));
    result.right_indent_pt = Some(points(old.indent_right.into()));
    first_indent(&mut result, old.indent_first);
    result
}

impl GuideStyle {
    pub(super) fn check_paragraph(&self, s: &Session) -> Result<(), CmdError> {
        let Some(p) = self.paragraph else { return Ok(()) };
        p.validate(&self.role).map_err(|e| CmdError::Params(e.to_string()))?;
        if ROLES.iter().any(|&(name, _, kind)| name == self.role && kind == StyleKind::Character) {
            return Err(CmdError::Params(format!("styles.{}.paragraph cannot be used on a character style", self.role)));
        }
        if self.current_paragraph.map(normalize) != self.style_id.as_deref().map(|id| current(s, id)) {
            return Err(CmdError::Params(format!("paragraph formatting changed for {:?}, preview the guide again", self.role)));
        }
        Ok(())
    }
}

pub(super) fn apply(dest: &mut ParaProps, paragraph: Paragraph) {
    let p = normalize(paragraph);
    if let Some(a) = p.alignment {
        dest.align = Some(match a {
            Alignment::Left => Align::Left,
            Alignment::Center => Align::Center,
            Alignment::Right => Align::Right,
            Alignment::Justify => Align::Justify,
            Alignment::Distribute => Align::Distribute,
        });
    }
    if let Some(l) = p.line_spacing {
        dest.line_spacing = Some(match l {
            LineSpacing::Multiple(v) => DocLine::Multiple(v as f32),
            LineSpacing::Exactly(v) => DocLine::Exactly(v as f32),
            LineSpacing::AtLeast(v) => DocLine::AtLeast(v as f32),
        });
    }
    if let Some(n) = p.space_before_pt {
        dest.space_before = Some(n as f32);
        dest.space_before_auto = Some(false);
    }
    if let Some(n) = p.space_after_pt {
        dest.space_after = Some(n as f32);
        dest.space_after_auto = Some(false);
    }
    if let Some(n) = p.left_indent_pt {
        dest.indent_left = Some(n as f32);
    }
    if let Some(n) = p.right_indent_pt {
        dest.indent_right = Some(n as f32);
    }
    let first = p.first_line_indent_pt.or_else(|| p.hanging_indent_pt.map(|n| -n));
    if let Some(n) = first {
        dest.indent_first = Some(n as f32);
    }
    dest.cancel_char_indents(p.left_indent_pt.is_some(), p.right_indent_pt.is_some(), first.is_some());
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn snapshot(source: &ParaProps, role: &str, omitted: &mut Vec<String>) -> Paragraph {
    let mut p = Paragraph::default();
    p.alignment = source.align.map(alignment);
    p.line_spacing = source.line_spacing.map(spacing);
    let mut include = |key: &str, value: Option<f32>, conflicting: bool| {
        if conflicting {
            omitted.push(format!("{role}.{key}"));
            None
        } else {
            value.map(|v| points(v.into()))
        }
    };
    p.space_before_pt = include("spaceBeforePt", source.space_before, source.space_before_auto == Some(true));
    p.space_after_pt = include("spaceAfterPt", source.space_after, source.space_after_auto == Some(true));
    p.left_indent_pt = include("leftIndentPt", source.indent_left, source.indent_left_chars.unwrap_or_default() != 0.0);
    p.right_indent_pt = include("rightIndentPt", source.indent_right, source.indent_right_chars.unwrap_or_default() != 0.0);
    if let Some(v) = include("firstLineIndentPt", source.indent_first, source.indent_first_chars.unwrap_or_default() != 0.0) {
        first_indent(&mut p, v as f32);
    }
    p
}
