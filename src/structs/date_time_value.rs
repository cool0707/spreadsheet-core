#[derive(Clone, Default, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct DateTimeValue {
    value: Option<Box<str>>,
}
impl DateTimeValue {
    #[inline]
    pub(crate) fn value_str(&self) -> &str {
        self.value.as_deref().unwrap_or("")
    }

    #[inline]
    pub(crate) fn set_value<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.value = Some(value.into().into_boxed_str());
        self
    }

    ///works same as `set_value()` as the value in the struct is already a string
    #[inline]
    pub(crate) fn set_value_string<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.set_value(value.into())
    }

    #[inline]
    pub(crate) fn has_value(&self) -> bool {
        self.value.is_some()
    }
}
