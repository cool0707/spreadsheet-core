#[derive(Clone, Default, Debug)]
pub struct TrueFalseValue {
    value:         Option<bool>,
    value_default: bool,
}
impl TrueFalseValue {
    #[inline]
    pub(crate) fn value(&self) -> bool {
        self.value.unwrap_or(self.value_default)
    }

    #[inline]
    pub(crate) fn value_string(&self) -> &str {
        if self.value() { "t" } else { "f" }
    }

    #[inline]
    pub(crate) fn set_value(&mut self, value: bool) -> &mut Self {
        self.value = Some(value);
        self
    }

    #[inline]
    pub(crate) fn set_value_string<S: Into<String>>(&mut self, value: S) -> &mut Self {
        let value: String = value.into();
        self.set_value(!(value.eq_ignore_ascii_case("f") || value.eq_ignore_ascii_case("false")))
    }

    #[inline]
    pub(crate) fn has_value(&self) -> bool {
        self.value.is_some()
    }
}
