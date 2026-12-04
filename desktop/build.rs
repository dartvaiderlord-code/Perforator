use std::{path::PathBuf,env,fs};
fn main(){
    let source=PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../android/app/src/main/res/drawable-nodpi/perforator.webp");
    println!("cargo:rerun-if-changed={}",source.display());
    let img=image::open(&source).expect("read original Perforator icon").resize_exact(256,256,image::imageops::FilterType::Nearest);
    let out=PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("icon.rgba"),img.to_rgba8().into_raw()).unwrap();
    #[cfg(windows)] {
        let ico=out.join("perforator.ico");img.save(&ico).expect("create ICO");
        winresource::WindowsResource::new().set_icon(ico.to_str().unwrap()).compile().expect("embed Windows icon");
    }
}
