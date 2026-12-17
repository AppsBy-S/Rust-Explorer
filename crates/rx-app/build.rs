//! Mete en el .exe el icono (el que ve el Explorador, la barra de tareas y el
//! instalador) y los datos de versión que muestra «Propiedades → Detalles».
fn main() {
    println!("cargo:rerun-if-changed=../../assets/app.ico");
    println!("cargo:rerun-if-changed=app.rc");
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_optional().unwrap();
}
