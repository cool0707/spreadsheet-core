// c:tx


use crate::structs::StringValue;

#[derive(Clone, Default, Debug)]
pub struct SeriesText {
    value: StringValue,
}

impl SeriesText {
    #[must_use]
    pub fn value(&self) -> &str {
        self.value.value_str()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use value()")]
    pub fn get_value(&self) -> &str {
        self.value()
    }

    pub fn set_value<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.value.set_value(value);
        self
    }
}
