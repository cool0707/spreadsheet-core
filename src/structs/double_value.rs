#[derive(Clone, Default, Debug, PartialEq, PartialOrd)]
pub struct DoubleValue {
    value: Option<f64>,
}
impl DoubleValue {
    #[inline]
    pub(crate) fn value(&self) -> f64 {
        self.value.unwrap_or(0f64)
    }

    #[inline]
    pub(crate) fn value_string(&self) -> String {
        self.value().to_string()
    }

    #[inline]
    pub(crate) fn set_value(&mut self, value: f64) -> &mut Self {
        self.value = Some(value);
        self
    }

    #[inline]
    pub(crate) fn set_value_string<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.set_value(value.into().parse::<f64>().unwrap_or_default())
    }

    #[inline]
    pub(crate) fn has_value(&self) -> bool {
        self.value.is_some()
    }
}

/// (Values that are equal hash alike: `-0.0` as `0.0`.)
impl std::hash::Hash for DoubleValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.value.map(|v| (v + 0.0).to_bits()).hash(state);
    }
}
