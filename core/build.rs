// build.rs — link the system SQLite library (no dev symlink needed).
fn main() {
    // Debian/Ubuntu ship only libsqlite3.so.0 (no libsqlite3.so without -dev).
    // Link the versioned shared object directly by absolute path.
    let candidates = [
        "/usr/lib/x86_64-linux-gnu/libsqlite3.so.0",
        "/usr/lib64/libsqlite3.so.0",
        "/lib/x86_64-linux-gnu/libsqlite3.so.0",
        "/usr/lib/aarch64-linux-gnu/libsqlite3.so.0",
    ];
    for c in candidates {
        if std::path::Path::new(c).exists() {
            println!("cargo:rustc-link-arg={c}");
            println!("cargo:rustc-env=SQLITE_SO={c}");
            return;
        }
    }
    // Fall back to conventional -lsqlite3 (works when -dev packages are present).
    println!("cargo:rustc-link-lib=dylib=sqlite3");
}
