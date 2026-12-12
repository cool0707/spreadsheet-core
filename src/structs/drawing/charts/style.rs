// c:style


use super::super::super::ByteValue;

#[derive(Default, Debug)]
pub struct Style {
    val: ByteValue,
}

impl Style {
    #[must_use]
    pub fn val(&self) -> u8 {
        self.val.value()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use val()")]
    pub fn get_val(&self) -> u8 {
        self.val()
    }

    pub fn set_val(&mut self, value: u8) -> &mut Style {
        self.val.set_value(value);
        self
    }
}
