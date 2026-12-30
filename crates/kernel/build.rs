use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=c_accel/fast_blit.c");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let obj_path = out_dir.join("fast_blit.o");
    let lib_path = out_dir.join("libfast_blit.a");

    let status = Command::new("cc")
        .args([
            "-ffreestanding",
            "-fno-pic",
            "-fno-pie",
            "-mno-red-zone",
            "-mcmodel=kernel",
            "-fno-stack-protector",
            "-O3",
            "-c",
            "c_accel/fast_blit.c",
            "-o",
        ])
        .arg(&obj_path)
        .status()
        .expect("Failed to invoke cc for c_accel/fast_blit.c");
    assert!(status.success(), "cc failed on fast_blit.c");

    let ar_status = Command::new("ar")
        .arg("rcs")
        .arg(&lib_path)
        .arg(&obj_path)
        .status()
        .expect("Failed to invoke ar");
    assert!(ar_status.success(), "ar failed");

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=fast_blit");
}
