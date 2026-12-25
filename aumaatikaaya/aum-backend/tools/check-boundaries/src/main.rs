use std::fs;
use std::path::Path;

#[allow(clippy::disallowed_methods)]
fn main() {
    let mut ok = true;
    for root in ["capabilities", "hrleem"] {
        let root = Path::new(root);
        if !root.exists() {
            continue;
        }
        for entry in fs::read_dir(root).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let lib = path.join("src/lib.rs");
            let mainf = path.join("src/main.rs");
            if !lib.exists() && !mainf.exists() {
                println!("MISSING lib.rs/main.rs: {}", path.display());
                ok = false;
            }
        }
    }
    if ok {
        println!("check-boundaries: ok");
    } else {
        std::process::exit(1);
    }
}
