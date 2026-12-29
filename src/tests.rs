use super::*;
#[test]
fn boundaries() -> R<()> {
    for a in ["A1", "AA22", "XFD1048576"] {
        let (r, c) = excel::pos(a)?;
        assert_eq!(excel::addr(c, r), a)
    }
    for a in ["A0", "XFE1", "XFD1048577", "A", "0"] {
        assert!(excel::pos(a).is_err())
    }
    Ok(())
}
#[test]
fn sparse_roundtrip() -> R<()> {
    for n in ["sales", "forecast", "edges"] {
        let db = Connection::open_in_memory()?;
        let b = samples::make(n)?;
        let m = index(&b, &db)?;
        assert_eq!(restore(&db)?, b);
        if n == "edges" {
            assert_eq!(m["sheets"][0]["count"], 12);
            assert_eq!(excel::window(&db, 0, 1048576, 16384, 1, 1)?[0][2], "19");
        }
        if n == "sales" {
            assert_eq!(excel::window(&db, 0, 4, 4, 1, 1)?[0][3], "C4-B4");
        }
    }
    Ok(())
}
#[test]
fn large_axes() -> R<()> {
    let db = Connection::open_in_memory()?;
    let m = index(&samples::make("matrix")?, &db)?;
    assert_eq!(m["sheets"][0]["count"], 112776);
    let evidence = review::map(&db, &m)?.to_string();
    assert!(evidence.len() < 4000);
    assert!(evidence.contains("XFD"));
    assert!(evidence.contains("10005"));
    Ok(())
}
#[test]
fn incomplete_or_overlapping_review_fails() -> R<()> {
    let db = Connection::open_in_memory()?;
    let m = index(&samples::make("sales")?, &db)?;
    let mut result = json!({"summary":"Quarterly sales","regions":[{"sheet":0,"ranges":["A1:G12"],"headers":[],"evidence":"A1"}]});
    review::validate(&db, &m, &mut result)?;
    result["regions"][0]["ranges"] = json!(["A1:G11"]);
    assert!(review::validate(&db, &m, &mut result).is_err());
    result["regions"][0]["ranges"] = json!(["A1:G12", "A1"]);
    assert!(review::validate(&db, &m, &mut result).is_err());
    Ok(())
}

#[test]
#[ignore = "Makes paid OpenAI API requests with synthetic data"]
fn live_samples() -> R<()> {
    dotenvy::dotenv().ok();
    for n in ["sales", "forecast", "edges", "matrix"] {
        let bytes = samples::make(n)?;
        let p = env::temp_dir().join(format!(
            "docir-test-{}-{n}-{}.docir",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let m = import(&bytes, &p)?;
        let db = Connection::open(&p)?;
        assert_eq!(restore(&db)?, bytes);
        let items = m["review"]["regions"].as_array().unwrap();
        let tables = items
            .iter()
            .filter(|r| r["kind"] == "table")
            .collect::<Vec<_>>();
        println!("{n}  {}  {}", m["review"]["summary"], m["review"]["usage"]);
        drop(db);
        fs::remove_file(&p)?;
        match n {
            "sales" => assert!(
                tables.len() >= 2
                    && tables
                        .iter()
                        .any(|t| t["ranges"].as_array().unwrap().len() > 1)
            ),
            "edges" => assert!(
                tables
                    .iter()
                    .any(|t| t["ranges"].to_string().contains("XFD1048576"))
            ),
            "matrix" => assert!(
                tables.len() >= 2
                    && tables
                        .iter()
                        .any(|t| t["ranges"].to_string().contains("XFD2"))
            ),
            "forecast" => assert!(
                items.iter().any(|r| r["sheet"] == 1)
                    && m["review"]["links"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|l| l["relation"] == "adjusts")
            ),
            _ => unreachable!(),
        }
    }
    Ok(())
}
#[test]
fn continuations_preserve_links() -> R<()> {
    let mut graph = json!({"regions":[{"sheet":0,"kind":"table","ranges":["A1:B5"],"headers":["A1:B1"]},{"sheet":0,"kind":"table","ranges":["A9:B10"],"headers":[]},{"sheet":0,"kind":"note"}],"links":[{"from":1,"to":0,"relation":"continues"},{"from":2,"to":1,"relation":"explains"}]});
    review::combine_fragments(&mut graph)?;
    assert_eq!(graph["regions"][0]["ranges"], json!(["A1:B5", "A9:B10"]));
    assert_eq!(
        graph["links"],
        json!([{"from":1,"to":0,"relation":"explains"}])
    );
    Ok(())
}

#[test]
#[ignore = "Paid benchmark. Set BENCH_DIR and build the release CLI first."]
fn compare_models() -> R<()> {
    let dir = std::path::PathBuf::from(env::var("BENCH_DIR")?);
    fs::create_dir(&dir)?;
    let cases = [
        "sales", "forecast", "replace", "scenario", "touching", "edges", "matrix",
    ];
    for case in cases {
        fs::write(dir.join(format!("{case}.xlsx")), samples::make(case)?)?;
    }
    std::thread::scope(|scope| {
        for model in ["gpt-6-luna", "gpt-6.1-terra", "gpt-6.3-astra"] {
            let path = &dir;
            scope.spawn(move || {
                for case in cases {
                    let now = std::time::Instant::now();
                    let run = std::process::Command::new("target/release/docir")
                        .env("OPENAI_MODEL", model)
                        .arg("import")
                        .arg(path.join(format!("{case}.xlsx")))
                        .arg(path.join(format!("{model}-{case}.docir")))
                        .output()
                        .unwrap();
                    let mut result =
                        json!({"model":model,"case":case,"ms":now.elapsed().as_millis()});
                    if run.status.success() {
                        let m: V = serde_json::from_slice(&run.stdout).unwrap();
                        result["review"] = m["review"].clone();
                    } else {
                        result["error"] = json!(String::from_utf8_lossy(&run.stderr));
                    }
                    println!("{model} {case} {} ms {}", result["ms"], result["error"]);
                    fs::write(
                        path.join(format!("{model}-{case}.json")),
                        result.to_string(),
                    )
                    .unwrap();
                    if !run.status.success()
                        && String::from_utf8_lossy(&run.stderr).contains("OpenAI 4")
                    {
                        break;
                    }
                }
            });
        }
    });
    Ok(())
}
