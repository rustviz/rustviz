//! Run over cached full renders with RV3_PROBE_INPUT listing one
//! tab-separated source path and compressed render path per line.
#[allow(dead_code)]
#[path = "common/oracle.rs"]
mod oracle;

#[test]
fn permissions_match_rustc() {
    use std::io::{Read, Write};
    let Some(path) = std::env::var_os("RV3_PROBE_INPUT") else {
        return;
    };
    let mut log = std::fs::File::create(std::env::var_os("RV3_PROBE_OUTPUT").unwrap()).unwrap();
    let mut failures = 0;
    for row in std::fs::read_to_string(path).unwrap().lines() {
        let (file, render) = row.split_once('\t').unwrap();
        let src = std::fs::read_to_string(file).unwrap();
        let mut buf = String::new();
        flate2::read::ZlibDecoder::new(std::fs::File::open(render).unwrap())
            .read_to_string(&mut buf)
            .unwrap();
        let d: serde_json::Value = serde_json::from_str(&buf).unwrap();
        let mut emit = |mut record: serde_json::Value| {
            record["file"] = file.into();
            failures +=
                usize::from(record["verdict"] == "challenge" || record["verdict"] == "error");
            writeln!(log, "{record}").unwrap();
        };
        if std::env::var_os("RV3_PROBE_DRAWING").is_some() {
            let (violations, passes, stats) = oracle::check(
                &src,
                d["timeline_panel"].as_str().unwrap(),
                d["code_panel"].as_str().unwrap(),
            );
            for v in violations {
                emit(
                    serde_json::json!({"verdict":"challenge","kind":v.check,"after":v.line,"mark":v.var,"errors":v.text}),
                );
            }
            emit(serde_json::json!({"tested":stats.tested,"passes":passes}));
            continue;
        }
        if let Err(reason) = oracle::permission::check_permissions(
            &src,
            d["timeline_panel"].as_str().unwrap(),
            d["code_panel"].as_str().unwrap(),
            d["audit"]["records"].as_array().unwrap(),
            &mut emit,
        ) {
            emit(
                serde_json::json!({"verdict":if reason=="hidden source lines"{"skip"}else{"error"},"reason":reason}),
            )
        }
    }
    assert_eq!(failures, 0, "see RV3_PROBE_OUTPUT");
}
