//! Pivot tables and their caches, as the model holds them.
//!
//! A pivot cache ([`PivotCache`], `xl/pivotCache/pivotCacheDefinition1.xml`
//! with its records) is the workbook's: the fields of its source (a range of
//! a sheet, a name, a table), the values of each field ([`CacheField`]) and
//! the rows of the source as indexes into them or values
//! ([`RecordValue`]). A pivot table ([`PivotTable`],
//! `xl/pivotTables/pivotTable1.xml`) is a sheet's: which fields of its cache
//! are on its rows, columns, filters and values, which items of them are
//! shown, where it is and how it is laid out. What the model has no type for
//! (formats of parts of the table, calculated items, OLAP hierarchies,
//! extensions) is kept as read ([`crate::tree::Unknown`]).
//!
//! The cells of a pivot table are the sheet's, as Excel writes them: the
//! model lays them out again from the cache ([`PivotTable::layout`]) when
//! the table is made, changed or refreshed
//! ([`crate::Workbook::refresh_pivot_table`],
//! [`crate::Workbook::edit_pivot_table`]).

mod cache;
mod edit;
mod layout;
mod table;
pub(crate) mod xml;

pub use cache::{
    AUTO_REFRESH_EXT_URI,
    AUTO_REFRESH_NS,
    CacheField,
    CacheItem,
    CacheSource,
    PivotCache,
    PivotValue,
    RecordValue,
};
pub use edit::{
    NewPivotTable,
    PivotEdit,
    PivotError,
    PivotFieldPlace,
};
pub use layout::{
    PivotCell,
    PivotCellKind,
    PivotLayout,
};
pub use table::{
    DATA_FIELD,
    DataField,
    DataFunction,
    LineItem,
    PageField,
    PivotAxis,
    PivotField,
    PivotItem,
    PivotLocation,
    PivotStyle,
    PivotTable,
};
