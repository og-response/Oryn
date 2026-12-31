#[path = "src/po.rs"]
mod po;

use std::fmt::Write;
use std::path::Path;
use std::{env, fs, io};

use po::Catalogue;

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed=po");
    println!("cargo::rerun-if-changed=src/po.rs");
    let out = env::var_os("OUT_DIR").ok_or(io::ErrorKind::NotFound)?;
    let mut files: Vec<_> = fs::read_dir("po")?.collect::<io::Result<_>>()?;
    files.sort_by_key(|file| file.file_name());
    let mut code = String::new();
    for file in files {
        let path = file.path();
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let catalogue = Catalogue::read(&fs::read_to_string(&path)?)
            .map_err(|why| io::Error::other(format!("{}: {why}", path.display())))?;
        code += &table(&name.to_uppercase(), &catalogue);
    }
    fs::write(Path::new(&out).join("tables.rs"), code)
}

fn table(name: &str, catalogue: &Catalogue) -> String {
    let done = catalogue.entries.iter().filter(|entry| entry.is_done());
    let mut rows: Vec<_> = done
        .map(|entry| ((&entry.text, &entry.context), &entry.words))
        .collect();
    rows.sort();
    let mut code = format!("pub static {name}: &[Row] = &[\n");
    for ((text, context), words) in rows {
        let _ = writeln!(code, "(({text:?}, {context:?}), &{words:?}),");
    }
    code + "];\n"
}
