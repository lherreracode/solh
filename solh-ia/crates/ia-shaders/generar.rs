//! Compila cada `wgsl/*.wgsl` a `spv/*.spv` con naga (ver `docs/toolchain.md`). No es parte del build: se corre a mano desde `solh-ia/`
//! y el `.spv` se commitea. Un kernel con la línea `//! usa: preludio` se compila con `wgsl/comun/preludio.wgsl` antepuesto.
use std::fs;
use std::path::Path;

fn fuente(base: &Path, ruta: &Path) -> String {
    let wgsl = fs::read_to_string(ruta).expect("no se pudo leer el WGSL");
    if wgsl.lines().any(|l| l.trim() == "//! usa: preludio") {
        let preludio = fs::read_to_string(base.join("wgsl/comun/preludio.wgsl")).expect("falta el preludio");
        format!("{preludio}\n{wgsl}")
    } else {
        wgsl
    }
}

fn main() {
    let base = Path::new("crates/ia-shaders");
    let mut nombres: Vec<_> = fs::read_dir(base.join("wgsl"))
        .expect("falta crates/ia-shaders/wgsl: correr desde solh-ia/")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "wgsl"))
        .collect();
    nombres.sort();
    let mut fallas = 0;
    for ruta in nombres {
        let wgsl = fuente(base, &ruta);
        let nombre = ruta.file_stem().and_then(|n| n.to_str()).expect("nombre de archivo no válido");
        let modulo = match naga::front::wgsl::parse_str(&wgsl) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("{nombre}:\n{}", e.emit_to_string(&wgsl));
                fallas += 1;
                continue;
            }
        };
        let info = match naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&modulo) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("{nombre}:\n{}", e.emit_to_string(&wgsl));
                fallas += 1;
                continue;
            }
        };
        let palabras = naga::back::spv::write_vec(&modulo, &info, &naga::back::spv::Options::default(), None).expect("naga no generó SPIR-V");
        let bytes: Vec<u8> = palabras.iter().flat_map(|p| p.to_le_bytes()).collect();
        fs::write(base.join("spv").join(format!("{nombre}.spv")), &bytes).expect("no se pudo escribir el SPIR-V");
        println!("{nombre}: {} palabras, {} bytes", bytes.len() / 4, bytes.len());
    }
    if fallas > 0 {
        std::process::exit(1);
    }
}
