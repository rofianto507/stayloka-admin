//! Penjaga aturan arsitektur yang tidak bisa dipaksa oleh compiler.

use std::{fs, path::Path};

fn sources(dir: &Path, found: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let name = path.to_string_lossy().replace('\\', "/");
            let name = name.split_once("/src/").unwrap().1.to_owned();
            found.push((name, fs::read_to_string(&path).unwrap()));
        }
    }
}

fn all_sources() -> Vec<(String, String)> {
    let mut found = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    found
}

#[test]
fn sql_lives_only_in_repository_files() {
    for (name, text) in all_sources() {
        // audit.rs adalah repository audit_logs; db.rs hanya mengatur koneksi.
        let allowed = name.ends_with("repo.rs") || name == "audit.rs" || name == "db.rs";
        let has_sql = text.contains("sqlx::query") || text.contains("query!(");
        assert!(allowed || !has_sql, "SQL di luar repository: {name}");
    }
}

/// Tanpa baris di grants.sql, tabel baru tidak bisa diakses user aplikasi.
#[test]
fn every_table_has_a_grant() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let grants = fs::read_to_string(root.join("../deploy/grants.sql")).unwrap();
    for entry in fs::read_dir(root.join("migrations")).unwrap() {
        let sql = fs::read_to_string(entry.unwrap().path()).unwrap();
        for line in sql.lines() {
            if let Some(rest) = line.strip_prefix("CREATE TABLE ") {
                let table = rest.split_whitespace().next().unwrap();
                let granted = grants.lines().any(|g| {
                    g.starts_with("GRANT") && g.split_whitespace().any(|word| word == table)
                });
                assert!(granted, "tabel {table} belum ada di deploy/grants.sql");
            }
        }
    }
}

/// Route yang dipasang di luar OpenApiRouter tidak terlihat oleh tes isolasi.
#[test]
fn routes_are_registered_only_through_openapi_router() {
    for (name, text) in all_sources() {
        let manual = [
            ".route(",
            ".route_service(",
            ".nest(",
            ".nest_service(",
            ".fallback(",
        ]
        .iter()
        .map(|needle| text.matches(needle).count())
        .sum::<usize>();
        // Satu-satunya pengecualian: /healthz di http.rs.
        let expected = usize::from(name == "http.rs");
        assert_eq!(manual, expected, "route manual di {name}");
    }
}
