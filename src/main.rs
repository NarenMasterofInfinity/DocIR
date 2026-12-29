use rusqlite::{Connection, params};
use serde_json::{Value as V, json};
use std::{
    env, fs,
    io::{Cursor, Read, Write},
    path::Path,
    time::Duration,
};
use tiny_http::{Header, Response, Server};
mod excel;
mod history;
mod pdf;
mod portable;
mod review;
mod samples;
type R<T> = Result<T, Box<dyn std::error::Error>>;
fn require(ok: bool, msg: &str) -> R<()> {
    if ok { Ok(()) } else { Err(msg.into()) }
}
fn key() -> R<String> {
    ["OPENAI_API_KEY", "OPENAI_KEY", "openai_key"]
        .iter()
        .find_map(|s| env::var(s).ok().filter(|s| !s.trim().is_empty()))
        .ok_or("Set OPENAI_KEY in .env and restart docIR.".into())
}
fn model() -> String {
    if env::var_os("DOCIR_HANDOFF").is_some() {
        return "Codex manual review".into();
    }
    env::var("OPENAI_MODEL").unwrap_or("gpt-6.1-terra".into())
}
fn index(data: &[u8], tx: &Connection) -> R<V> {
    tx.execute_batch("CREATE TABLE source(bytes BLOB); CREATE TABLE manifest(data TEXT); CREATE TABLE cells(s INTEGER,r INTEGER,c INTEGER,v TEXT,f TEXT,t TEXT,style INTEGER,PRIMARY KEY(s,r,c)) WITHOUT ROWID; CREATE TABLE parts(path TEXT,size INTEGER);")?;
    tx.execute("INSERT INTO source VALUES (?)", [data])?;
    excel::parse(data, tx)
}
fn import(data: &[u8], path: &Path) -> R<V> {
    preview(data, path)?;
    finish(path)
}
fn preview(data: &[u8], path: &Path) -> R<V> {
    let mut db = Connection::open(path)?;
    let tx = db.transaction()?;
    let mut info = index(data, &tx)?;
    tx.execute_batch("CREATE TABLE checkpoint(sheet INTEGER PRIMARY KEY, data TEXT)")?;
    info["version"] = json!(1);
    info["pending"] = json!(true);
    info["review"] = json!({"model":"Pending","summary":"Local preview only. OpenAI review is pending.","regions":[],"links":[],"usage":[]});
    tx.execute("INSERT INTO manifest VALUES (?)", [info.to_string()])?;
    tx.commit()?;
    Ok(info)
}
fn pending(path: &Path) -> R<V> {
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let text: String = db.query_row("SELECT data FROM manifest", [], |r| r.get(0))?;
    let mut info: V = serde_json::from_str(&text)?;
    require(info["pending"] == true, "Expected an unfinished checkpoint")?;
    info["completedSheets"] = json!(db.query_row("SELECT count(*) FROM checkpoint", [], |r| {
        r.get::<_, usize>(0)
    })?);
    Ok(info)
}
fn finish(path: &Path) -> R<V> {
    if env::var_os("DOCIR_HANDOFF").is_none() {
        key()?;
    }
    let mut info = pending(path)?;
    let mut db = Connection::open(path)?;
    let analysis = review::run(&db, &info, path)?;
    info["review"] = analysis;
    info.as_object_mut().unwrap().remove("pending");
    info.as_object_mut().unwrap().remove("completedSheets");
    let tx = db.transaction()?;
    tx.execute("UPDATE manifest SET data=?", [info.to_string()])?;
    tx.execute_batch("DROP TABLE checkpoint")?;
    tx.commit()?;
    Ok(info)
}
fn restore(db: &Connection) -> R<Vec<u8>> {
    Ok(db.query_row("SELECT bytes FROM source", [], |r| r.get(0))?)
}
// Skip large cell arrays while identifying the portable format.
fn is_pdf_json(bytes: &[u8]) -> R<bool> {
    #[derive(serde::Deserialize)]
    struct Meta {
        document: Kind,
    }
    #[derive(serde::Deserialize)]
    struct Kind {
        format: String,
    }
    Ok(serde_json::from_slice::<Meta>(bytes)?.document.format == "pdf")
}
fn open_saved(bytes: &[u8], path: &Path) -> R<V> {
    if bytes.iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'{') {
        if is_pdf_json(bytes)? {
            let mut m: V = serde_json::from_slice(bytes)?;
            let b = pdf::source(&m)?;
            m.as_object_mut().unwrap().remove("originalPdfBase64");
            return pdf::save(path, &b, m);
        }
        return portable::open(bytes, path);
    }
    require(
        bytes.starts_with(b"SQLite format 3\0"),
        "Choose a docIR file created by this app.",
    )?;
    fs::File::create_new(path)?.write_all(bytes)?;
    read_saved(path)
}
fn read_saved(path: &Path) -> R<V> {
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")?;
    let tables:u32=db.query_row("SELECT count(*) FROM sqlite_schema WHERE type='table' AND name IN ('manifest','source','cells','parts') AND sql LIKE 'CREATE TABLE %'",[],|r|r.get(0))?;
    require(tables == 4 || tables == 2, "Missing docIR tables")?;
    let text: String = db.query_row("SELECT data FROM manifest", [], |r| r.get(0))?;
    let mut m: V = serde_json::from_str(&text)?;
    if m["document"]["format"] == "pdf" {
        require(
            m["version"] == 1 && m["pages"].is_array() && m["review"]["regions"].is_array(),
            "Invalid PDF IR",
        )?;
        return Ok(m);
    }
    require(tables == 4, "Missing workbook tables")?;
    require(
        m["version"] == 1
            && m["sheets"].as_array().is_some_and(|s| !s.is_empty())
            && m["review"]["usage"].is_array(),
        "Unsupported IR version",
    )?;
    if m["pending"] == true {
        return pending(path);
    }
    let mut review = m["review"].take();
    review::validate(&db, &m, &mut review)?;
    m["review"] = review;
    Ok(m)
}
fn handle(req: &mut tiny_http::Request, dir: &Path, host: &str) -> R<(&'static str, Vec<u8>)> {
    let header = |k: &'static str| {
        req.headers()
            .iter()
            .find(|h| h.field.equiv(k))
            .map(|h| h.value.as_str())
    };
    require(
        header("Host") == Some(host)
            && header("Origin").is_none_or(|o| o == format!("http://{host}")),
        "Use the local app address.",
    )?;
    let url = req.url().split('?').next().unwrap().to_owned();
    let p: Vec<_> = url.trim_matches('/').split('/').collect();
    let js = "application/json";
    let bin = "application/octet-stream";
    match p.as_slice() {
        [""] => Ok((
            "text/html; charset=utf-8",
            include_bytes!("index.html").to_vec(),
        )),
        ["runs"] => Ok((js, history::list()?.to_string().into_bytes())),
        ["status"] => Ok((
            js,
            json!({"ready":key().is_ok(),"model":model()})
                .to_string()
                .into_bytes(),
        )),
        ["demo", n] => Ok((bin, samples::make(n)?)),
        ["import"] | ["open"] | ["rebuild-pdf"] => {
            require(
                req.method() == &tiny_http::Method::Post && header("X-DocIR") == Some("1"),
                "Invalid upload.",
            )?;
            let name = header("X-Workbook-Name")
                .unwrap_or("Workbook.xlsx")
                .to_string();
            let limit = if (url == "/open" || url == "/rebuild-pdf")
                && name.to_lowercase().ends_with(".json")
            {
                256
            } else {
                64
            };
            let mut b = vec![];
            req.as_reader()
                .take(limit * 1024 * 1024 + 1)
                .read_to_end(&mut b)?;
            require(
                b.len() as u64 <= limit * 1024 * 1024,
                "File exceeds the upload limit.",
            )?;
            let id = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
                .to_string();
            let path = dir.join(&id);
            if url == "/rebuild-pdf" {
                return Ok((bin, pdf::rebuild(serde_json::from_slice(&b)?)?));
            }
            let mut m = (if url == "/open" {
                open_saved(&b, &path)
            } else if b.starts_with(b"%PDF-") {
                pdf::encode(&b).and_then(|m| pdf::save(&path, &b, m))
            } else {
                import(&b, &path).or_else(|err| -> R<V> {
                    if let Ok(mut m) = pending(&path) {
                        m["review"]["summary"] = json!(format!(
                            "Local preview only. Review paused after {} sheets. {err}",
                            m["completedSheets"]
                        ));
                        Ok(m)
                    } else {
                        Err(err)
                    }
                })
            })
            .inspect_err(|_| {
                let _ = fs::remove_file(&path);
            })?;
            m["id"] = if m["pending"] == true {
                json!(id)
            } else {
                let saved = history::save(&path, &id, &name, url == "/open")?;
                let _ = fs::remove_file(&path);
                json!(saved)
            };
            Ok((js, m.to_string().into_bytes()))
        }
        [kind, id, tail @ ..] if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
            let mut path = history::path(id);
            if !path.is_file() {
                path = dir.join(id);
            }
            require(
                path.is_file(),
                "This session has expired. Open the workbook again.",
            )?;
            let db =
                Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            match (*kind, tail) {
                ("run", []) => {
                    let mut m = read_saved(&path)?;
                    m["id"] = json!(id);
                    Ok((js, m.to_string().into_bytes()))
                }
                ("ir", []) if path.starts_with(dir) => Ok((bin, fs::read(path)?)),
                ("ir", []) => {
                    let m = read_saved(&path)?;
                    if m["document"]["format"] == "pdf" {
                        return Ok((js, pdf::package(m, &restore(&db)?)?));
                    }
                    let mut data = vec![];
                    portable::export(&db, &mut data)?;
                    Ok((js, data))
                }
                ("xlsx" | "pdf", []) => Ok((bin, restore(&db)?)),
                ("view", [s, r, c]) => {
                    let (s, r, c) = (s.parse::<u32>()?, r.parse::<u32>()?, c.parse::<u32>()?);
                    Ok((
                        js,
                        excel::window(&db, s, r, c, 30, 12)?
                            .to_string()
                            .into_bytes(),
                    ))
                }
                _ => Err("Unknown request".into()),
            }
        }
        _ => Err("Unknown request".into()),
    }
}
#[cfg(test)]
mod tests;
fn main() -> R<()> {
    dotenvy::dotenv().ok();
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, a, b] if cmd == "import" && a.to_lowercase().ends_with(".pdf") => {
            let bytes = fs::read(a)?;
            let m = pdf::encode(&bytes)?;
            if b.ends_with(".json") {
                fs::File::create_new(b)?.write_all(&pdf::package(m, &bytes)?)?
            } else {
                pdf::save(Path::new(b), &bytes, m)?;
            }
            return Ok(());
        }
        [cmd, a, b] if cmd == "rebuild" => {
            let bytes = pdf::rebuild(serde_json::from_slice(&fs::read(a)?)?)?;
            fs::File::create_new(b)?.write_all(&bytes)?;
            return Ok(());
        }
        [cmd, a, b] if cmd == "export" => {
            let db = Connection::open_with_flags(a, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let m = read_saved(Path::new(a))?;
            if m["document"]["format"] == "pdf" {
                fs::File::create_new(b)?.write_all(&pdf::package(m, &restore(&db)?)?)?;
                return Ok(());
            }
            return portable::export(&db, std::io::BufWriter::new(fs::File::create_new(b)?));
        }
        [cmd, a, b] if cmd == "restore" && a.ends_with(".json") => {
            let input = fs::read(a)?;
            if is_pdf_json(&input)? {
                let m: V = serde_json::from_slice(&input)?;
                fs::File::create_new(b)?.write_all(&pdf::source(&m)?)?;
                return Ok(());
            }
            let mut db = Connection::open_in_memory()?;
            portable::decode(&input, &mut db)?;
            let bytes = restore(&db)?;
            fs::File::create_new(b)?.write_all(&bytes)?;
            return Ok(());
        }
        [cmd, a, b] if cmd == "restore" => {
            let db = Connection::open_with_flags(a, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let bytes = restore(&db)?;
            fs::File::create_new(b)?.write_all(&bytes)?;
            return Ok(());
        }
        [cmd, a, b] if cmd == "preview" => {
            let data = fs::read(a)?;
            fs::File::create_new(b)?;
            let m = preview(&data, Path::new(b))?;
            println!(
                "Local preview: {} sheets",
                m["sheets"].as_array().unwrap().len()
            );
            return Ok(());
        }
        [cmd, a, b] if cmd == "resume" => {
            let path = Path::new(a);
            pending(path)?;
            require(!Path::new(b).exists(), "Output file already exists")?;
            finish(path)?;
            if b.ends_with(".json") {
                let db =
                    Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                portable::export(&db, std::io::BufWriter::new(fs::File::create_new(b)?))?;
                drop(db);
                fs::remove_file(path)?;
            } else {
                fs::rename(path, b)?;
            }
            return Ok(());
        }
        [cmd, a, b] if cmd == "import" && b.ends_with(".json") => {
            require(!Path::new(b).exists(), "Output file already exists")?;
            let work = format!("{b}.partial");
            let bytes = fs::read(a)?;
            fs::File::create_new(&work)?;
            let m = import(&bytes, Path::new(&work))?;
            let db =
                Connection::open_with_flags(&work, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            portable::export(&db, std::io::BufWriter::new(fs::File::create_new(b)?))?;
            drop(db);
            fs::remove_file(work)?;
            println!("{}", m["review"]["summary"]);
            return Ok(());
        }
        [cmd, a, b] if cmd == "import" => {
            fs::File::create_new(b)?;
            let m = import(&fs::read(a)?, Path::new(b)).inspect_err(|_| {
                if pending(Path::new(b)).is_ok() {
                    let checkpoint = format!("{b}.partial");
                    if fs::hard_link(b, &checkpoint).is_ok() {
                        let _ = fs::remove_file(b);
                        eprintln!("Saved {checkpoint}");
                    }
                } else {
                    let _ = fs::remove_file(b);
                }
            })?;
            println!("{}", m);
            return Ok(());
        }
        [] => (),
        _ => {
            return Err(
                "Usage: docir [import input.xlsx|input.pdf output.ir.json | export saved.docir output.ir.json | restore input.ir.json output.xlsx|output.pdf | rebuild input.ir.json output.pdf]"
                    .into(),
            );
        }
    }
    history::init()?;
    let host = "127.0.0.1:4317";
    let server = Server::http(host).map_err(|e| e.to_string())?;
    let dir = env::temp_dir().join(format!("docir-{}", std::process::id()));
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    println!("docIR  http://{host}");
    for mut req in server.incoming_requests() {
        if let Ok(entries) = fs::read_dir(&dir) {
            for e in entries.flatten() {
                if e.metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|d| d.as_secs() > 3600)
                {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
        let (code, ty, bytes) = match handle(&mut req, &dir, host) {
            Ok((ty, b)) => (200, ty, b),
            Err(e) => (400, "text/plain", e.to_string().into_bytes()),
        };
        let _ = req.respond(
            Response::from_data(bytes)
                .with_status_code(code)
                .with_header(Header::from_bytes("Content-Type", ty).unwrap())
                .with_header(Header::from_bytes("Cache-Control", "no-store").unwrap()),
        );
    }
    Ok(())
}
