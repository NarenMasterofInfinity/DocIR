use super::*;
use std::path::PathBuf;

const ROOT: &str = ".docir-runs";

pub fn init() -> R<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(ROOT)?;
    Ok(())
}

fn files() -> R<Vec<PathBuf>> {
    let mut paths = vec![];
    for entry in fs::read_dir(ROOT)? {
        let entry = entry?;
        let p = entry.path();
        if entry.file_type()?.is_file()
            && p.extension().is_some_and(|e| e == "docir")
            && p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.parse::<u128>().is_ok())
        {
            paths.push(p);
        }
    }
    paths.sort_unstable_by(|a, b| b.cmp(a));
    Ok(paths)
}

pub fn path(id: &str) -> PathBuf {
    Path::new(ROOT).join(format!("{id}.docir"))
}

pub fn save(source: &Path, id: &str, name: &str, reopened: bool) -> R<String> {
    if reopened {
        let size = source.metadata()?.len();
        let bytes = fs::read(source)?;
        for p in files()? {
            if p.metadata()?.len() == size && fs::read(&p)? == bytes {
                return Ok(p.file_stem().unwrap().to_string_lossy().into_owned());
            }
        }
    }
    let dest = path(id);
    let tmp = dest.with_extension("tmp");
    fs::copy(source, &tmp)?;
    fs::write(dest.with_extension("name"), name)?;
    fs::rename(tmp, dest)?;
    Ok(id.to_string())
}

pub fn list() -> R<V> {
    let mut runs = vec![];
    for p in files()? {
        let Ok(db) = Connection::open_with_flags(&p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        else {
            continue;
        };
        let Ok(raw) = db.query_row("SELECT data FROM manifest", [], |r| r.get::<_, String>(0))
        else {
            continue;
        };
        let Ok(m) = serde_json::from_str::<V>(&raw) else {
            continue;
        };
        let Some(regions) = m["review"]["regions"].as_array() else {
            continue;
        };
        if m["pending"] == true {
            continue;
        }
        let id = p.file_stem().unwrap().to_string_lossy();
        let tables = regions.iter().filter(|r| r["kind"] == "table").count();
        let name = fs::read_to_string(p.with_extension("name"))
            .unwrap_or_else(|_| "Workbook.docir".into());
        runs.push(json!({"id":id,"name":name,"time":id.parse::<u128>()?/1000000,"tables":tables,"figures":regions.iter().filter(|r|r["kind"]=="figure").count(),"pages":m["pages"].as_array().map(Vec::len),"sheets":m["sheets"].as_array().map_or(0,Vec::len)}));
    }
    Ok(json!(runs))
}
