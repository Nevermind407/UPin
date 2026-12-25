fn main() {
    println!("cargo:rerun-if-changed=assets/upin.ico");
    println!("cargo:rerun-if-changed=upin.rc");
    embed_resource::compile("upin.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("Не удалось встроить ресурсы UPin");
}
