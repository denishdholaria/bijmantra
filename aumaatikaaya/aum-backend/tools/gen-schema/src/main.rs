use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Serialize)]
struct Capability {
    name: String,
    kind: &'static str,
    has_src: bool,
    has_migrations: bool,
    has_tests: bool,
    has_pg_store: bool,
}

fn inspect(root: &str, name: &str) -> Capability {
    let base = Path::new(root).join(name);
    let src = base.join("src");
    let migrations = base.join("migrations");
    let tests = base.join("tests");
    let has_pg = src.join("pg.rs").exists();
    Capability {
        name: name.to_string(),
        kind: if root == "capabilities" {
            "capability"
        } else {
            "hrleem"
        },
        has_src: src.is_dir(),
        has_migrations: migrations.is_dir()
            && fs::read_dir(&migrations)
                .map(|d| d.count() > 0)
                .unwrap_or(false),
        has_tests: tests.is_dir() && fs::read_dir(&tests).map(|d| d.count() > 0).unwrap_or(false),
        has_pg_store: has_pg,
    }
}

fn main() {
    let mut caps: Vec<Capability> = Vec::new();
    for root in ["capabilities", "platform"] {
        if let Ok(entries) = fs::read_dir(root) {
            for e in entries.flatten() {
                if e.path().is_dir()
                    && let Some(name) = e.file_name().to_str()
                    && name.starts_with("aum-")
                {
                    caps.push(inspect(root, name));
                }
            }
        }
    }
    caps.sort_by(|a, b| a.name.cmp(&b.name));
    println!("{}", serde_json::to_string_pretty(&caps).unwrap());
}
