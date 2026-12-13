#[derive(Clone, Default, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub struct BooleanValue {
    value: Option<bool>,
}

impl BooleanValue {
    #[inline]
    pub(crate) fn value(&self) -> bool {
        self.value.unwrap_or(false)
    }

    /// The value, `default` when there is none.
    #[inline]
    pub(crate) fn value_or(&self, default: bool) -> bool {
        self.value.unwrap_or(default)
    }

    #[inline]
    pub(crate) fn value_string(&self) -> &str {
        if self.value() { "1" } else { "0" }
    }

    #[inline]
    pub(crate) fn set_value(&mut self, value: bool) -> &mut Self {
        self.value = Some(value);
        self
    }

    #[inline]
    pub(crate) fn set_value_string<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.set_value(matches!(value.into().as_str(), "true" | "1"))
    }

    #[inline]
    pub(crate) fn remove_value(&mut self) -> &mut Self {
        self.value = None;
        self
    }

    #[inline]
    pub(crate) fn has_value(&self) -> bool {
        self.value.is_some()
    }
}
