use anyhow::Result;
use shadow_rs::ShadowBuilder;

fn main() -> Result<()> {
    // 将开发数据目录固定到编译时的仓库根目录，不依赖启动目录或 Cargo 输出目录。
    let dev_data_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("Server must be located at apps/server in the repository")
        .join("target")
        .join("navix-server");
    let dev_data_dir = dev_data_dir.to_string_lossy().replace('\\', "/");
    println!("cargo:rustc-env=NAVIX_SERVER_DEV_DATA_DIR={dev_data_dir}");

    // 注入构建时信息
    ShadowBuilder::builder()
        .deny_const(Default::default())
        .build()
        .unwrap();

    // 如果目标是 Windows，则设置应用程序图标
    if cfg!(target_os = "windows") {
        let mut res = winres::WindowsResource::new();
        res.set_icon("web/public/icon.ico");
        res.compile().expect("Failed to compile Windows resources");
    }

    Ok(())
}
