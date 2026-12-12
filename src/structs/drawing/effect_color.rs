//! The color of an effect (`a:glow`, `a:outerShdw`): one of those its
//! struct models, or one it keeps as read (`a:sysClr`, `a:hslClr`,
//! `a:scrgbClr`).

use super::{
    PresetColor,
    RgbColorModelHex,
    SchemeColor,
};
use crate::tree::{
    Tree,
    Unknown,
};

/// The colors an effect's struct keeps as read.
const KEPT: [&str; 3] = ["a:sysClr", "a:hslClr", "a:scrgbClr"];

/// The color of an effect, to change it.
pub(crate) struct EffectColor<'a> {
    pub(crate) preset:  &'a mut Option<Box<PresetColor>>,
    pub(crate) scheme:  &'a mut Option<Box<SchemeColor>>,
    pub(crate) rgb:     &'a mut Option<Box<RgbColorModelHex>>,
    pub(crate) unknown: &'a mut Unknown,
}

/// The alphas of a color kept as read.
fn kept_alphas(tree: &Tree) -> Vec<crate::tree::Node> {
    tree.document_element().map_or_else(Vec::new, |top| {
        tree.child_elements(top)
            .filter(|&n| tree.local_name(n) == Some("alpha"))
            .collect()
    })
}

impl EffectColor<'_> {
    /// The color kept as read, when the effect has one.
    fn kept(&mut self) -> Option<&mut Tree> {
        self.unknown.children_mut().find(|t| {
            t.document_element()
                .is_some_and(|e| KEPT.iter().any(|k| t.is(e, k)))
        })
    }

    /// The alpha of the color (`a:alpha/@val`, as written).
    fn alpha(&mut self) -> Option<String> {
        if let Some(c) = &*self.preset {
            return c.alpha().map(|a| a.val().to_string());
        }
        if let Some(c) = &*self.scheme {
            return c.alpha().map(|a| a.val().to_string());
        }
        if let Some(c) = &*self.rgb {
            return c.alpha().map(|a| a.val().to_string());
        }
        let tree = self.kept()?;
        let first = *kept_alphas(tree).first()?;
        tree.attribute(first, "val").map(str::to_string)
    }

    /// The color changed: `color` (`RRGGBB`) in place of the one it has,
    /// or, `None`, the one it has with its other transforms (black when it
    /// has none); with the alpha `alpha` (`Some(None)`: opaque), or, `None`,
    /// the one it has. The alpha is written after the other transforms.
    // The alpha has three states (kept, opaque, a value), which the callers
    // get as they are from mapping an optional transparency.
    #[allow(clippy::option_option)]
    pub(crate) fn recolor(&mut self, color: Option<&str>, alpha: Option<Option<String>>) {
        let alpha = match alpha {
            Some(a) => a,
            None => self.alpha(),
        };
        let number = alpha.as_deref().and_then(|a| a.parse::<i32>().ok());
        if let Some(color) = color {
            *self.preset = None;
            *self.scheme = None;
            for name in KEPT {
                self.unknown.remove_children(name);
            }
            let mut rgb = RgbColorModelHex::default();
            rgb.set_val(color);
            rgb.set_alpha_last(number);
            *self.rgb = Some(Box::new(rgb));
        } else if let Some(c) = self.preset {
            c.set_alpha_last(alpha.as_deref());
        } else if let Some(c) = self.scheme {
            c.set_alpha_last(number);
        } else if let Some(c) = self.rgb {
            c.set_alpha_last(number);
        } else if let Some(tree) = self.kept() {
            for a in kept_alphas(tree) {
                tree.remove(a);
            }
            if let (Some(top), Some(v)) = (tree.document_element(), alpha) {
                let a = tree.new_element("a:alpha");
                tree.set_attribute(a, "val", v);
                tree.append(top, a);
            }
        } else {
            let mut black = PresetColor::default();
            black.set_val("black");
            black.set_alpha_last(alpha.as_deref());
            *self.preset = Some(Box::new(black));
        }
    }
}
