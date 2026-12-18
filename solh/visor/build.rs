// libcef.so no está en las carpetas del sistema: la instala solh-cef en /usr/lib/solh-cef. El visor la encuentra por rpath, como hacía con solh-webkit.
// En desarrollo, LD_LIBRARY_PATH (o SOLH_CEF_DIR al compilar con CEF_PATH) apunta a la copia de ~/.local/share/cef.
fn main() {
    println!("cargo::rustc-link-arg-bins=-Wl,-rpath,/usr/lib/solh-cef");
}
