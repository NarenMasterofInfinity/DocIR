use super::*;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use zip::ZipArchive;
type Zip<'a> = ZipArchive<Cursor<&'a [u8]>>;
pub fn addr(mut n: u32, r: u32) -> String {
    let mut s = String::new();
    while n > 0 {
        n -= 1;
        s.insert(0, (65 + n % 26) as u8 as char);
        n /= 26
    }
    format!("{s}{r}")
}
pub fn pos(a: &str) -> R<(u32, u32)> {
    let i = a
        .find(|c: char| c.is_ascii_digit())
        .ok_or("Expected A1 address")?;
    require(
        (1..=3).contains(&i) && a[..i].bytes().all(|c| c.is_ascii_uppercase()),
        "Invalid Excel column",
    )?;
    let c = a[..i].bytes().fold(0, |n, b| n * 26 + (b - 64) as u32);
    let r = a[i..].parse()?;
    require(
        (1..=1048576).contains(&r) && c <= 16384,
        "Address outside worksheet",
    )?;
    Ok((r, c))
}
fn read(z: &mut Zip, path: &str) -> R<String> {
    let mut f = z.by_name(path)?;
    require(f.size() <= 64 * 1024 * 1024, "Metadata part exceeds 64 MiB")?;
    let mut s = String::new();
    f.read_to_string(&mut s)?;
    Ok(s)
}
fn attr(e: &BytesStart, k: &[u8]) -> String {
    e.try_get_attribute(k)
        .ok()
        .flatten()
        .and_then(|v| v.unescape_value().ok().map(|s| s.into_owned()))
        .unwrap_or_default()
}
fn sheet(z: &mut Zip, path: &str, db: &Connection, s: usize, strings: &[String]) -> R<V> {
    let mut reader = Reader::from_reader(std::io::BufReader::new(z.by_name(path)?));
    reader.config_mut().expand_empty_elements = true;
    let mut buf = Vec::new();
    let (mut row, mut col, mut rows, mut cols, mut count) = (0, 0, 0, 0, 0);
    let (mut t, mut f, mut v) = (String::new(), String::new(), String::new());
    let mut style = 0;
    let mut field = 0;
    let mut merges = vec![];
    let mut insert = db.prepare("INSERT INTO cells VALUES (?,?,?,?,?,?,?)")?;
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Eof => break,
            Event::Start(e) => match e.local_name().as_ref() {
                b"row" => {
                    row = attr(&e, b"r").parse().unwrap_or(row + 1);
                    col = 0
                }
                b"c" => {
                    let a = attr(&e, b"r");
                    if a.is_empty() {
                        col += 1
                    } else {
                        (row, col) = pos(&a)?
                    }
                    t = attr(&e, b"t");
                    style = attr(&e, b"s").parse().unwrap_or(0);
                    f.clear();
                    v.clear();
                    field = 0;
                }
                b"f" => field = 1,
                b"v" | b"t" => field = 2,
                b"mergeCell" => merges.push(attr(&e, b"ref")),
                _ => {}
            },
            Event::Text(e) if field != 0 => {
                let x = e.decode()?;
                if field == 1 {
                    f.push_str(&x)
                } else {
                    v.push_str(&x)
                }
            }
            Event::GeneralRef(e) if field != 0 => {
                let x = format!("&{};", e.decode()?);
                let x = quick_xml::escape::unescape(&x)?;
                if field == 1 {
                    f.push_str(&x)
                } else {
                    v.push_str(&x)
                }
            }
            Event::CData(e) if field != 0 => {
                let x = e.decode()?;
                if field == 1 {
                    f.push_str(&x)
                } else {
                    v.push_str(&x)
                }
            }
            Event::End(e) => {
                field = 0;
                if e.local_name().as_ref() == b"c" {
                    if t == "s" {
                        v = strings
                            .get(v.parse::<usize>()?)
                            .ok_or("Bad shared string")?
                            .clone()
                    }
                    if !v.is_empty() || !f.is_empty() {
                        rows = rows.max(row);
                        cols = cols.max(col);
                        count += 1;
                        insert.execute(params![s, row, col, v, f, t, style])?;
                    }
                }
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(json!({"rows":rows,"cols":cols,"count":count,"merges":merges}))
}
pub fn parse(data: &[u8], db: &Connection) -> R<V> {
    let mut z = ZipArchive::new(Cursor::new(data))?;
    let mut total = 0u64;
    let mut paths = vec![];
    for i in 0..z.len() {
        let f = z.by_index_raw(i)?;
        total = total.checked_add(f.size()).ok_or("Invalid package size")?;
        require(
            total <= 1024 * 1024 * 1024,
            "Unpacked workbook exceeds 1 GiB.",
        )?;
        db.execute(
            "INSERT INTO parts VALUES (?,?)",
            params![f.name(), f.size()],
        )?;
        paths.push(f.name().to_owned());
    }
    require(
        !paths.iter().any(|x| x.ends_with("vbaProject.bin")),
        "Use a macro-free .xlsx file.",
    )?;
    let mut strings = vec![];
    if paths.iter().any(|x| x == "xl/sharedStrings.xml") {
        let xml = read(&mut z, "xl/sharedStrings.xml")?;
        let doc = roxmltree::Document::parse(&xml)?;
        for si in doc.descendants().filter(|n| n.has_tag_name("si")) {
            strings.push(
                si.descendants()
                    .filter(|n| n.has_tag_name("t"))
                    .filter_map(|n| n.text())
                    .collect(),
            );
        }
    }
    let w = read(&mut z, "xl/workbook.xml")?;
    let rel = read(&mut z, "xl/_rels/workbook.xml.rels")?;
    let rel = roxmltree::Document::parse(&rel)?;
    let w = roxmltree::Document::parse(&w)?;
    let mut sheets = vec![];
    for n in w.descendants().filter(|n| n.has_tag_name("sheet")) {
        let id = n
            .attributes()
            .find(|a| a.name() == "id")
            .ok_or("Missing sheet relationship")?
            .value();
        let target = rel
            .descendants()
            .find(|n| n.attribute("Id") == Some(id))
            .and_then(|n| n.attribute("Target"))
            .ok_or("Missing sheet")?;
        let path = if let Some(t) = target.strip_prefix('/') {
            t.to_owned()
        } else {
            format!("xl/{target}")
        };
        let mut m = sheet(&mut z, &path, db, sheets.len(), &strings)?;
        m["name"] = json!(n.attribute("name"));
        m["state"] = json!(n.attribute("state").unwrap_or("visible"));
        m["path"] = json!(path);
        sheets.push(m);
    }
    let mut objects = vec![];
    for path in &paths {
        if (path.starts_with("xl/charts/")
            || path.starts_with("xl/tables/")
            || path.starts_with("xl/drawings/")
            || path.starts_with("xl/comments"))
            && path.ends_with(".xml")
        {
            let xml = read(&mut z, path)?;
            let d = roxmltree::Document::parse(&xml)?;
            let labels: Vec<_> = d
                .descendants()
                .filter(|n| matches!(n.tag_name().name(), "f" | "t" | "author"))
                .filter_map(|n| n.text())
                .take(100)
                .collect();
            let kinds: Vec<_> = d
                .descendants()
                .filter(|n| n.tag_name().name().ends_with("Chart"))
                .map(|n| n.tag_name().name())
                .collect();
            let root = d.root_element();
            objects.push(json!({"path":path,"type":root.tag_name().name(),"labels":labels,"charts":kinds,"range":root.attribute("ref"),"name":root.attribute("displayName")}));
        }
    }
    require(!sheets.is_empty(), "No worksheets found")?;
    Ok(json!({"sheets":sheets,"objects":objects,"parts":paths.len()}))
}
pub fn window(db: &Connection, s: u32, r: u32, c: u32, h: u32, w: u32) -> R<V> {
    require(
        (1..=1048576).contains(&r) && (1..=16384).contains(&c),
        "Invalid window",
    )?;
    let mut stmt=db.prepare("SELECT r,c,v,f,t,style FROM cells WHERE s=? AND r BETWEEN ? AND ? AND c BETWEEN ? AND ? ORDER BY r,c")?;
    let rows = stmt
        .query_map(params![s, r, r + h - 1, c, c + w - 1], |a| {
            Ok(json!([
                a.get::<_, u32>(0)?,
                a.get::<_, u32>(1)?,
                a.get::<_, String>(2)?,
                a.get::<_, String>(3)?,
                a.get::<_, String>(4)?,
                a.get::<_, u32>(5)?
            ]))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!(rows))
}
