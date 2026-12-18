//! Prueba de persistencia entre reinicios: deja marcas y comprueba que sobreviven.
use super::*;

pub(super) fn ruta_estado(home: &Path) -> PathBuf {
    home.join(".local/share/solh/prueba-persistencia.json")
}

pub(super) fn marca_aleatoria() -> String {
    let mut b = [0u8; 8];
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = f.read_exact(&mut b);
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub(super) fn paquete_instalado(p: &str, sis: &Sistema) -> bool {
    let orden = Orden::nueva("dpkg-query")
        .args(["-W", "-f=${Status}", p])
        .plazo(Duration::from_secs(10))
        .cualquier_estado()
        .si_simula(if crate::simulacion::instalado(p) {
            "install ok installed"
        } else {
            ""
        });
    sis.ejecutar(&orden)
        .is_ok_and(|t| t.contains("install ok installed"))
}

/// `iniciar [PAQUETE]` o `verificar`. Devuelve el texto a mostrar y si todo salió bien.
pub fn persistencia(
    args: &[String],
    home: &Path,
    e: &Entorno,
    instalado: &dyn Fn(&str) -> bool,
) -> Result<(String, bool), String> {
    let estado = ruta_estado(home);
    let boot_id = leer(&e.proc_.join("sys/kernel/random/boot_id"));
    match args.first().map(String::as_str) {
        Some("iniciar") => {
            if estado.exists() && !args.iter().any(|a| a == "--reiniciar") {
                return Err("Ya hay una prueba en curso: usa `verificar`, o `iniciar --reiniciar` para empezar de nuevo.".into());
            }
            let paquete = args
                .iter()
                .skip(1)
                .find(|a| !a.starts_with("--"))
                .cloned()
                .unwrap_or_else(|| "cowsay".into());
            let marca = marca_aleatoria();
            let archivo = home.join("Documentos/PRUEBA-USB-persistencia.txt");
            let ajuste = home.join(".config/solh/prueba-ajuste");
            for (p, c) in [
                (
                    &archivo,
                    format!("Archivo de prueba de persistencia de SOLH. Marca: {marca}\n"),
                ),
                (&ajuste, format!("{marca}\n")),
            ] {
                fs::create_dir_all(p.parent().unwrap()).map_err(|er| er.to_string())?;
                fs::write(p, c).map_err(|er| format!("{}: {er}", p.display()))?;
            }
            fs::create_dir_all(estado.parent().unwrap()).map_err(|er| er.to_string())?;
            let json = serde_json::json!({ "marca": marca, "archivo": archivo, "ajuste": ajuste, "paquete": paquete, "arranques": [boot_id] });
            fs::write(&estado, serde_json::to_string_pretty(&json).unwrap())
                .map_err(|er| er.to_string())?;
            Ok((format!("Prueba iniciada.\n  • Archivo: {}\n  • Ajuste:  {}\n  • Falta un paso a mano (necesita administrador): sudo apt-get install -y {paquete}\nDespués reinicia la PC (varias veces, también apagando y encendiendo) y ejecuta:\n  solhd diagnostico persistencia verificar\n", archivo.display(), ajuste.display(), ), true))
        }
        Some("verificar") => {
            let t = fs::read_to_string(&estado).map_err(|_| {
                "No hay una prueba iniciada: ejecuta `solhd diagnostico persistencia iniciar`."
                    .to_string()
            })?;
            let mut j: serde_json::Value = serde_json::from_str(&t)
                .map_err(|_| "El archivo de la prueba está dañado.".to_string())?;
            let marca = j["marca"].as_str().unwrap_or("").to_string();
            let mut arranques: Vec<String> = j["arranques"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            if !boot_id.is_empty() && !arranques.contains(&boot_id) {
                arranques.push(boot_id);
            }
            j["arranques"] = serde_json::json!(arranques);
            fs::write(&estado, serde_json::to_string_pretty(&j).unwrap())
                .map_err(|er| er.to_string())?;
            let contiene = |k: &str| {
                j[k].as_str()
                    .map(|p| fs::read_to_string(p).unwrap_or_default().contains(&marca))
                    .unwrap_or(false)
            };
            let paquete = j["paquete"].as_str().unwrap_or("").to_string();
            let (a, b, c) = (contiene("archivo"), contiene("ajuste"), instalado(&paquete));
            let mut s = format!("Arranques distintos desde que se inició la prueba: {} (reinicios sobrevividos: {})\n", arranques.len(), arranques.len().saturating_sub(1));
            for (ok, txt) in [
                (a, "el archivo creado sigue ahí".to_string()),
                (b, "el ajuste guardado sigue ahí".to_string()),
                (c, format!("el paquete {paquete} sigue instalado")),
            ] {
                s.push_str(&format!("  [{}] {txt}\n", if ok { "ok" } else { "FALLA" }));
            }
            if arranques.len() < 2 {
                s.push_str(
                    "Todavía no hubo ningún reinicio: reinicia y vuelve a ejecutar `verificar`.\n",
                );
            }
            Ok((s, a && b && c && arranques.len() >= 2))
        }
        _ => Err("Uso: solhd diagnostico persistencia iniciar [PAQUETE] | verificar".into()),
    }
}
