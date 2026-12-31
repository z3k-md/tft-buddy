include!("src/command_list.rs");

macro_rules! names {
    ($($module:ident::$command:ident,)+) => { &[$(stringify!($command)),+] };
}

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(with_commands!(names));
    let attributes = tauri_build::Attributes::new().app_manifest(manifest);
    println!("cargo:rerun-if-changed=capabilities");
    println!("cargo:rerun-if-changed=src/command_list.rs");
    tauri_build::try_build(attributes).expect("tauri build");
}
