//! A live probe of the build service, not part of the suite.
//!
//! `#[ignore]` because it needs the network; run it when the manifest shape is
//! suspected to have changed.
use minds_runtime::download;

#[test]
#[ignore = "needs network access to build.stencil.so"]
fn the_pinned_version_is_available_for_this_platform() {
    let lock: serde_json::Value =
        serde_json::from_str(include_str!("../../../../runtime.lock")).expect("valid runtime.lock");
    let target = lock["omp"]["version"].as_str().expect("pinned version");
    let build = download::fetch_manifest(target).expect("manifest");
    assert_eq!(build.version, target);
    assert_eq!(build.sha256.len(), 64);
    assert!(
        build.size > 100 * 1024 * 1024,
        "size looks wrong: {}",
        build.size
    );
    assert!(build.download_url.starts_with("https://"));
    println!(
        "{} v{} — {} bytes, sha256 {}",
        build.file_name, build.version, build.size, build.sha256
    );
}
