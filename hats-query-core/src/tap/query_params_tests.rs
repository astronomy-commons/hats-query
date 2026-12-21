//! Unit tests of [`crate::tap::query_params`].

use super::*;

fn parse(pairs: &[(&str, &str)]) -> Result<TapQueryParams, TapQueryParamsError> {
    TapQueryParams::from_pairs(pairs.iter().copied())
}

/// Parses the minimal valid query parameters with `extra` ones.
fn parse_with(extra: &[(&str, &str)]) -> Result<TapQueryParams, TapQueryParamsError> {
    let mut pairs = vec![("LANG", "ADQL"), ("QUERY", "SELECT 1")];
    pairs.extend_from_slice(extra);
    parse(&pairs)
}

fn assert_invalid(extra: &[(&str, &str)], name: &str) {
    match parse_with(extra) {
        Err(TapQueryParamsError::Invalid { name: actual, .. }) => assert_eq!(actual, name),
        other => panic!("Expected invalid {name} for {extra:?}, got {other:?}"),
    }
}

#[test]
fn minimal() {
    let params = parse_with(&[]).unwrap();
    assert_eq!(params.lang(), QueryLanguage::Adql);
    assert_eq!(params.query(), "SELECT 1");
    assert_eq!(params.response_format(), ResponseFormat::VotableBinary2);
    assert_eq!(params.maxrec(), None);
    assert_eq!(params.runid(), None);
    assert_eq!(params.uploads().count(), 0);
}

#[test]
fn all_params() {
    let params = parse(&[
        ("LANG", "ADQL-2.1"),
        ("QUERY", "SELECT ra FROM TAP_UPLOAD.t"),
        ("RESPONSEFORMAT", "votable"),
        ("MAXREC", "10"),
        ("RUNID", "My Run"),
        ("UPLOAD", "t,https://example.com/t.xml"),
    ])
    .unwrap();
    assert_eq!(params.lang(), QueryLanguage::Adql);
    assert_eq!(params.query(), "SELECT ra FROM TAP_UPLOAD.t");
    assert_eq!(params.response_format(), ResponseFormat::VotableBinary2);
    assert_eq!(params.maxrec(), Some(10));
    assert_eq!(params.runid(), Some("My Run"));
    assert_eq!(params.uploads().count(), 1);
}

#[test]
fn builder_setters() {
    let mut builder = TapQueryParamsBuilder::default();
    builder.lang(QueryLanguage::Adql).unwrap();
    builder.query("SELECT 1".to_owned()).unwrap();
    builder.maxrec(5).unwrap();
    builder.upload("t,param:t".parse().unwrap()).unwrap();
    let params = builder.build().unwrap();
    assert_eq!(
        params,
        parse_with(&[("MAXREC", "5"), ("UPLOAD", "t,param:t")]).unwrap()
    );
}

#[test]
fn builder_rejects_repeated_setter() {
    let mut builder = TapQueryParamsBuilder::default();
    builder.maxrec(1).unwrap();
    assert_eq!(
        builder.maxrec(2).unwrap_err(),
        TapQueryParamsError::Repeated { name: "MAXREC" }
    );
}

#[test]
fn names_are_case_insensitive() {
    let params = parse(&[("lang", "ADQL"), ("Query", "SELECT 1"), ("maxRec", "0")]).unwrap();
    assert_eq!(params.query(), "SELECT 1");
    assert_eq!(params.maxrec(), Some(0));
}

#[test]
fn unknown_params_ignored() {
    assert!(parse_with(&[("FOO", "bar"), ("PHASE", "RUN")]).is_ok());
}

/// REQUEST and VERSION are removed in TAP 1.1, so ignored with any values.
#[test]
fn removed_params_ignored() {
    assert!(
        parse_with(&[
            ("REQUEST", "doQuery"),
            ("REQUEST", "getCapabilities"),
            ("VERSION", "1.0")
        ])
        .is_ok()
    );
}

#[test]
fn missing_lang() {
    assert_eq!(
        parse(&[("QUERY", "SELECT 1")]),
        Err(TapQueryParamsError::Missing { name: "LANG" })
    );
}

#[test]
fn missing_query() {
    let error = parse(&[("LANG", "ADQL")]).unwrap_err();
    assert_eq!(error, TapQueryParamsError::Missing { name: "QUERY" });
    assert_eq!(error.to_string(), "Parameter QUERY is required");
}

#[test]
fn repeated_query() {
    let error = parse_with(&[("query", "SELECT 2")]).unwrap_err();
    assert_eq!(error, TapQueryParamsError::Repeated { name: "QUERY" });
    assert_eq!(
        error.to_string(),
        "Parameter QUERY is given more than once, but takes a single value"
    );
}

#[test]
fn format_and_responseformat_together() {
    assert_eq!(
        parse_with(&[("FORMAT", "votable"), ("RESPONSEFORMAT", "votable")]),
        Err(TapQueryParamsError::Repeated {
            name: "RESPONSEFORMAT (or its synonym FORMAT)"
        })
    );
}

#[test]
fn lang_values() {
    for lang in ["ADQL", "ADQL-2.1"] {
        let params = parse(&[("LANG", lang), ("QUERY", "SELECT 1")]).unwrap();
        assert_eq!(params.lang(), QueryLanguage::Adql);
    }
    for lang in ["adql", "ADQL-2.0", "ADQL-3.0", "SQL", ""] {
        let error = parse(&[("LANG", lang), ("QUERY", "SELECT 1")]).unwrap_err();
        assert!(
            matches!(error, TapQueryParamsError::Invalid { name: "LANG", .. }),
            "{lang}: {error:?}"
        );
    }
}

#[test]
fn blank_query() {
    for query in ["", "  \n"] {
        let error = parse(&[("LANG", "ADQL"), ("QUERY", query)]).unwrap_err();
        assert!(matches!(
            error,
            TapQueryParamsError::Invalid { name: "QUERY", .. }
        ));
    }
}

#[test]
fn response_format_values() {
    for format in [
        "votable",
        "application/x-votable+xml",
        "text/xml",
        "Application/X-VOTable+XML",
        "application/x-votable+xml;serialization=BINARY2",
        "text/xml; serialization=BINARY2",
        "Application/X-VOTable+XML; Serialization=\"BINARY2\"",
        "application/x-votable+xml;",
        "text/xml;charset=UTF-8",
        "application/x-votable+xml; charset=utf-8; serialization=BINARY2",
    ] {
        for name in ["RESPONSEFORMAT", "FORMAT", "format"] {
            let params = parse_with(&[(name, format)]).unwrap();
            assert_eq!(params.response_format(), ResponseFormat::VotableBinary2);
        }
    }
    for format in [
        "VOTable",
        "csv",
        "application/x-votable+xml;serialization=TABLEDATA",
        // MIME parameter values are case-sensitive
        "application/x-votable+xml;serialization=binary2",
        "application/x-votable+xml;content=datalink",
        "text/xml;charset=ISO-8859-1",
        " text/xml",
        "",
    ] {
        assert_invalid(&[("RESPONSEFORMAT", format)], "RESPONSEFORMAT");
    }
    // Errors name the DALI parameter, FORMAT is its equivalent
    assert_invalid(&[("FORMAT", "csv")], "RESPONSEFORMAT");
}

#[test]
fn maxrec_values() {
    assert_eq!(parse_with(&[("MAXREC", "0")]).unwrap().maxrec(), Some(0));
    for maxrec in ["-1", "1.5", "ten", " 1", ""] {
        assert_invalid(&[("MAXREC", maxrec)], "MAXREC");
    }
    let error = parse_with(&[("MAXREC", "-1")]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Parameter MAXREC has invalid value '-1', expected a non-negative integer"
    );
}

#[test]
fn runid_values() {
    assert_eq!(parse_with(&[("RUNID", "")]).unwrap().runid(), Some(""));
    assert_eq!(
        parse_with(&[("runid", "Run #1")]).unwrap().runid(),
        Some("Run #1")
    );
    let longest = "й".repeat(64);
    assert_eq!(
        parse_with(&[("RUNID", &longest)]).unwrap().runid(),
        Some(longest.as_str())
    );
    assert_invalid(&[("RUNID", &"й".repeat(65))], "RUNID");
}

#[test]
fn upload_values() {
    let params = parse_with(&[
        ("UPLOAD", "d,HTTPS://example.com/d.xml"),
        ("upload", "b_2,param:b"),
        ("Upload", "C,vos://example.com!vospace/c.xml"),
        ("UPLOAD", "a,http://example.com/a.xml?x=1,2"),
        ("UPLOAD", "e,s3://bucket/e.parquet"),
    ])
    .unwrap();
    let uploads: Vec<_> = params
        .uploads()
        .map(|upload| (upload.table_name(), upload.source().clone()))
        .collect();
    assert_eq!(
        uploads,
        [
            (
                "a",
                UploadSource::Url(Url::parse("http://example.com/a.xml?x=1,2").unwrap())
            ),
            ("b_2", UploadSource::Inline("b".to_owned())),
            (
                "C",
                UploadSource::VoSpace("vos://example.com!vospace/c.xml".to_owned())
            ),
            (
                "d",
                UploadSource::Url(Url::parse("https://example.com/d.xml").unwrap())
            ),
            (
                "e",
                UploadSource::Url(Url::parse("s3://bucket/e.parquet").unwrap())
            ),
        ]
    );
}

/// TAP 1.0 form with several tables in one UPLOAD value.
#[test]
fn several_uploads_in_one_value() {
    let params = parse_with(&[
        ("UPLOAD", "a,param:a;b,http://example.com/b.xml"),
        ("UPLOAD", "c,param:c"),
    ])
    .unwrap();
    let names: Vec<_> = params.uploads().map(Upload::table_name).collect();
    assert_eq!(names, ["a", "b", "c"]);
    assert_eq!(
        parse_with(&[("UPLOAD", "a,param:a;b,param:a")]).unwrap(),
        parse_with(&[("UPLOAD", "a,param:a"), ("UPLOAD", "b,param:a")]).unwrap()
    );
}

#[test]
fn upload_order_does_not_matter() {
    let a = ("UPLOAD", "a,param:a");
    let b = ("UPLOAD", "b,param:b");
    assert_eq!(parse_with(&[a, b]).unwrap(), parse_with(&[b, a]).unwrap());
}

#[test]
fn invalid_uploads() {
    for upload in [
        "t",
        "t,",
        ",http://example.com/t.xml",
        "1t,http://example.com/t.xml",
        "_t,http://example.com/t.xml",
        "t-1,http://example.com/t.xml",
        "s.t,http://example.com/t.xml",
        "select,http://example.com/t.xml",
        "Size,param:t",
        "t,example.com/t.xml",
        "t,http://",
        "t,param:",
        "t,vos:",
        "t, http://example.com/t.xml",
        "t,http://example.com/t.xml ",
        "t ,http://example.com/t.xml",
        "a,param:a;",
        "a,param:a;;b,param:b",
    ] {
        assert_invalid(&[("UPLOAD", upload)], "UPLOAD");
    }
}

#[test]
fn duplicate_upload_names() {
    let error = parse_with(&[("UPLOAD", "t,param:a"), ("UPLOAD", "T,param:b")]).unwrap_err();
    assert_eq!(
        error,
        TapQueryParamsError::DuplicateUpload {
            table: "T".to_owned()
        }
    );
}
