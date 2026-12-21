//! Passes adkit's version on to the page.

fn main() {
    let manifest = std::fs::read_to_string("../Cargo.toml").expect("adkit's Cargo.toml");
    let version = manifest
        .lines()
        .find_map(|l| l.strip_prefix("version = "))
        .expect("a version");
    println!("cargo::rerun-if-changed=../Cargo.toml");
    println!(
        "cargo::rustc-env=ADKIT_VERSION={}",
        version.trim_matches('"')
    );
}
