fn main() {
    println!("cargo:rerun-if-env-changed=SLINT_LIVE_PREVIEW");
    slint_build::compile("../ui/app.slint").unwrap();
}
