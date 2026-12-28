//! Makes sure the folder of the built web app exists, so that the server
//! builds without it.

fn main() {
    println!("cargo::rerun-if-changed=web/dist");
    if let Err(e) = std::fs::create_dir_all("web/dist") {
        println!("cargo::warning=create web/dist: {e}");
    }
}
