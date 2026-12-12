use std::fmt;

use super::{
    ColumnReference,
    RowReference,
};
use crate::{
    helper::coordinate::{
        coordinate_from_index_with_lock,
        index_from_coordinate,
    },
};

#[derive(Clone, Default, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Coordinate {
    column: ColumnReference,
    row:    RowReference,
}

impl fmt::Display for Coordinate {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{}",
            coordinate_from_index_with_lock(
                self.column.num(),
                self.row.num(),
                self.column.is_lock(),
                self.row.is_lock(),
            )
        )
    }
}

impl Coordinate {
    #[inline]
    #[must_use]
    pub fn col_num(&self) -> u32 {
        self.column.num()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use col_num()")]
    pub fn get_col_num(&self) -> u32 {
        self.col_num()
    }

    #[inline]
    pub fn set_col_num(&mut self, value: u32) -> &mut Self {
        self.column.set_num(value);
        self
    }

    #[inline]
    pub(crate) fn offset_col_num(&mut self, value: i32) -> &mut Self {
        self.column.offset_num(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn row_num(&self) -> u32 {
        self.row.num()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use row_num()")]
    pub fn get_row_num(&self) -> u32 {
        self.row_num()
    }

    #[inline]
    pub fn set_row_num(&mut self, value: u32) -> &mut Self {
        self.row.set_num(value);
        self
    }

    #[inline]
    pub(crate) fn offset_row_num(&mut self, value: i32) -> &mut Self {
        self.row.offset_num(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn is_lock_col(&self) -> bool {
        self.column.is_lock()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use is_lock_col()")]
    pub fn get_is_lock_col(&self) -> bool {
        self.is_lock_col()
    }

    #[inline]
    pub fn set_is_lock_col(&mut self, value: bool) -> &mut Self {
        self.column.set_is_lock(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn is_lock_row(&self) -> bool {
        self.row.is_lock()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use is_lock_row()")]
    pub fn get_is_lock_row(&self) -> bool {
        self.is_lock_row()
    }

    #[inline]
    pub fn set_is_lock_row(&mut self, value: bool) -> &mut Self {
        self.row.set_is_lock(value);
        self
    }

    /// Change coordinates
    /// Formula is not updated.
    #[inline]
    pub fn set_coordinate<S: AsRef<str>>(&mut self, value: S) -> &mut Self {
        let (c, r, cl, rl) = index_from_coordinate(value.as_ref());

        self.column.set_num(c.unwrap());
        self.row.set_num(r.unwrap());
        self.column.set_is_lock(cl.unwrap());
        self.row.set_is_lock(rl.unwrap());

        self
    }

    #[inline]
    #[must_use]
    pub fn get_coordinate(&self) -> String {
        coordinate_from_index_with_lock(
            self.column.num(),
            self.row.num(),
            self.column.is_lock(),
            self.row.is_lock(),
        )
    }
}
impl Coordinate {
    /// Moves it with the rows or columns inserted or removed.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.column.shift_lines(edit);
        self.row.shift_lines(edit);
    }

    /// Whether it goes with the rows or columns removed.
    pub(crate) fn removed_by(&self, edit: &crate::helper::rewrite::LineEdit) -> bool {
        self.column.removed_by(edit) || self.row.removed_by(edit)
    }
}
