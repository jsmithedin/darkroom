//! Migrations are built into the program, and Cargo does not notice a new file by itself.

fn main() {
    println!("cargo:rerun-if-changed=backend/migrations");
}
