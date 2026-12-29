// Generate a reproducible wide and tall workbook using the sample package writer.
use std::io::{Cursor, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};
type R<T> = Result<T, Box<dyn std::error::Error>>;
mod excel {
    pub fn addr(mut n: u32, r: u32) -> String {
        let mut s = String::new();
        while n > 0 {
            n -= 1;
            s.insert(0, (65 + n % 26) as u8 as char);
            n /= 26
        }
        format!("{s}{r}")
    }
}
#[path = "../src/samples.rs"]
mod samples;
fn main() -> R<()> {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or_else(|| "stress.xlsx".into());
    let rows = args
        .next()
        .map(|s| s.parse::<u32>())
        .transpose()?
        .unwrap_or(65536);
    assert!((10..=1048575).contains(&rows));
    let mut template = ZipArchive::new(Cursor::new(samples::make("forecast")?))?;
    let mut out = ZipWriter::new(std::fs::File::create_new(path)?);
    for i in 0..template.len() {
        let mut part = template.by_index(i)?;
        match part.name() {
            "xl/workbook.xml" => {
                use std::io::Read;
                let mut xml = String::new();
                part.read_to_string(&mut xml)?;
                out.start_file(part.name(), SimpleFileOptions::default())?;
                out.write_all(
                    xml.replace("Balances", "Daily")
                        .replace("Read me", "Sensors")
                        .as_bytes(),
                )?;
            }
            "xl/worksheets/sheet1.xml" | "xl/worksheets/sheet2.xml" => {
                let daily = part.name().ends_with("1.xml");
                let (width, height) = if daily { (16, rows + 1) } else { (16384, 33) };
                out.start_file(part.name(), SimpleFileOptions::default())?;
                write!(
                    out,
                    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dimension ref="A1:{}"/><sheetData>"#,
                    excel::addr(width, height)
                )?;
                let names: Vec<_> = (1..=width)
                    .map(|c| excel::addr(c, 1).trim_end_matches('1').to_owned())
                    .collect();
                for r in 1..=height {
                    let mut line = format!(r#"<row r="{r}">"#);
                    for (j, name) in names.iter().enumerate() {
                        use std::fmt::Write;
                        let c = j + 1;
                        if r == 1 {
                            let label = if daily && c == 1 {
                                "Day".into()
                            } else if daily {
                                format!("Metric {j}")
                            } else {
                                format!("Sensor {c}")
                            };
                            write!(
                                line,
                                r#"<c r="{name}1" t="inlineStr"><is><t>{label}</t></is></c>"#
                            )?;
                        } else {
                            let value = (r as u64 - 1) * c as u64;
                            write!(line, r#"<c r="{name}{r}"><v>{value}</v></c>"#)?;
                        }
                    }
                    line.push_str("</row>");
                    out.write_all(line.as_bytes())?;
                }
                out.write_all(b"</sheetData></worksheet>")?;
            }
            _ => out.raw_copy_file(part)?,
        }
    }
    out.finish()?;
    Ok(())
}
