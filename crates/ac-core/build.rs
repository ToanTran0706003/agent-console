fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for name in ["TARGET", "PROFILE"] {
        println!(
            "cargo:rustc-env=AC_BUILD_{name}={}",
            std::env::var(name).unwrap()
        );
    }
}
