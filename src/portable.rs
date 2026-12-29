use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::collections::HashMap;

type Cell = (u32, u32, String, String, String, i64);
fn cell(row: &rusqlite::Row<'_>) -> rusqlite::Result<Cell> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
    ))
}
const SQL: &str = "SELECT r,c,v,t,f,style FROM cells WHERE s=? ORDER BY r,c";
fn sid(i: usize) -> String {
    format!("S{}", i + 1)
}
fn eid(i: usize) -> String {
    format!("E{}", i + 1)
}
fn fields() -> V {
    json!(["row", "column", "value", "type", "formula", "style"])
}
pub fn export(db: &Connection, mut w: impl Write) -> R<()> {
    let raw: String = db.query_row("SELECT data FROM manifest", [], |r| r.get(0))?;
    let mut m: V = serde_json::from_str(&raw)?;
    require(
        m["version"] == 1 && m["pending"] != true,
        "Complete the review before exporting JSON.",
    )?;
    let mut review = m["review"].take();
    let mut elements = review["regions"].take();
    for (i, e) in elements
        .as_array_mut()
        .ok_or("Missing regions")?
        .iter_mut()
        .enumerate()
    {
        e["id"] = json!(eid(i));
        e["sheet"] = json!(sid(e["sheet"].as_u64().ok_or("Missing sheet")? as usize));
        e.as_object_mut().unwrap().remove("boxes");
    }
    let mut links = review["links"].take();
    if links.is_null() {
        links = json!([])
    }
    for l in links.as_array_mut().ok_or("Missing links")? {
        for k in ["from", "to"] {
            l[k] = json!(eid(l[k].as_u64().ok_or("Bad link")? as usize))
        }
    }
    let sheets = m["sheets"].as_array_mut().ok_or("Missing sheets")?;
    let count = sheets.len();
    for (i, s) in sheets.iter_mut().enumerate() {
        s["id"] = json!(sid(i));
    }
    let objects = m["objects"].take();
    let sheets = m["sheets"].take();
    write!(
        w,
        "{{\n\"version\":\"1.0\",\n\"document\":{},\n\"sheets\":{},\n\"elements\":{},\n\"relationships\":{},\n\"cellFields\":{},\n\"cells\":{{",
        json!({"format":"xlsx","review":review,"objects":objects,"parts":m["parts"]}),
        sheets,
        elements,
        links,
        fields()
    )?;
    let mut stmt = db.prepare(SQL)?;
    for i in 0..count {
        if i > 0 {
            w.write_all(b",")?
        }
        write!(w, "\n\"{}\":[", sid(i))?;
        for (j, row) in stmt.query_map([i], cell)?.enumerate() {
            if j > 0 {
                w.write_all(b",")?
            }
            serde_json::to_writer(&mut w, &row?)?;
        }
        w.write_all(b"]")?;
    }
    write!(
        w,
        "}},\n\"originalXlsxBase64\":\"{}\"\n}}\n",
        STANDARD.encode(restore(db)?)
    )?;
    w.flush()?;
    Ok(())
}

#[derive(serde::Deserialize)]
struct Package {
    version: String,
    document: V,
    sheets: Vec<V>,
    elements: Vec<V>,
    relationships: Vec<V>,
    #[serde(rename = "cellFields")]
    fields: V,
    cells: HashMap<String, Vec<Cell>>,
    #[serde(rename = "originalXlsxBase64")]
    original: String,
}
pub fn open(bytes: &[u8], path: &Path) -> R<V> {
    decode(bytes, &mut Connection::open(path)?)
}
pub fn decode(bytes: &[u8], db: &mut Connection) -> R<V> {
    let mut p: Package = serde_json::from_slice(bytes)?;
    require(
        p.version == "1.0" && p.document["format"] == "xlsx" && p.fields == fields(),
        "Unsupported JSON IR version or cell fields.",
    )?;

    let tx = db.transaction()?;
    let mut m = index(&STANDARD.decode(p.original)?, &tx)?;
    let sheets = m["sheets"].as_array().unwrap();
    require(
        sheets.len() == p.sheets.len() && p.cells.len() == sheets.len(),
        "Incorrect sheet count",
    )?;
    // Verify both representations so an edit cannot silently disappear on restore.
    let mismatch = "JSON cell or sheet data differs from the embedded workbook.";
    {
        let mut stmt = tx.prepare(SQL)?;
        for (i, s) in p.sheets.iter_mut().enumerate() {
            let key = sid(i);
            require(
                s.as_object_mut().and_then(|o| o.remove("id")) == Some(json!(key))
                    && *s == sheets[i],
                mismatch,
            )?;
            let mut given = p
                .cells
                .remove(&key)
                .ok_or("Missing sheet cells")?
                .into_iter();
            for row in stmt.query_map([i], cell)? {
                require(given.next() == Some(row?), mismatch)?;
            }
            require(given.next().is_none(), mismatch)?;
        }
    }
    let mut ids = HashMap::new();
    for (i, e) in p.elements.iter_mut().enumerate() {
        let id = e
            .as_object_mut()
            .and_then(|o| o.remove("id"))
            .ok_or("Missing element ID")?;
        require(
            id.is_string() && ids.insert(id, i).is_none(),
            "Invalid or duplicate element ID",
        )?;
        let s = (0..sheets.len())
            .find(|j| e["sheet"] == sid(*j))
            .ok_or("Unknown sheet")?;
        e["sheet"] = json!(s);
    }
    for l in &mut p.relationships {
        for k in ["from", "to"] {
            l[k] = json!(ids.get(&l[k]).ok_or("Unknown element ID")?);
        }
    }
    let mut review = p.document["review"].take();
    require(review["usage"].is_array(), "Missing review usage")?;
    review["regions"] = json!(p.elements);
    review["links"] = json!(p.relationships);
    review::validate(&tx, &m, &mut review)?;
    m["version"] = json!(1);
    m["review"] = review;
    tx.execute("INSERT INTO manifest VALUES (?)", [m.to_string()])?;
    tx.commit()?;
    Ok(m)
}
