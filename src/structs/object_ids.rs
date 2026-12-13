//! The two numbers that name an object drawn over a sheet, as types: a
//! control is found by the one, an object of the drawing by the other, and
//! a control's mirror in the drawing has both (with the same value, as
//! Excel writes it), so a `u32` would let one pass for the other.

use std::fmt;

/// The number of a shape of a sheet's VML drawing (1025 of
/// `_x0000_s1025`): a form or `ActiveX` control's, an embedded object's, a
/// note's frame's. The sheet names it in `control/@shapeId` and
/// `oleObject/@shapeId`, a mirror of a control in the drawing in
/// `a14:compatExt/@spid`. Unique in the workbook: each sheet's VML drawing
/// numbers its shapes in blocks of 1024 of its own (`o:idmap`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShapeId(pub u32);

/// The id of an object of a sheet's drawing (`cNvPr/@id`): a shape, a
/// picture, a chart's frame, a group or an object in it, a control's
/// mirror (whose id is its control's [`ShapeId`]). Unique in the drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectId(pub u32);

impl fmt::Display for ShapeId {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl fmt::Display for ObjectId {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
