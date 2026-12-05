use std::env;
use std::path::PathBuf;

/// 只做两件事：
/// 1) 把 vendor/ 里的 gdiplus 导入库加进链接搜索路径（GNU 目标需要）
/// 2) 资源（图标 / manifest / 版本信息）由 tools/embed_resources.py 在 pack 阶段写入 exe，
///    不再依赖 MinGW 的 windres。
fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let vendor = manifest.join("vendor");
    println!("cargo:rerun-if-changed=vendor/libgdiplus.a");
    println!("cargo:rustc-link-search=native={}", vendor.display());
}
