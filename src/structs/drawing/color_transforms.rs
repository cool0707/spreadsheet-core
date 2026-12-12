//! The transforms of a color (`a:lumMod`, `a:alpha`, …): applied in the
//! order they are written, so kept in the order read, with those the model
//! does not read (`a:hueMod`, `a:gamma`, …).

use std::io::Cursor;

use quick_xml::Writer;

/// The transforms the model reads, in the order it writes those it adds.
pub(crate) const NAMES: [&str; 8] = [
    "a:lum", "a:lumMod", "a:lumOff", "a:sat", "a:satMod", "a:shade", "a:alpha", "a:tint",
];

#[derive(Clone, Default, Debug)]
pub(crate) struct Transforms {
    /// The transforms the model reads, as places in [`NAMES`], in the order
    /// read.
    order:              Vec<u8>,
    /// The others.
    pub(crate) unknown: crate::tree::Unknown,
}

impl Transforms {
    /// The place in [`NAMES`] of the transform named `name`.
    pub(crate) fn index(name: &[u8]) -> Option<usize> {
        NAMES.iter().position(|n| n.as_bytes() == name)
    }

    /// The transform `i` of [`NAMES`] was read.
    pub(crate) fn read(&mut self, i: usize) {
        if let Ok(i) = u8::try_from(i) {
            self.order.push(i);
        }
    }

    /// The transform `i` of [`NAMES`] written after all the others the
    /// color has (`has(j)`: whether it has the transform `j`), or, `on`
    /// false, not written any more; the transforms kept as read after it
    /// stay after the one before it.
    pub(crate) fn put_last(&mut self, i: usize, on: bool, has: impl Fn(usize) -> bool) {
        // The transforms as they are written now.
        let mut written: Vec<usize> = Vec::new();
        let order = self.order.iter().map(|&j| usize::from(j));
        for j in order.chain(0..NAMES.len()) {
            if j < NAMES.len() && has(j) && !written.contains(&j) {
                written.push(j);
            }
        }
        if let Some(at) = written.iter().position(|&j| j == i) {
            let before = at.checked_sub(1).map(|b| NAMES[written[b]]);
            self.unknown.replace_after(NAMES[i], before);
            written.remove(at);
        }
        if on {
            written.push(i);
        }
        self.order = written
            .into_iter()
            .filter_map(|j| u8::try_from(j).ok())
            .collect();
    }

    pub(crate) fn has_unknown(&self) -> bool {
        self.unknown.children().next().is_some()
    }

    /// Writes the transforms: `one(writer, i)` writes the transform `i` of
    /// [`NAMES`] when the color has it (and says whether it did). Those
    /// read in the order read; those added after, in the order of
    /// [`NAMES`].
    pub(crate) fn write(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        mut one: impl FnMut(&mut Writer<Cursor<Vec<u8>>>, usize) -> bool,
    ) {
        let mut unknown = self.unknown.writer();
        unknown.start(writer);
        let mut done = [false; NAMES.len()];
        let order = self.order.iter().map(|&i| usize::from(i));
        for i in order.chain(0..NAMES.len()) {
            if i < NAMES.len() && !done[i] && one(writer, i) {
                done[i] = true;
                unknown.after(writer, NAMES[i]);
            }
        }
        unknown.finish(writer);
    }
}
