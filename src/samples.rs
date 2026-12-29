use super::*;
use zip::{ZipWriter, write::SimpleFileOptions};
pub fn make(n: &str) -> R<Vec<u8>> {
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    let mut part = |path: &str, s: String| -> R<()> {
        z.start_file(path, SimpleFileOptions::default())?;
        z.write_all(s.as_bytes())?;
        Ok(())
    };
    let ns = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let pkg = "http://schemas.openxmlformats.org/package/2006/relationships";
    let mut sheets = vec![];
    let mut stress = Vec::new();
    match n {
        "sales" => sheets.push((
            "Quarterly sales",
            vec![
                (1, 1, "Product sales| | | | |Operating costs"),
                (3, 1, "Product|Q1|Q2|Growth| |Item|Cost"),
                (4, 1, "Fig|120|150|=C4-B4| |Rent|850"),
                (5, 1, "Pear|110|115|=C5-B5| |Travel|250"),
                (7, 1, "Imported products follow. All amounts are in USD."),
                (10, 1, "Mango|150|270|=C10-B10"),
                (11, 1, "Lychee|90|120|=C11-B11"),
                (12, 1, "Total|=SUM(B4:B11)|=SUM(C4:C11)|=SUM(D4:D11)"),
            ],
        )),
        "forecast" | "replace" | "scenario" => {
            sheets.push((
                "Balances",
                vec![
                    (1, 1, "Base"),
                    (2, 1, "Product|Amount"),
                    (3, 1, "Pear|100"),
                    (4, 1, "Fig|120"),
                    (7, 1, "Revisions"),
                    (8, 1, "Product|Amount"),
                    (9, 1, "Pear|15"),
                    (10, 1, "Fig|20"),
                ],
            ));
            let note = match n {
                "replace" => {
                    "Where a revision exists, discard the old figure and use the revision as the full closing USD balance."
                }
                "scenario" => {
                    "Revisions show downside USD balances under a hypothetical stress case. Keep the original balances as the baseline."
                }
                _ => {
                    "Revisions are signed adjustments to add to the original USD balances, not replacements."
                }
            };
            sheets.push(("Read me", vec![(1, 1, note)]))
        }
        "touching" => sheets.push((
            "Packing",
            vec![
                (1, 1, "Order|Boxes|Zone|Shift|Crew|Hours"),
                (2, 1, "A10|3|West|AM|R|5"),
                (3, 1, "A11|2|East|PM|T|7"),
                (4, 1, "A12|8|East|Night|S|6"),
                (5, 1, "A13|2|West|Fuel|Litres|Cost"),
                (6, 1, "A14|4|West|Diesel|12|22"),
                (7, 1, "A15|9|East|Petrol|32|50"),
                (8, 1, "A16|1|South|Gas|16|25"),
            ],
        )),
        "edges" => sheets.push((
            "Field readings",
            vec![
                (1, 1, "Station|Reading"),
                (2, 1, "Delta|25"),
                (1, 16383, "Station|Reading"),
                (2, 16383, "Alpine|17"),
                (1048575, 16383, "Station|Reading"),
                (1048576, 16383, "Coast|19"),
            ],
        )),
        "matrix" => {
            stress.push((
                1,
                1,
                (1..=16384)
                    .map(|i| format!("Sensor {i}"))
                    .collect::<Vec<_>>()
                    .join("|"),
            ));
            stress.push((
                2,
                1,
                (1..=16384)
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join("|"),
            ));
            stress.push((
                5,
                1,
                "Day|Temperature|Wind|Rain|Humidity|Light|Pressure|Visibility".into(),
            ));
            for r in 6..=10005 {
                stress.push((r, 1, format!("{}|24|9|1|60|700|1012|10", r - 5)))
            }
            sheets.push((
                "Sensors",
                stress
                    .iter()
                    .map(|(r, c, v)| (*r, *c, v.as_str()))
                    .collect(),
            ))
        }
        _ => return Err("Unknown sample".into()),
    }
    let mut types = String::new();
    let mut tabs = String::new();
    let mut links = String::new();
    for (k, (name, rows)) in sheets.into_iter().enumerate() {
        let i = k + 1;
        types += &format!(
            r#"<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
        );
        tabs += &format!(r#"<sheet name="{name}" sheetId="{i}" r:id="rId{i}"/>"#);
        links += &format!(
            r#"<Relationship Id="rId{i}" Type="{rel}/worksheet" Target="worksheets/sheet{i}.xml"/>"#
        );
        let mut grid = std::collections::BTreeMap::new();
        for (r, c, line) in rows {
            let cells = grid.entry(r).or_insert_with(String::new);
            for (j, v) in line.split('|').enumerate() {
                if v.trim().is_empty() {
                    continue;
                }
                let a = excel::addr(c + j as u32, r);
                *cells += &if let Some(f) = v.strip_prefix('=') {
                    format!(r#"<c r="{a}"><f>{f}</f></c>"#)
                } else if v.parse::<i32>().is_ok() {
                    format!(r#"<c r="{a}"><v>{v}</v></c>"#)
                } else {
                    format!(r#"<c r="{a}" t="inlineStr"><is><t>{v}</t></is></c>"#)
                };
            }
        }
        let body = grid
            .into_iter()
            .map(|(r, c)| format!(r#"<row r="{r}">{c}</row>"#))
            .collect::<String>();
        part(
            &format!("xl/worksheets/sheet{i}.xml"),
            format!(
                r#"<worksheet xmlns="{ns}"><sheetFormatPr defaultColWidth="18" defaultRowHeight="16"/><sheetData>{body}</sheetData></worksheet>"#
            ),
        )?;
    }
    part(
        "[Content_Types].xml",
        format!(
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>{types}</Types>"#
        ),
    )?;
    part(
        "_rels/.rels",
        format!(
            r#"<Relationships xmlns="{pkg}"><Relationship Id="rId1" Type="{rel}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
        ),
    )?;
    part(
        "xl/workbook.xml",
        format!(r#"<workbook xmlns="{ns}" xmlns:r="{rel}"><sheets>{tabs}</sheets></workbook>"#),
    )?;
    part(
        "xl/_rels/workbook.xml.rels",
        format!(r#"<Relationships xmlns="{pkg}">{links}</Relationships>"#),
    )?;
    drop(part);
    Ok(z.finish()?.into_inner())
}
