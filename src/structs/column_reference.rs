use crate::helper::coordinate::string_from_column_index;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ColumnReference {
    num:     u32,
    is_lock: bool,
}

impl Default for ColumnReference {
    #[inline]
    fn default() -> Self {
        Self {
            num:     1,
            is_lock: false,
        }
    }
}

impl ColumnReference {
    #[inline]
    #[must_use]
    pub fn num(&self) -> u32 {
        self.num
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use num()")]
    pub fn get_num(&self) -> u32 {
        self.num()
    }

    #[inline]
    pub fn set_num(&mut self, value: u32) -> &mut Self {
        self.num = value;
        self
    }

    #[inline]
    pub(crate) fn offset_num(&mut self, value: i32) -> &mut Self {
        if value > 0 {
            self.plus_num(value.try_into().unwrap());
        }
        if value < 0 {
            self.minus_num((-value).try_into().unwrap());
        }
        self
    }

    #[inline]
    pub(crate) fn plus_num(&mut self, value: u32) -> &mut Self {
        self.num += value;
        self
    }

    #[inline]
    pub(crate) fn minus_num(&mut self, value: u32) -> &mut Self {
        self.num -= value;
        self
    }

    #[inline]
    #[must_use]
    pub fn is_lock(&self) -> bool {
        self.is_lock
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use is_lock()")]
    pub fn get_is_lock(&self) -> bool {
        self.is_lock()
    }

    #[inline]
    pub fn set_is_lock(&mut self, value: bool) -> &mut Self {
        self.is_lock = value;
        self
    }

    #[inline]
    pub fn set_is_lock_usize(&mut self, value: u32) -> &mut Self {
        self.is_lock = value == 1;
        self
    }

    #[inline]
    pub(crate) fn coordinate(&self) -> String {
        format!(
            "{}{}",
            if self.is_lock { "$" } else { "" },
            string_from_column_index(self.num),
        )
    }
}
impl ColumnReference {
    /// Moves it with the rows or columns inserted or removed.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.num = edit.col(self.num);
    }

    /// Whether it goes with the rows or columns removed.
    pub(crate) fn removed_by(&self, edit: &crate::helper::rewrite::LineEdit) -> bool {
        edit.removes_col(self.num)
    }
}
