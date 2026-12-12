#[must_use]
pub fn split_address(address: &str) -> (&str, &str) {
    address
        .rsplit_once('!')
        .map_or(("", address), |(sheet_name, range)| {
            (sheet_name.trim_matches(&['\'', '"'][..]), range)
        })
}

#[must_use]
pub fn join_address(sheet_name: &str, address: &str) -> String {
    if sheet_name.is_empty() {
        return address.to_string();
    }
    // (One rule for quoting the name of a sheet: the one formulas are
    // printed with.)
    format!(
        "{}!{address}",
        gridcraft_core::addr::quote_sheet(sheet_name)
    )
}

/// Whether the text is a cell or an area of cells (`A1`, `$A$1:$B$2`), with
/// or without the name of a sheet before it.
///
/// ```rust
/// # use umya_spreadsheet::helper::address::is_address;
/// assert!(is_address("$A1"));
/// assert!(is_address("New Sheet!$H$7:$H$10"));
/// assert!(!is_address("invalid_address"));
/// ```
pub fn is_address<S: AsRef<str>>(input: S) -> bool {
    let input = input.as_ref();
    let area = match input.rsplit_once('!') {
        Some((sheet, area)) => {
            if sheet.is_empty() || sheet.contains([':', '\\', '?', '[', ']', '/', '*']) {
                return false;
            }
            area
        }
        None => input,
    };
    let cell = |s: &str| {
        matches!(
            crate::helper::coordinate::index_from_coordinate(s),
            (Some(_), Some(_), ..)
        )
    };
    match area.split_once(':') {
        Some((a, b)) => cell(a) && cell(b),
        None => cell(area),
    }
}

#[test]
fn split_address_test() {
    assert_eq!(split_address("A1"), ("", "A1"));
    assert_eq!(split_address("A1:B2"), ("", "A1:B2"));
    assert_eq!(split_address("sheet1!A1:B2"), ("sheet1", "A1:B2"));
    assert_eq!(split_address("'she!et1'!A1:B2"), ("she!et1", "A1:B2"));
    assert_eq!(split_address(r#"'she"et1'!A1:B2"#), (r#"she"et1"#, "A1:B2"));
}

#[test]
fn is_address_test() {
    assert!(is_address("A1"));
    assert!(is_address("$A1"));
    assert!(is_address("A$1"));
    assert!(is_address("$A$1"));

    assert!(is_address("A1:B2"));
    assert!(is_address("$A1:B2"));
    assert!(is_address("$A$1:B2"));
    assert!(is_address("$A$1:$B2"));
    assert!(is_address("$A$1:$B$2"));

    assert!(is_address("Sheet1!A1"));
    assert!(is_address("Sheet1!$A1"));
    assert!(is_address("Sheet1!A$1"));
    assert!(is_address("Sheet1!A$1"));

    assert!(is_address("Sheet1!A1:B2"));
    assert!(is_address("Sheet1!$A1:B2"));
    assert!(is_address("Sheet1!$A$1:B2"));
    assert!(is_address("Sheet1!$A$1:$B2"));
    assert!(is_address("Sheet1!$A$1:$B$2"));
    assert!(is_address("New Sheet!$H$7:$H$10"));

    assert!(!is_address("(Sheet1!A1:B2)"));
    assert!(!is_address("Sheet1!A1:"));
    assert!(!is_address("Sheet1!A1:B"));
    assert!(!is_address("Sheet1!A:B2"));
    assert!(!is_address("Sheet1"));
}
