#[derive(Default, Debug, Clone)]
pub struct Anchor {
    left_column:   u32,
    left_offset:   u32,
    top_row:       u32,
    top_offset:    u32,
    right_column:  u32,
    right_offset:  u32,
    bottom_row:    u32,
    bottom_offset: u32,
}

impl Anchor {
    #[inline]
    #[must_use]
    pub fn left_column(&self) -> u32 {
        self.left_column
    }

    #[inline]
    pub fn set_left_column(&mut self, value: u32) {
        self.left_column = value;
    }

    #[inline]
    #[must_use]
    pub fn left_offset(&self) -> u32 {
        self.left_offset
    }

    #[inline]
    pub fn set_left_offset(&mut self, value: u32) {
        self.left_offset = value;
    }

    #[inline]
    #[must_use]
    pub fn top_row(&self) -> u32 {
        self.top_row
    }

    #[inline]
    pub fn set_top_row(&mut self, value: u32) {
        self.top_row = value;
    }

    #[inline]
    #[must_use]
    pub fn top_offset(&self) -> u32 {
        self.top_offset
    }

    #[inline]
    pub fn set_top_offset(&mut self, value: u32) {
        self.top_offset = value;
    }

    #[inline]
    #[must_use]
    pub fn right_column(&self) -> u32 {
        self.right_column
    }

    #[inline]
    pub fn set_right_column(&mut self, value: u32) {
        self.right_column = value;
    }

    #[inline]
    #[must_use]
    pub fn right_offset(&self) -> u32 {
        self.right_offset
    }

    #[inline]
    pub fn set_right_offset(&mut self, value: u32) {
        self.right_offset = value;
    }

    #[inline]
    #[must_use]
    pub fn bottom_row(&self) -> u32 {
        self.bottom_row
    }

    #[inline]
    pub fn set_bottom_row(&mut self, value: u32) {
        self.bottom_row = value;
    }

    #[inline]
    #[must_use]
    pub fn bottom_offset(&self) -> u32 {
        self.bottom_offset
    }

    #[inline]
    pub fn set_bottom_offset(&mut self, value: u32) {
        self.bottom_offset = value;
    }
}
