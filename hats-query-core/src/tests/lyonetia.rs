//! ADQL test queries from the Lyonetia XML files.

use crate::adql::AdqlVersion;
use datafusion::sql::sqlparser::parser::ParserError;
use roxmltree::Document;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub(crate) struct TestCase {
    pub(crate) query: String,
    #[allow(dead_code)] // Used in test report via Debug
    description: String,
    pub(crate) version: AdqlVersion,
    pub(crate) valid: bool,
}

#[derive(Debug)]
pub(crate) struct TestFailure {
    #[allow(dead_code)] // Used in test report via Debug
    result: Result<(), ParserError>,
    case: TestCase,
}

/// Sorted paths of the Lyonetia IVOA XML files
fn get_xml_paths() -> Vec<PathBuf> {
    let ivoa_dir = Path::new(crate::tests::util::WORKSPACE_ROOT)
        .join("test-data/git-submodules/lyonetia/src/adql/ivoa");
    let mut paths: Vec<_> = std::fs::read_dir(&ivoa_dir)
        .expect("Failed to read Lyonetia IVOA directory")
        .map(|entry| {
            let entry = entry.expect("Failed to read Lyonetia IVOA directory entry");
            entry.path()
        })
        .filter(|path| path.extension().filter(|&ext| ext == "xml").is_some())
        .collect();
    assert!(
        !paths.is_empty(),
        "No Lyonetia XML files found in {}, fetch the submodule with `git submodule update --init`",
        ivoa_dir.display()
    );
    paths.sort_unstable();
    paths
}

/// Test cases from a single Lyonetia XML file
fn get_test_cases(path: &Path) -> Vec<TestCase> {
    let text = std::fs::read_to_string(path).expect("Failed to read Lyonetia XML file");
    let doc = Document::parse(&text).expect("Failed to parse Lyonetia XML file");
    doc.descendants()
        .filter(|node| node.has_tag_name("query"))
        .map(|node| {
            let description = node
                .descendants()
                .find(|node| node.has_tag_name("description"))
                .expect("Missing description element")
                .text()
                .expect("Missing description text")
                .to_string();
            let adql_node = node
                .descendants()
                .find(|node| node.has_tag_name("adql"))
                .expect("Missing adql element");
            let query = adql_node
                .text()
                .expect("Missing adql text")
                .trim()
                .to_string();
            let version = match adql_node
                .attribute("version")
                .expect("Missing version attribute")
            {
                "adql-2.0" => AdqlVersion::V2_0,
                "adql-2.1" => AdqlVersion::V2_1,
                other => panic!("Invalid version attribute value: {other}"),
            };
            let valid = match adql_node
                .attribute("valid")
                .expect("Missing valid attribute")
            {
                "true" => true,
                "false" => false,
                other => panic!("Invalid valid attribute value: {}", other),
            };
            TestCase {
                query,
                description,
                version,
                valid,
            }
        })
        .collect()
}

/// Test cases from all Lyonetia IVOA XML files
pub(crate) fn get_all_test_cases() -> Vec<TestCase> {
    get_xml_paths()
        .iter()
        .flat_map(|path| get_test_cases(path))
        .collect()
}

/// Compares the parsing result with the expected validity of the query
pub(crate) fn check_case<T>(
    case: TestCase,
    result: Result<T, ParserError>,
) -> Result<(), TestFailure> {
    match (result, case.valid) {
        // pass, valid as expected
        (Ok(_), true) => Ok(()),
        // pass, invalid as expected
        (Err(_), false) => Ok(()),
        // fail, we mark as invalid, but ADQL query satisfies the standard
        (Err(err), true) => Err(TestFailure {
            result: Err(err),
            case,
        }),
        // fail, we mark as valid, but ADQL query doesn't satisfy the standard
        (Ok(_), false) => Err(TestFailure {
            result: Ok(()),
            case,
        }),
    }
}

/// Prints the pass count and panics if any query failed
pub(crate) fn test_report(results: Vec<Result<(), TestFailure>>) {
    let n_total = results.len();

    let failed = results
        .into_iter()
        .filter_map(|res| res.err())
        .collect::<Vec<_>>();
    eprintln!(
        "Lyonetia test report: {} / {} tests passed",
        n_total - failed.len(),
        n_total
    );

    if !failed.is_empty() {
        println!("Test failures:\n{failed:#?}");
        let queries = failed
            .iter()
            .map(|failure| failure.case.query.as_str())
            .collect::<Vec<_>>();
        panic!(
            "{} of total {} tests failed, see the full report with `cargo test lyonetia -- --nocapture`: {:#?}",
            queries.len(),
            n_total,
            queries
        );
    }
}
