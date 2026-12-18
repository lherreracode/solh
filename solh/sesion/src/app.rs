//! La aplicación del kiosk: espera al solhd que arrancó `wsession` y lanza el visor (`solh-visor`: CEF o, en equipos que todavía no cambiaron de motor, GTK 4 + WebKitGTK 6.0) a pantalla completa.
//! El Navegador SOLH es una ventana del shell: las páginas las dibuja el mismo visor.
//! Si el visor falla, se registra el código de salida y el supervisor (`kiosk`) reintenta.
//! Su código de salida se guarda para el supervisor.
use crate::util::*;
use std::collections::HashMap;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Variables de entorno del visor que salen de `/etc/solh/kiosk.conf` y de la línea de órdenes del kernel (el visor decide el resto:
/// `SOLH_VISOR_GPU` fija la aceleración —`0` la apaga, `1` la fuerza— y, sin ella, el visor la usa si hay `/dev/dri/renderD*` y un driver probado; ver `usar_gpu`).
/// Devuelve pares (nombre, valor); `SOLH_VISOR_ESCALA` es el factor de `solh.escala=` (zoom de página, como antes `--force-device-scale-factor`).
pub fn entorno_visor(conf: &HashMap<String, String>, linea: &str) -> Vec<(&'static str, String)> {
    let mut e = Vec::new();
    if let Some(g) = conf
        .get("SOLH_VISOR_GPU")
        .map(|g| g.trim())
        .filter(|g| matches!(*g, "0" | "1"))
    {
        e.push(("SOLH_VISOR_GPU", g.to_string()));
    }
    if let Some(z) = escala_de(linea) {
        e.push(("SOLH_VISOR_ESCALA", z));
    }
    e
}

/// ¿Está instalada la biblioteca de WebKitGTK 6.0 que necesita el visor? La de solh-webkit (la única de la imagen, que el visor carga por rpath) o, en una
/// máquina de desarrollo, la de Debian en las carpetas de bibliotecas de las arquitecturas de SOLH.
pub fn hay_webkit(lib: &std::path::Path) -> bool {
    ["solh-webkit/lib", "x86_64-linux-gnu", "aarch64-linux-gnu"]
        .iter()
        .any(|a| lib.join(a).join("libwebkitgtk-6.0.so.4").exists())
}

/// ¿Hay un motor web para el visor? CEF (`solh-cef`) o WebKitGTK (ver [`hay_webkit`]). Durante el cambio de motor sirve cualquiera de los dos.
pub fn hay_motor_web(lib: &std::path::Path) -> bool {
    solh_comun::motor_web::cef_instalado(lib) || hay_webkit(lib)
}

/// Dirección que abre el visor. Con una de /etc/solh/kiosk.conf se usa tal cual; si no, el shell de solhd con su token.
pub fn direccion(configurada: &str, generacion: bool, token: &str) -> String {
    if !configurada.is_empty() && !generacion {
        return configurada.to_string();
    }
    format!(
        "http://127.0.0.1:7878/{}#{}",
        if generacion { "?dev=1" } else { "" },
        token
    )
}

pub fn ejecutar() -> i32 {
    let conf = kiosk_conf();
    let mut url = conf.get("SOLH_URL").cloned().unwrap_or_default();
    let ejecucion = ejecucion_dir();
    // Sin visor ni WebKitGTK no hay escritorio: se dice qué falta (queda en kiosk.log) y el supervisor reintenta o se rinde.
    if !hay_motor_web(std::path::Path::new("/usr/lib")) {
        eprintln!("Falta el motor web del escritorio (solh-cef o, en equipos anteriores, solh-webkit). Instalarlo desde la Tienda, con «sudo apt-get install solh-base», o reconstruir la imagen con ./construir.sh.");
        return 1;
    }
    let visor = bin_dir().join("solh-visor");
    if !std::fs::metadata(&visor).is_ok_and(|m| m.is_file()) {
        eprintln!("Falta {}: el escritorio necesita solh-visor (paquetes solh-base y solh-webkit). Reinstalar solh-base o, en --dev, usar ./solh.sh --dev-update.", visor.display());
        return 1;
    }
    // La resolución sigue a la ventana del anfitrión mientras dure la sesión (en su propio grupo de procesos).
    // SAFETY: pre_exec corre entre fork y exec: la clausura solo llama a setsid, que es seguro en ese punto.
    let pantalla = unsafe {
        Command::new(yo())
            .arg("pantalla")
            .stdin(Stdio::null())
            .pre_exec(|| {
                libc::setsid();
                Ok(())
            })
            .spawn()
    }
    .ok();
    // solhd lo arranca `wsession` antes, para solapar su inicio con la pantalla de acceso.
    // Publica el token cuando ya escucha; el shell lo recibe en el fragmento de la URL (no viaja al servidor).
    // Se sondea cada 10 ms (antes 100 ms) con un tope de 1 s: el token suele estar listo en los primeros milisegundos.
    let token = ejecucion.join("solh.token");
    for _ in 0..100 {
        if std::fs::metadata(&token).is_ok_and(|m| m.len() > 0) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let token_val = std::fs::read_to_string(&token)
        .unwrap_or_default()
        .trim()
        .to_string();
    if token_val.is_empty() {
        eprintln!("solhd no publicó el token de sesión en 1 s.");
        return 1;
    }
    let generacion = std::env::var("SOLH_GENERACION")
        .ok()
        .filter(|g| !g.is_empty());
    if generacion.is_some() {
        url.clear();
    }
    let url = direccion(&url, generacion.is_some(), &token_val);
    // La dirección de sesión (con el token en el fragmento) viaja en el entorno del visor, no en su línea de órdenes (que cualquiera puede leer en /proc).
    let mut orden = Command::new(&visor);
    orden
        .env("LC_ALL", "es_AR.UTF-8")
        .env("GDK_BACKEND", "wayland")
        .env("MALLOC_ARENA_MAX", "2")
        .env("SOLH_VISOR_URL", &url)
        .stdin(Stdio::null());
    // Alt+Tab avisa al visor con SIGUSR1, y JavaScriptCore usa esa misma señal (la 10) para frenar sus hilos al recolectar memoria: su manejador pisa el nuestro
    // («Overriding existing handler for signal 10» en kiosk.log) y el SIGUSR1 de Alt+Tab lo tumbaba con un fallo de segmento. Se le da otra señal (de tiempo real).
    // Si ya viene fijada desde fuera, manda esa.
    if std::env::var_os("JSC_SIGNAL_FOR_GC").is_none() {
        orden.env("JSC_SIGNAL_FOR_GC", "40");
    }
    // NVIDIA propietario: por omisión el driver espera a la GPU y al vsync girando en bucle (spin), y con el escritorio de 3840×1084 sobre dos placas (PRIME)
    // el compositor de WebKit y el hilo de GTK llegaban a ~95 % y ~86 % de un núcleo en cada ráfaga de repintado. USLEEP los hace dormir mientras esperan:
    // misma imagen y misma cadencia, mucha menos CPU. Los demás drivers ignoran la variable; si ya viene fijada desde fuera, manda esa.
    if std::env::var_os("__GL_YIELD").is_none() {
        orden.env("__GL_YIELD", "USLEEP");
    }
    for (k, v) in entorno_visor(&conf, &cmdline()) {
        orden.env(k, v);
    }
    let mut visor_proc = match orden.spawn() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("No se pudo iniciar el visor ({}): {e}", visor.display());
            return 1;
        }
    };
    // En desarrollo, cuando se publica una generación nueva se cierra el visor para que el supervisor reinicie la sesión.
    let vigia_activo = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    if let Some(g) = &generacion {
        let (g, pid, activo) = (g.clone(), visor_proc.id() as i32, vigia_activo.clone());
        std::thread::spawn(move || {
            while activo.load(std::sync::atomic::Ordering::Relaxed)
                && std::fs::read_to_string("/mnt/solh-runtime/actual")
                    .map(|t| t.trim() == g)
                    .unwrap_or(false)
            {
                std::thread::sleep(Duration::from_secs(1));
            }
            if activo.load(std::sync::atomic::Ordering::Relaxed) {
                // SAFETY: kill solo envía una señal: no accede a la memoria del proceso.
                unsafe { libc::kill(pid, libc::SIGTERM) };
            }
        });
    }
    let mut codigo_final = visor_proc.wait().map(codigo).unwrap_or(1);
    if codigo_final != 0 {
        eprintln!("{} El visor terminó con código {codigo_final}. Causas frecuentes: 69 no cargó el shell, 70 cayó el proceso web, 3 sin sesión gráfica, 2 sin dirección, 127 faltan bibliotecas; el detalle está en las líneas «solh-visor:» de este registro.", fecha_hora());
    }
    vigia_activo.store(false, std::sync::atomic::Ordering::Relaxed);
    if let Some(g) = &generacion {
        if std::fs::read_to_string("/mnt/solh-runtime/actual")
            .map(|t| t.trim() != g)
            .unwrap_or(true)
        {
            codigo_final = 75;
        }
    }
    if let Some(p) = pantalla {
        // SAFETY: kill solo envía una señal: no accede a la memoria del proceso. Con pid negativo apunta al grupo de procesos de la pantalla, que lidera ese hijo.
        unsafe { libc::kill(-(p.id() as i32), libc::SIGTERM) };
    }
    let _ = std::fs::write(ejecucion.join("solh-app.exit"), format!("{codigo_final}\n"));
    // `wsession` termina con esta aplicación y `labwc -S` se cierra solo.
    codigo_final
}

