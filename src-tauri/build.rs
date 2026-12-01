fn main() {
    // Rebuild when a migration is added/changed (they're embedded by sqlx::migrate!).
    println!("cargo:rerun-if-changed=migrations");
    tauri_build::build()
}
