use std::fmt;

use super::{
    RichText,
    Text,
};
use crate::CellErrorType;
use gridcraft_core::CellError;

#[derive(Clone, Debug, PartialEq, PartialOrd, Default)]
pub enum CellRawValue {
    /// Text. Cells read from one shared string of a file hold the same
    /// allocation, and a reader that keeps the text (a formula engine) can
    /// share it too.
    String(std::sync::Arc<str>),
    RichText(RichText),
    Numeric(f64),
    Bool(bool),
    Error(CellErrorType),
    /// A result of a calculation that is an error a file has no value for
    /// (`#SPILL!`, `#CALC!`, a circular reference...). The cell is written
    /// as what a file holds for it ([`Self::saved`]), which is also what it
    /// reads as text ([`Self::to_string`]) and as a type
    /// ([`Self::data_type`]); a file read never has one.
    CalcError(CellError),
    #[default]
    Empty,
}
impl fmt::Display for CellRawValue {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::String(v) => write!(f, "{v}"),
            Self::RichText(v) => write!(f, "{}", v.text()),
            Self::Numeric(v) => write!(f, "{v}"),
            Self::Bool(v) => write!(f, "{}", if *v { "TRUE" } else { "FALSE" }),
            Self::Error(e) => write!(f, "{e}"),
            Self::CalcError(_) => self.saved().fmt(f),
            Self::Empty => write!(f, ""),
        }
    }
}

impl CellRawValue {
    #[inline]
    #[must_use]
    pub fn data_type(&self) -> &str {
        match self {
            Self::String(_) | Self::RichText(_) => "s",
            Self::Numeric(_) => "n",
            Self::Bool(_) => "b",
            Self::Error(_) => "e",
            Self::CalcError(CellError::Circ) => "n",
            Self::CalcError(_) => "e",
            Self::Empty => "",
        }
    }

    /// The value for an error of a calculation: the error itself when a file
    /// holds it (the errors of Excel 2007), else [`Self::CalcError`].
    #[inline]
    #[must_use]
    pub fn of_error(e: CellError) -> Self {
        match e {
            CellError::Null => Self::Error(CellErrorType::Null),
            CellError::Div0 => Self::Error(CellErrorType::Div0),
            CellError::Value => Self::Error(CellErrorType::Value),
            CellError::Ref => Self::Error(CellErrorType::Ref),
            CellError::Name => Self::Error(CellErrorType::Name),
            CellError::Num => Self::Error(CellErrorType::Num),
            CellError::NA => Self::Error(CellErrorType::NA),
            e => Self::CalcError(e),
        }
    }

    /// The error of a calculation a file has no value for, when the cell
    /// holds one.
    #[inline]
    #[must_use]
    pub fn calc_error(&self) -> Option<CellError> {
        match self {
            Self::CalcError(e) => Some(*e),
            _ => None,
        }
    }

    /// What a file holds for the value: itself, but for an error a file has
    /// no value for ([`Self::CalcError`]), which is saved as 0 when it is a
    /// circular reference (as Excel shows and saves one), as `#N/A` when it
    /// is `#GETTING_DATA`, and as `#VALUE!` otherwise.
    #[must_use]
    pub fn saved(&self) -> std::borrow::Cow<'_, Self> {
        std::borrow::Cow::Owned(match self {
            Self::CalcError(CellError::Circ) => Self::Numeric(0.0),
            Self::CalcError(CellError::GettingData) => Self::Error(CellErrorType::NA),
            Self::CalcError(_) => Self::Error(CellErrorType::Value),
            _ => return std::borrow::Cow::Borrowed(self),
        })
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use data_type()")]
    pub fn get_data_type(&self) -> &str {
        self.data_type()
    }

    #[inline]
    pub(crate) fn text(&self) -> Option<Text> {
        match self {
            Self::String(_) | // _
            Self::Numeric(_) | // _
            Self::Bool(_) => {
                let mut text = Text::default();
                text.set_value(self.to_string());
                Some(text)
            }
            _ => None,
        }
    }

    #[inline]
    pub(crate) fn number(&self) -> Option<f64> {
        match self {
            Self::Numeric(number) => Some(*number),
            Self::CalcError(CellError::Circ) => Some(0.0),
            _ => None,
        }
    }

    #[inline]
    #[must_use]
    pub fn rich_text(&self) -> Option<RichText> {
        match self {
            Self::RichText(v) => Some(v.clone()),
            _ => None,
        }
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use rich_text()")]
    pub fn get_rich_text(&self) -> Option<RichText> {
        self.rich_text()
    }

    #[inline]
    #[must_use]
    pub fn is_error(&self) -> bool {
        matches!(self.saved().as_ref(), CellRawValue::Error(_))
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        matches!(*self, CellRawValue::Empty)
    }
}
