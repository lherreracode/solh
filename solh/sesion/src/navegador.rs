//! Puerta de entrada del Navegador SOLH desde fuera del escritorio (`solhd` y `xdg-open`). El navegador es una ventana del shell, así que no se lanza nada: el pedido
//! va al visor de la sesión por su socket (`solh_comun::navegador`), que trae el escritorio al frente y abre la dirección en una pestaña nueva.
pub fn ejecutar(args: &[String]) -> i32 {
    let url = match args {
        [] => None,
        [app] if app == "navegador" => None,
        [app, url] if app == "navegador" && solh_comun::url_externa::es_valida(url) => {
            Some(url.as_str())
        }
        _ => {
            eprintln!("Uso: solh-sesion navegador navegador [URL HTTP o HTTPS sin credenciales]");
            return 2;
        }
    };
    match solh_comun::navegador::pedir(url) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("No se pudo pedir al escritorio que abra el Navegador SOLH: {e}");
            1
        }
    }
}
