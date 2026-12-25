use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::io::{Cursor, Read};

fn files() -> Value {
    json!({
        "attached_context":[
            {"kind":"uploaded_file","entity_id":"one","label":"measurements.xlsx"},
            {"kind":"uploaded_file","entity_id":"two","label":"notes.docx"},
            {"kind":"uploaded_file","entity_id":"three","label":"notes.csv"},
            {"kind":"study","entity_id":"other","metadata":{"content_preview":"private"}}
        ],
        "files":[
            {"id":"one","truncated":false,"sheets":[
                {"name":"Plot","rows":[["Plot","Yield"],["P1",10],["P2","20"],["P3",null],["P4",30]]},
                {"name":"Notes","rows":[["A","A",null],["fixed","repeat",0]]}
            ]},
            {"id":"two","truncated":true,"text":"🌿Δ😀. Notes"},
            {"id":"three","truncated":false,"text":"Plot,Note\nA,\"red, orange\"\nB,\"line 1\nline 2\""}
        ]
    })
}

#[test]
fn discovery_and_fail_closed_inputs() {
    assert_eq!(specs().len(), 7);
    let ctx = files();
    for input in [
        json!({}),
        json!({"file_id":"other"}),
        json!({"file_id":"../../etc/passwd"}),
        json!({"file_id":"one","tenant":"spoofed"}),
    ] {
        assert!(execute("inspect_file", &input, &ctx, None).is_err());
    }
    let inspection = execute("inspect_file", &json!({"file_id":"one"}), &ctx, None)
        .unwrap()
        .output;
    assert_eq!(
        inspection["sheets"][0],
        json!({"name":"Plot","rows":5,"columns":2})
    );
    let mut conflicting = files();
    conflicting["files"][1]["id"] = json!("one");
    assert!(
        execute(
            "read_spreadsheet",
            &json!({"file_id":"one"}),
            &conflicting,
            None
        )
        .is_err()
    );
    let mut malformed = files();
    malformed["files"][0]["sheets"][0]["rows"][1][0] = json!({"unsupported":"object"});
    assert!(
        execute(
            "read_spreadsheet",
            &json!({"file_id":"one"}),
            &malformed,
            None
        )
        .is_err()
    );
}

#[test]
fn pages_quoting_unicode_and_truncation() {
    let ctx = files();
    let page = execute(
        "read_document",
        &json!({"file_id":"two","offset":1,"limit":2}),
        &ctx,
        None,
    )
    .unwrap()
    .output;
    assert_eq!(page["text"], "Δ😀");
    assert_eq!(page["source_truncated"], true);
    let page = execute(
        "read_spreadsheet",
        &json!({"file_id":"notes.csv"}),
        &ctx,
        None,
    )
    .unwrap()
    .output;
    assert_eq!(page["rows"][0]["Note"], "red, orange");
    assert_eq!(page["rows"][1]["Note"], "line 1\nline 2");
    let page = execute(
        "read_spreadsheet",
        &json!({"file_id":"one","sheet":"Notes"}),
        &ctx,
        None,
    )
    .unwrap()
    .output;
    assert_eq!(
        page["rows"][0],
        json!({"A":"fixed","Column 2":"repeat","Column 3":0})
    );
    assert!(
        execute(
            "read_spreadsheet",
            &json!({"file_id":"one","limit":101}),
            &ctx,
            None
        )
        .is_err()
    );
    let page = execute(
        "read_spreadsheet",
        &json!({"file_id":"one","offset":1,"limit":1}),
        &ctx,
        None,
    )
    .unwrap()
    .output;
    assert_eq!(page["truncated"], true);
    assert_eq!(page["rows"][0]["Yield"], "20");
    let summary = execute(
        "calculate_statistics",
        &json!({"column":"Yield"}),
        &ctx,
        Some(&page),
    )
    .unwrap()
    .output;
    assert_eq!(summary["mean"], 20.);
    assert_eq!(summary["truncated"], true);
    assert_eq!(summary["sample_std_dev"], Value::Null);
}

#[test]
fn statistics_use_all_available_rows_and_require_consistent_data() {
    let summary = execute(
        "calculate_statistics",
        &json!({"file_id":"one","column":"Yield"}),
        &files(),
        None,
    )
    .unwrap()
    .output;
    assert_eq!(summary["missing"], 1);
    assert_eq!(summary["count"], 3);
    assert_eq!(summary["sample_std_dev"], 10.);
    assert_eq!(summary["mean"], 20.);
    assert_eq!(summary["median"], 20.);
    assert_eq!(summary["sum"], 60.);
    let summary = execute(
        "calculate_statistics",
        &json!({"values":[1,3,7,9]}),
        &Value::Null,
        None,
    )
    .unwrap()
    .output;
    assert_eq!(summary["median"], 5.);
    let readings = json!([{"value":"7","unit":"g","trait_name":"Mass"},{"value":"9","unit":"g","trait_name":"Mass"}]);
    let measured = execute(
        "calculate_statistics",
        &json!({}),
        &Value::Null,
        Some(&readings),
    )
    .unwrap()
    .output;
    assert_eq!(measured["unit"], "g");
    assert_eq!(measured["trait_name"], "Mass");
    assert_eq!(measured["mean"], 8.);
    for rows in [
        json!([{"value":0,"unit":"g"},{"value":1,"unit":"kg"}]),
        json!([{"value":1,"field_trait_id":"A"},{"value":2,"field_trait_id":"B"}]),
        json!([{"value":"NaN"}]),
        json!([{"value":"not a number"}]),
        json!([{"value":null}]),
        json!([{"value":1e308},{"value":1e308}]),
    ] {
        assert!(
            execute(
                "calculate_statistics",
                &json!({}),
                &Value::Null,
                Some(&rows)
            )
            .is_err()
        );
    }
}

fn artifact(result: ToolResult) -> Vec<u8> {
    let bytes = STANDARD
        .decode(result.artifact.unwrap().data_base64)
        .unwrap();
    assert_eq!(result.output["size_bytes"], bytes.len());
    assert_eq!(result.output["sha256"].as_str().unwrap().len(), 64);
    bytes
}

#[test]
fn exports_keep_untrusted_text_inert() {
    let rows =
        json!([{"sample":"=1+1","value":-4},{"sample":"</text><script>x()</script>","value":2}]);
    let chart = execute(
        "generate_chart",
        &json!({"label_column":"sample"}),
        &Value::Null,
        Some(&rows),
    )
    .unwrap();
    let svg = String::from_utf8(artifact(chart)).unwrap();
    assert!(!svg.contains("<script>"));
    assert!(svg.contains("&lt;script&gt;"));
    assert!(svg.contains(">-4</text>"));
    let report = execute(
        "generate_report",
        &json!({"title":"Study report"}),
        &Value::Null,
        Some(&rows),
    )
    .unwrap();
    let text = String::from_utf8(artifact(report)).unwrap();
    assert!(text.contains("Study report"));
    assert!(text.contains("=1+1"));
    let excel = execute("export_excel", &json!({}), &Value::Null, Some(&rows)).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(artifact(excel))).unwrap();
    let mut sheet = String::new();
    zip.by_name("xl/worksheets/sheet1.xml")
        .unwrap()
        .read_to_string(&mut sheet)
        .unwrap();
    assert!(sheet.contains("<v>-4</v>"));
    assert!(!sheet.contains("<f>"));
    let mut strings = String::new();
    zip.by_name("xl/sharedStrings.xml")
        .unwrap()
        .read_to_string(&mut strings)
        .unwrap();
    assert!(strings.contains("=1+1"));
}

#[test]
fn uses_rows_beyond_preview_and_does_not_reuse_them_in_a_new_request() {
    let mut context = files();
    context["attached_context"][0]["metadata"] =
        json!({"preview_truncated":true,"content_preview":"headers only"});
    let mut rows = vec![json!(["plot", "value"])];
    rows.extend((1..=561).map(|i| json!([format!("plot-{i}"), i])));
    context["files"][0]["sheets"][0]["rows"] = json!(rows);
    let args = json!({"file_id":"one","sheet":"Plot","offset":560});
    let last = execute("read_spreadsheet", &args, &context, None)
        .unwrap()
        .output;
    assert_eq!(last["rows"][0]["plot"], "plot-561");
    assert_eq!(last["total_rows"], 561);
    assert_eq!(last["source_truncated"], false);
    assert!(execute("read_spreadsheet", &args, &Value::Null, Some(&last)).is_err());

    let summary = execute(
        "calculate_statistics",
        &json!({"file_id":"one","column":"value"}),
        &context,
        None,
    )
    .unwrap()
    .output;
    assert_eq!(summary["count"], 561);
    assert_eq!(summary["mean"], 281.);
    let export = execute("export_excel", &json!({}), &context, Some(&summary)).unwrap();
    assert_eq!(export.output["rows"], 1);
    assert_eq!(export.output["source"], "measurements.xlsx / Plot");
}

#[test]
fn excludes_cut_off_csv_values_and_marks_document_reports_partial() {
    let mut context = files();
    context["files"][2]["text"] = json!("plot,value\nA,7\nB,1");
    context["files"][2]["truncated"] = json!(true);
    let summary = execute(
        "calculate_statistics",
        &json!({"file_id":"three"}),
        &context,
        None,
    )
    .unwrap()
    .output;
    assert_eq!(summary["mean"], 7.);
    assert_eq!(summary["truncated"], true);

    let result = execute("generate_report", &json!({"file_id":"two"}), &context, None).unwrap();
    assert_eq!(result.output["source"], "notes.docx");
    assert_eq!(result.output["truncated"], true);
    let text = String::from_utf8(artifact(result)).unwrap();
    assert!(text.contains("Partial input"));
    assert!(text.contains("🌿Δ😀. Notes"));
}

#[test]
fn export_preserves_source_column_order_across_a_tool_chain() {
    let source = json!({
        "attached_context":[{"kind":"uploaded_file","entity_id":"a","label":"plots.csv"}],
        "files":[{"id":"a","text":"Yield,Block,Accession\n7,2,Cotton","truncated":false}]
    });
    let mut page = execute("read_spreadsheet", &json!({}), &source, None)
        .unwrap()
        .output;
    let export = execute("export_excel", &json!({}), &source, Some(&page)).unwrap();
    assert_eq!(
        export.output["columns"],
        json!(["Yield", "Block", "Accession"])
    );
    assert_eq!(
        Table::objects(&page, "previous").unwrap().rows[0],
        vec![json!("7"), json!("2"), json!("Cotton")]
    );
    page["columns"] = json!(["Yield", "Block", "Block"]);
    assert!(Table::objects(&page, "previous").is_err());
}
