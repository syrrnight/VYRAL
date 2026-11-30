fn main() {
    println!("cargo:rerun-if-changed=build-code");
    println!("cargo:rerun-if-changed=../../core/shared-rust/assets/icon/icon.ico");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS");
    if target_os.as_deref() == Ok("macos") {
        link_macos_clang_runtime();
    }
    if target_os.as_deref() == Ok("windows") {
        let [major, minor, patch] = [
            env!("CARGO_PKG_VERSION_MAJOR"),
            env!("CARGO_PKG_VERSION_MINOR"),
            env!("CARGO_PKG_VERSION_PATCH"),
        ].map(|part| u64::from(part.parse::<u16>().expect("invalid Windows version component")));
        let build_code: u16 = include_str!("build-code").trim().parse().expect("invalid desktop build code");
        let packed = (major << 48) | (minor << 32) | (patch << 16) | u64::from(build_code);
        winresource::WindowsResource::new()
            .set_icon("../../core/shared-rust/assets/icon/icon.ico")
            .set_version_info(winresource::VersionInfo::FILEVERSION, packed)
            .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed)
            .set_manifest(MANIFEST)
            .compile()
            .expect("failed to embed Windows icon");
    }
}

fn link_macos_clang_runtime() {
    // ONNX Runtime's static Core ML library uses clang's OS availability checks.
    let output = std::process::Command::new("xcrun")
        .args(["clang", "--print-resource-dir"])
        .output()
        .expect("could not find the Xcode clang runtime");
    assert!(output.status.success(), "could not find the Xcode clang resource directory");
    let resource_dir = String::from_utf8(output.stdout).expect("invalid clang resource directory");
    let runtime = std::path::Path::new(resource_dir.trim()).join("lib/darwin/libclang_rt.osx.a");
    assert!(runtime.is_file(), "missing clang runtime: {}", runtime.display());
    println!("cargo:rustc-link-arg={}", runtime.display());
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
    </windowsSettings>
  </application>
</assembly>
"#;
