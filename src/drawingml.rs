//! Reading the drawings of a workbook from its parts, for programs that draw
//! them (as HTML/SVG, in print layouts and previews) rather than keep them:
//! what is shared by xljs (its printing of sheets) and RAS (its view of a
//! workbook). The parts are read as trees ([`crate::tree::Tree::read`],
//! looked at by local name: [`crate::tree::Element`]) from the file
//! itself, as the structs of this crate leave out much of what drawings
//! hold.
//!
//! - [`geometry`]: the preset shapes, the text warps of `WordArt` and freeforms
//!   as SVG paths.
//! - [`color`]: the colours of `DrawingML` (theme, modifiers, fills, shape
//!   styles).
//! - [`anchor`]: where an object is on its sheet (its anchor) and its
//!   transform.
//! - [`chart`]: the automatic colours of a chart's series and the data of a
//!   series as the chart part holds it.
//! - [`package`]: the relationships between the parts.
//! - [`sizes`]: the sizes of the columns and rows of a sheet in pixels, and the
//!   markers of anchors at points of it.
//! - [`controls`]: the form controls and `ActiveX` controls of a sheet, what
//!   they show and the cells they are linked to.

pub mod anchor;
pub mod chart;
pub mod chart_spec;
pub mod color;
pub mod controls;
pub mod geometry;
pub mod model;
pub mod package;
pub mod sizes;

/// EMU in a point.
pub const EMU_PT: f64 = 12700.0;
/// EMU in a pixel (at 96 dpi).
pub const EMU_PX: f64 = 9525.0;
