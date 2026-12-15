//! Formula text conversion between the model (canonical text, no `=`) and files (`_xlfn.`
//! prefixes for newer functions). The conversion itself is in [`gridcraft_formula::file`]; this
//! adds the one for a [`Formula`].

use gridcraft_model::Formula;

pub use gridcraft_formula::file::{expr_from_file, from_file, text_to_file};

/// Formula text for a file.
pub fn to_file(f: &Formula) -> String {
    match f.expr_arc() {
        Some(e) => gridcraft_formula::file::print_file(&e),
        None => f.text.clone(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn xlsx_long_text_is_written_as_short_quoted_literals() {
        let first = "a".repeat(254);
        let rest = "😀\"last";
        let input = format!("LEN(\"{first}{}\")", rest.replace('"', "\"\""));
        let expected = format!("LEN((\"{first}\"&\"😀\"\"last\"))");
        assert_eq!(to_file(&Formula::new(&input)), expected);
        assert_eq!(text_to_file(&input), expected);
    }
    use super::*;
    use gridcraft_formula::Expr;
    use gridcraft_formula::file::expr_to_file;

    /// Formulas without a file spelling skip the rewrite; the text must be what it would give.
    #[test]
    fn plain_formulas_print_as_the_rewrite_would() {
        for text in [
            "SUM(A1:B2)*2",
            "A1&\"x\"\"y\"",
            "Sheet2!$A$1+'My Sheet'!C:C-$3:4",
            "IF(A1>0,{1,2;3,4},-B$2%)",
            "Sheet1:Sheet3!A1",
            "INDEX(A:A,1):B5",
            "Total*2",
            "XLOOKUP(1,A:A,B:B)",
            "LET(x,1,x)",
            "LAMBDA(a,a)(1)",
            "A1#",
            "@A1:A2",
            "SUM(A1:.B3)",
            "T[@C]",
        ] {
            let f = Formula::new(text);
            assert_eq!(to_file(&f), expr_to_file(f.expr().unwrap()), "{text}");
        }
    }

    /// The fast path in [`to_file`] skips the rewrite on a list of what triggers it. Run both paths
    /// over every registered function, alone, nested and next to every operator, so a function or
    /// rewrite added later without updating [`needs_file_spelling`] fails here.
    #[test]
    fn every_registered_function_prints_as_the_rewrite_would() {
        let shapes = [
            "{}",
            "1+{}",
            "-{}%",
            "SUM({},A1:B2)",
            "IF(A1,{},Sheet2!$C$3)",
            "LET(x,{},x)",
            "LAMBDA(a,{})(1)",
            "@{}",
            "{}&A1#",
            "{}+SUM(A1:.B3)",
            "{}+T[@C]",
            "{}+T[[#All],[C]]",
            "({})*{{1,2;3,4}}",
            "{}:B5 C1:D2",
            "{}+My Sheet!A:A+Total",
        ];
        let mut checked = 0;
        for spec in gridcraft_functions::all() {
            let n = spec.min_args.max(1).min(spec.max_args).min(4);
            let args = ["A1", "B2:C3", "1", "\"x\""]
                .get(..n)
                .unwrap_or_default()
                .join(",");
            let call = format!("{}({args})", spec.name);
            for shape in shapes {
                let text = shape
                    .replace("{}", &call)
                    .replace("{{", "{")
                    .replace("}}", "}");
                let f = Formula::new(&text);
                let Some(e) = f.expr() else { continue };
                assert_eq!(to_file(&f), expr_to_file(e), "{text}");
                checked += 1;
            }
        }
        assert!(
            checked > gridcraft_functions::all().len() * 10,
            "only {checked} formulas parsed"
        );
    }

    /// NETWORKDAYS.INTL and WORKDAY.INTL are in the file format's own function list: saved without
    /// `_xlfn.` (LibreOffice gives #NAME? for the prefixed spelling), and the prefixed spelling of a
    /// file written by an older version still reads (#3517, #2775).
    #[test]
    fn intl_day_functions_are_saved_without_the_prefix() {
        let f = Formula::new(
            "NETWORKDAYS.INTL(DATE(2026,1,5),DATE(2026,1,9),1)+WORKDAY.INTL(DATE(2026,1,5),3,1)",
        );
        assert_eq!(
            to_file(&f),
            "NETWORKDAYS.INTL(DATE(2026,1,5),DATE(2026,1,9),1)+WORKDAY.INTL(DATE(2026,1,5),3,1)"
        );
        assert_eq!(
            text_to_file("=WORKDAY.INTL(A1,3,1)"),
            "WORKDAY.INTL(A1,3,1)"
        );
        assert_eq!(
            from_file("_xlfn.NETWORKDAYS.INTL(A1,B1,1)+_xlfn.WORKDAY.INTL(A1,3,1)"),
            "NETWORKDAYS.INTL(A1,B1,1)+WORKDAY.INTL(A1,3,1)"
        );
        assert_eq!(
            from_file("NETWORKDAYS.INTL(A1,B1,1)"),
            "NETWORKDAYS.INTL(A1,B1,1)"
        );
    }

    #[test]
    fn spill_references() {
        assert_eq!(
            to_file(&Formula::new("SUM(Sheet1!$D$1#)+B2#")),
            "SUM(_xlfn.ANCHORARRAY(Sheet1!$D$1))+_xlfn.ANCHORARRAY(B2)"
        );
        assert_eq!(
            text_to_file("=Sheet1!$D$1#"),
            "_xlfn.ANCHORARRAY(Sheet1!$D$1)"
        );
        assert_eq!(
            from_file("SUM(_xlfn.ANCHORARRAY(Sheet1!$D$1))+_xlfn.ANCHORARRAY(B2)"),
            "SUM(Sheet1!$D$1#)+B2#"
        );
        // Found by the command-sequence fuzzer: deleting the anchor of `H5#` left `=#REF!` in
        // the workbook but `ANCHORARRAY(#REF!)` in the file, which read back differently.
        let deleted = Formula::from_expr(Expr::Unary(
            gridcraft_formula::UnOp::Spill,
            Box::new(Expr::Error(gridcraft_core::CellError::Ref)),
        ));
        assert_eq!(deleted.text, "#REF!");
        assert_eq!(to_file(&deleted), "#REF!");
    }

    #[test]
    fn implicit_intersection() {
        assert_eq!(
            to_file(&Formula::new("SUM(@A1:A3*B1:B3)")),
            "SUM(_xlfn.SINGLE(A1:A3)*B1:B3)"
        );
        assert_eq!(to_file(&Formula::new("@A1:A3*2")), "_xlfn.SINGLE(A1:A3)*2");
        assert_eq!(
            text_to_file("=@Sheet1!$A$1:$A$3"),
            "_xlfn.SINGLE(Sheet1!$A$1:$A$3)"
        );
        assert_eq!(from_file("_xlfn.SINGLE(A1:A3)*2"), "@A1:A3*2");
        assert_eq!(
            from_file("SUM(_xlfn.SINGLE(A1:A3)*B1:B3)"),
            "SUM(@A1:A3*B1:B3)"
        );
    }

    #[test]
    fn trim_references() {
        assert_eq!(
            to_file(&Formula::new("SUM(A1:.E10)+SUM(Data!A.:A)")),
            "SUM(_xlfn.TRIMRANGE(A1:E10,2,2))+SUM(_xlfn.TRIMRANGE(Data!A:A,1,1))"
        );
        assert_eq!(
            text_to_file("=ROWS(1.:.5)"),
            "ROWS(_xlfn.TRIMRANGE(1:5,3,3))"
        );
        assert_eq!(
            from_file("SUM(_xlfn._TRO_TRAILING(A1:E10))+_xlfn._TRO_ALL($A:$B)"),
            "SUM(A1:.E10)+$A.:.$B"
        );
    }

    #[test]
    fn unbracketed_this_row_column() {
        assert_eq!(
            from_file("Sales[[#This Row],Units]*[[#This Row],Price]"),
            "Sales[@Units]*[@Price]"
        );
    }

    #[test]
    fn this_row_long_form() {
        // `[@Col]` is only Excel's display shorthand; a file holding it is repaired by Excel,
        // which drops the table.
        assert_eq!(
            to_file(&Formula::new("Sales[@Units]*Sales[@[Unit Price]]")),
            "Sales[[#This Row],[Units]]*Sales[[#This Row],[Unit Price]]"
        );
        assert_eq!(
            text_to_file("=[@Units]&COUNTA(Sales[@])"),
            "[[#This Row],[Units]]&COUNTA(Sales[#This Row])"
        );
        assert_eq!(
            text_to_file("=SUM(Sales[Units])+[#Totals]"),
            "SUM(Sales[Units])+[#Totals]"
        );
        for f in [
            "Sales[@Units]*[@[Unit Price]]",
            "Sales[@]",
            "[@[Unit Price]]+1",
        ] {
            let file = to_file(&Formula::new(f));
            assert!(!file.contains("[@"), "{file}");
            assert_eq!(from_file(&file), f);
        }
    }

    #[test]
    fn struct_ref_column_with_bang() {
        // A `!` inside the brackets is part of the column name, not a sheet separator.
        assert_eq!(
            to_file(&Formula::new("SUM(Table1[Done!])")),
            "SUM(Table1[Done!])"
        );
        assert_eq!(
            text_to_file("=Table1[[#This Row],[a!b]]"),
            "Table1[[#This Row],[a!b]]"
        );
        // `Table1[#REF!]` was found by the command-sequence fuzzer (seed 40).
        for text in [
            "SUM(Table1[Done!])",
            "Table1[#REF!]",
            "Table1[@[x!]]",
            "Sheet2!A1+Table1[[#All],[a!b]]",
        ] {
            let f = Formula::new(text);
            assert_eq!(from_file(&to_file(&f)), f.text);
        }
    }

    #[test]
    fn prefixes() {
        assert_eq!(
            to_file(&Formula::new("XLOOKUP(1,A:A,B:B)+SUM(A1)")),
            "_xlfn.XLOOKUP(1,A:A,B:B)+SUM(A1)"
        );
        assert_eq!(
            to_file(&Formula::new("FILTER(A1:A3,B1:B3)")),
            "_xlfn._xlws.FILTER(A1:A3,B1:B3)"
        );
        assert_eq!(from_file("_xlfn.XLOOKUP(1,A:A,B:B)"), "XLOOKUP(1,A:A,B:B)");
        assert_eq!(text_to_file("=IFS(A1>0,1)"), "_xlfn.IFS(A1>0,1)");
        assert_eq!(
            to_file(&Formula::new("REGEXTEST(A1,\"x\")&ENCODEURL(B1)")),
            "_xlfn.REGEXTEST(A1,\"x\")&_xlfn.ENCODEURL(B1)"
        );
        assert_eq!(
            to_file(&Formula::new("GROUPBY(A1:A3,B1:B3,\"SUM\")")),
            "_xlfn.GROUPBY(A1:A3,B1:B3,\"SUM\")"
        );
    }

    #[test]
    fn let_lambda_params() {
        assert_eq!(
            to_file(&Formula::new("LET(x,1,x+1)")),
            "_xlfn.LET(_xlpm.x,1,_xlpm.x+1)"
        );
        assert_eq!(
            to_file(&Formula::new("LET(x,A1*2,y,x+1,x*y)")),
            "_xlfn.LET(_xlpm.x,A1*2,_xlpm.y,_xlpm.x+1,_xlpm.x*_xlpm.y)"
        );
        assert_eq!(
            to_file(&Formula::new("LAMBDA(a,b,a^2+b)(3,4)")),
            "_xlfn.LAMBDA(_xlpm.a,_xlpm.b,_xlpm.a^2+_xlpm.b)(3,4)"
        );
        // A name outside the scope stays a plain defined name.
        assert_eq!(
            to_file(&Formula::new("LET(x,1,x)+x")),
            "_xlfn.LET(_xlpm.x,1,_xlpm.x)+x"
        );
        assert_eq!(from_file("_xlfn.LET(_xlpm.x,1,_xlpm.x+1)"), "LET(x,1,x+1)");
        assert_eq!(
            from_file("_xlfn.LAMBDA(_xlpm.a,_xlpm.a*2)(3)"),
            "LAMBDA(a,a*2)(3)"
        );
        // A LET-bound LAMBDA called by name.
        assert_eq!(
            to_file(&Formula::new("LET(f,LAMBDA(x,x*2),f(3))")),
            "_xlfn.LET(_xlpm.f,_xlfn.LAMBDA(_xlpm.x,_xlpm.x*2),_xlpm.F(3))"
        );
        assert_eq!(
            from_file("_xlfn.LET(_xlpm.f,_xlfn.LAMBDA(_xlpm.x,_xlpm.x*2),_xlpm.f(3))"),
            "LET(f,LAMBDA(x,x*2),F(3))"
        );
    }

    /// A formula read from a file in one parse ([`expr_from_file`]) is the formula of its model
    /// text: the tree and its text, as parsing `from_file` of it gives them.
    #[test]
    fn a_formula_read_in_one_parse_is_that_of_its_model_text() {
        for file in [
            "D2*E2",
            "F2-G2",
            "SUM($A$1:A10)/COUNT(A:A)",
            "IF(AND(A1>0,B1<>\"x\"),-A1%,(B1+1)^2)",
            "Sheet2!A1+'My Sheet'!$B$2:$C$3",
            "{1,2;3,4}*A1:B2",
            "_xlfn.XLOOKUP(1,A:A,B:B)",
            "_xlfn.NETWORKDAYS.INTL(A1,B1,1)+_xlfn.WORKDAY.INTL(A1,3,1)",
            "SUM(_xlfn.ANCHORARRAY(Sheet1!$D$1))+_xlfn.ANCHORARRAY(B2)",
            "_xlfn.SINGLE(A1:A3)*2",
            "SUM(_xlfn.SINGLE(A1:A3)*B1:B3)",
            "SUM(_xlfn._TRO_TRAILING(A1:E10))+_xlfn._TRO_ALL($A:$B)",
            "Sales[[#This Row],Units]*[[#This Row],Price]",
            "SUM(Table1[Done!])",
            "_xlfn.LET(_xlpm.x,1,_xlpm.x+1)",
            "_xlfn.LAMBDA(_xlpm.a,_xlpm.a*2)(3)",
            "_xlfn.LET(_xlpm.f,_xlfn.LAMBDA(_xlpm.x,_xlpm.x*2),_xlpm.f(3))",
            "MyName+#REF!",
        ] {
            let slow = gridcraft_formula::parse(&from_file(file)).ok();
            let fast = expr_from_file(file);
            assert_eq!(fast, slow, "{file}");
            let (fast, slow) = (fast.map(Formula::from_expr), Formula::new(&from_file(file)));
            assert_eq!(fast.map(|f| f.text), Some(slow.text), "{file}");
        }
        assert_eq!(expr_from_file("SUM("), None);
    }
}
