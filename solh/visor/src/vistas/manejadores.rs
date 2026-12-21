//! Los manejadores de CEF de las vistas: pedidos, permisos, pantalla, carga, teclado, foco, menú contextual, descargas, diálogos y el cliente que los reúne.
//! Cada uno decide según el [`Rol`] de la vista. Las descargas viven en `descargas`.
use super::descargas::*;
use super::*;

/// Los textos de una lista de CEF. Hay que **tomarla** (`mem::take`) y no clonarla: en el crate `cef`, `CefStringList::clone` deja una copia «prestada» que `into_iter`
/// no puede recorrer, así que devuelve una lista vacía (los favicons de las pestañas nunca llegaban).
pub(super) fn textos(lista: Option<&mut CefStringList>) -> Vec<String> {
    lista
        .map(|l| std::mem::take(l).into_iter().collect())
        .unwrap_or_default()
}

// Las páginas de un servidor local cambian a cada guardado: sin esto, una copia guardada por un servidor que no manda `Cache-Control`
// se da por «fresca» durante horas y la Vista web no muestra lo nuevo. Devolver `CONTINUE` es obligatorio: el valor por omisión es `CANCEL`.
wrap_resource_request_handler! {
    struct SinCache;

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            if let Some(r) = request {
                // SetFlags también reconstruye el modo de credenciales en CEF: puede invalidar
                // una navegación o cambiar un fetch con credentials: omit. Solo pedimos revalidar.
                let anterior = CefString::from(&r.header_by_name(Some(&cs("Cache-Control")))).to_string();
                let cache = if anterior.split(',').any(|d| d.trim().eq_ignore_ascii_case("no-cache")) {
                    anterior
                } else if anterior.trim().is_empty() {
                    "no-cache".to_string()
                } else {
                    format!("{anterior}, no-cache")
                };
                r.set_header_by_name(Some(&cs("Cache-Control")), Some(&cs(&cache)), 1);
            }
            ReturnValue::CONTINUE
        }
    }
}

wrap_request_handler! {
    struct Pedidos {
        rol: Rol,
    }

    impl RequestHandler {
        // Sitios y proxies que piden usuario y contraseña: solo en pestañas del Navegador y vistas web; lo demás se cancela, como antes.
        // CEF llama aquí desde su hilo de red: la pregunta al usuario se pasa al de interfaz.
        fn auth_credentials(
            &self,
            _browser: Option<&mut Browser>,
            origin_url: Option<&CefString>,
            is_proxy: ::std::os::raw::c_int,
            host: Option<&CefString>,
            port: ::std::os::raw::c_int,
            realm: Option<&CefString>,
            _scheme: Option<&CefString>,
            callback: Option<&mut AuthCallback>,
        ) -> ::std::os::raw::c_int {
            if !matches!(self.rol, Rol::Pestana(_) | Rol::App(_)) {
                return 0;
            }
            let Some(cb) = callback else { return 0 };
            let texto = |t: Option<&CefString>| t.map(|t| t.to_string()).unwrap_or_default();
            let desafio = crate::dialogo_clave::Desafio {
                sitio: format!("{}:{port}", texto(host)),
                zona: texto(realm).chars().take(120).collect(),
                proxy: is_proxy != 0,
                insegura: texto(origin_url).starts_with("http://"),
            };
            let cb = cb.clone();
            en_ui(move || crate::dialogo_clave::pedir(desafio, cb));
            1
        }

        // Solo la Vista web del editor y solo hacia la propia máquina: el resto de las vistas conserva su caché.
        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            let editor_web = matches!(&self.rol, Rol::App(d) if d.id == "editor-web");
            let destino = request.map(|r| CefString::from(&r.url()).to_string())?;
            (editor_web && es_servidor_local(&destino)).then(SinCache::new)
        }

        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            user_gesture: ::std::os::raw::c_int,
            is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let (Some(b), Some(f), Some(r)) = (browser, frame, request) else { return 0 };
            let destino = CefString::from(&r.url()).to_string();
            let (gesto, redireccion, principal) = (user_gesture != 0, is_redirect != 0, f.is_main() != 0);
            let cancelar = match &self.rol {
                Rol::Escritorio => visor::antes_de_navegar(b, &destino, principal, gesto, redireccion),
                Rol::App(d) => webapps::antes_de_navegar(d, b, &destino, gesto, redireccion, principal),
                Rol::Acceso(_) => !(webapps::es_https(&destino) || destino == "about:blank"),
                Rol::Pestana(_) => !navegador::navegacion_propia(&destino),
                Rol::Inspector => !url_del_inspector(&destino),
                Rol::Archivo => es_remoto(&destino),
                Rol::Sso => !crate::sso_vpn::es_https(&destino) && destino != "about:blank",
                // Solo su propia página `data:`; una fila pulsada navega a una dirección que se intercepta y no se carga.
                Rol::Sugerencias => !destino.starts_with("data:") && !navegador::sugerencia_pulsada(&destino),
            };
            cancelar as _
        }

        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            user_gesture: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let destino = target_url.map(|u| u.to_string()).unwrap_or_default();
            let gesto = user_gesture != 0;
            let principal = frame.is_some_and(|f| f.is_main() != 0);
            match &self.rol {
                Rol::Escritorio => {
                    visor::ventana_nueva(&destino, gesto);
                }
                Rol::App(d) | Rol::Acceso(d) => {
                    webapps::ventana_nueva_de(d, "", &destino, gesto, false, principal);
                }
                Rol::Pestana(id) => navegador::abrir_en_pestana_nueva(id, &destino, gesto),
                Rol::Archivo | Rol::Inspector | Rol::Sugerencias | Rol::Sso => {}
            }
            // Ninguna vista abre ventanas por su cuenta: o va al Navegador SOLH o se descarta.
            1
        }

        fn on_render_process_terminated(
            &self,
            browser: Option<&mut Browser>,
            status: TerminationStatus,
            _error_code: ::std::os::raw::c_int,
            _error_string: Option<&CefString>,
        ) {
            let Some(b) = browser else { return };
            match &self.rol {
                Rol::Escritorio => visor::proceso_cayo(b, status),
                Rol::App(d) => webapps::proceso_cayo(d, b),
                Rol::Pestana(id) => navegador::proceso_cayo(id, b, status),
                _ => {}
            }
        }
    }
}

/// Solo el host de una dirección, para los mensajes de diagnóstico (nunca la ruta ni la consulta).
pub(super) fn host_de(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| "?".into())
}

wrap_permission_handler! {
    struct Permisos {
        rol: Rol,
    }

    impl PermissionHandler {
        fn on_request_media_access_permission(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(b), Some(cb)) = (browser, callback) else { return 0 };
            let pide = requesting_origin.map(|o| o.to_string()).unwrap_or_default();
            // Alloy has no default desktop picker. Only the configured Wayland portal may
            // handle trusted Editor Teams requests; never grant desktop audio or remember access.
            if requested_permissions & 12 != 0 {
                let portal_listo = std::env::var("SOLH_SCREENCAST_PORTAL").as_deref() == Ok("1")
                    && std::env::var_os("WAYLAND_DISPLAY").is_some()
                    && std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland");
                let allowed = match &self.rol {
                    Rol::App(d) => crate::pantalla_compartida::permisos(
                        d.id, &webapps::url_de(b), &pide, requested_permissions, portal_listo,
                    ),
                    _ => None,
                };
                registrar(format!("pantalla: pide {} (tipos {requested_permissions}) -> {}",
                    host_de(&pide), if allowed.is_some() { "portal" } else { "niega" }));
                if let Some(mask) = allowed {
                    cb.cont(mask);
                } else {
                    cb.cancel();
                }
                return 1;
            }
            // Pestañas del Navegador SOLH: micrófono y cámara (1 y 2) se le preguntan al usuario, salvo que ya los haya permitido para ese sitio; la captura de
            // pantalla (4 y 8), nunca.
            if let Rol::Pestana(id) = &self.rol {
                let (microfono, camara) = (requested_permissions & 1 != 0, requested_permissions & 2 != 0);
                if requested_permissions & !3 == 0 && navegador::medios_recordados(id, &webapps::url_de(b), &pide, camara, microfono) {
                    registrar(format!("medios: pide {} en una pestaña (tipos {requested_permissions}) -> acepta (permitido para el sitio)", host_de(&pide)));
                    cb.cont(requested_permissions);
                    return 1;
                }
                let espera = navegador::Espera::Medios(cb.clone(), requested_permissions);
                let preguntado = requested_permissions & !3 == 0 && navegador::preguntar_medios(id, &pide, camara, microfono, espera).is_none();
                registrar(format!("medios: pide {} en una pestaña (tipos {requested_permissions}) -> {}", host_de(&pide), if preguntado { "pregunta" } else { "niega" }));
                if !preguntado {
                    cb.cancel();
                }
                return 1;
            }
            // Camera/microphone policy is unchanged; desktop capture is handled separately above.
            let permitido = matches!(&self.rol, Rol::App(d) if webapps::medios_permitidos(d, &webapps::url_de(b), &pide));
            let acepta = permitido && requested_permissions & !3 == 0;
            // Diagnóstico (solo con `SOLH_VISOR_DEPURAR`): host de la página y de quien pide, sin rutas ni consultas.
            registrar(format!("medios: pide {} desde {} (tipos {requested_permissions}) -> {}", host_de(&pide), host_de(&webapps::url_de(b)), if acepta { "acepta" } else { "niega" }));
            if acepta {
                cb.cont(requested_permissions);
            } else {
                cb.cancel();
            }
            1
        }

        fn on_show_permission_prompt(
            &self,
            browser: Option<&mut Browser>,
            _prompt_id: u64,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(b), Some(cb)) = (browser, callback) else { return 0 };
            // Pestañas del Navegador SOLH: cámara y/o micrófono (y nada más) se preguntan al usuario cada vez; lo demás se niega.
            if let Rol::Pestana(id) = &self.rol {
                use sys::cef_permission_request_types_t as P;
                let mic = P::CEF_PERMISSION_TYPE_MIC_STREAM as u32;
                let cam = P::CEF_PERMISSION_TYPE_CAMERA_STREAM as u32;
                if requested_permissions != 0 && requested_permissions & !(mic | cam) == 0 {
                    let pide = requesting_origin.map(|o| o.to_string()).unwrap_or_default();
                    let espera = navegador::Espera::Aviso(cb.clone());
                    let preguntado = navegador::preguntar_medios(id, &pide, requested_permissions & cam != 0, requested_permissions & mic != 0, espera).is_none();
                    registrar(format!("permiso: pide {} en una pestaña (tipos {requested_permissions}) -> {}", host_de(&pide), if preguntado { "pregunta" } else { "niega" }));
                    if !preguntado {
                        cb.cont(PermissionRequestResult::DENY);
                    }
                    return 1;
                }
            }
            let permitido = match &self.rol {
                Rol::App(d) => webapps::permiso_permitido(d, &webapps::url_de(b), &requesting_origin.map(|o| o.to_string()).unwrap_or_default(), requested_permissions),
                Rol::Escritorio => requesting_origin.is_some_and(|o| visor::permiso_permitido(&o.to_string(), requested_permissions)),
                _ => false,
            };
            registrar(format!("permiso: pide {} (tipos {requested_permissions}) -> {}", host_de(&requesting_origin.map(|o| o.to_string()).unwrap_or_default()), if permitido { "acepta" } else { "niega" }));
            cb.cont(if permitido { PermissionRequestResult::ACCEPT } else { PermissionRequestResult::DENY });
            1
        }
    }
}

wrap_display_handler! {
    struct Pantalla {
        rol: Rol,
    }

    impl DisplayHandler {
        fn on_console_message(
            &self,
            _browser: Option<&mut Browser>,
            level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            // Solo con `SOLH_VISOR_DEPURAR` (como `enable_write_console_messages_to_stdout`) y solo las del escritorio y las aplicaciones.
            if matches!(self.rol, Rol::Escritorio | Rol::App(_)) {
                if let Some(m) = message {
                    registrar(format!("consola {level:?}: {m}"));
                }
            }
            0
        }

        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            if let (Rol::Pestana(id), Some(b)) = (&self.rol, browser) {
                navegador::favicon(id, b, textos(icon_urls));
            }
        }

        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            match (&self.rol, browser) {
                (Rol::Pestana(id), Some(b)) => navegador::titulo(id, b, title.map(|t| t.to_string()).unwrap_or_default()),
                (Rol::App(d), Some(b)) => webapps::titulo(d, b, &title.map(|t| t.to_string()).unwrap_or_default()),
                (Rol::Archivo, _) => {
                    if let (Some(w), Some(t)) = (ventana(), title) {
                        w.set_title(Some(t));
                    }
                }
                _ => {}
            }
        }

        fn on_address_change(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            let (Some(b), Some(f), Some(u)) = (browser, frame, url) else { return };
            if f.is_main() == 0 {
                return;
            }
            match &self.rol {
                Rol::Pestana(id) => navegador::direccion(id, b, u.to_string()),
                Rol::App(d) => webapps::direccion(d, b, &u.to_string()),
                _ => {}
            }
        }

        fn on_loading_progress_change(&self, browser: Option<&mut Browser>, progress: f64) {
            if let (Rol::Pestana(id), Some(b)) = (&self.rol, browser) {
                navegador::progreso(id, b, progress);
            }
        }
    }
}

wrap_load_handler! {
    struct Carga {
        rol: Rol,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            can_go_back: ::std::os::raw::c_int,
            can_go_forward: ::std::os::raw::c_int,
        ) {
            if let (Rol::Pestana(id), Some(b)) = (&self.rol, browser) {
                navegador::carga(id, b, is_loading != 0, can_go_back != 0, can_go_forward != 0);
            }
        }

        fn on_load_start(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _transition_type: TransitionType) {
            let (Some(_), Some(f)) = (browser, frame) else { return };
            match (&self.rol, f.is_main() != 0) {
                (Rol::Pestana(id), true) => {
                    navegador::reiniciar_favicon(id);
                    navegador::visita(id, &CefString::from(&f.url()).to_string());
                },
                (Rol::Escritorio, true) => visor::empieza(f),
                _ => {}
            }
        }

        fn on_load_end(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _http_status_code: ::std::os::raw::c_int) {
            let (Some(b), Some(f)) = (browser, frame) else { return };
            match &self.rol {
                Rol::Escritorio => {
                    if f.is_main() != 0 {
                        visor::cargado(f);
                    }
                }
                Rol::Pestana(_) => navegador::pagina_cargada(f),
                Rol::App(d) => webapps::pagina_cargada(d, b, f),
                Rol::Sugerencias if f.is_main() != 0 => navegador::sugerencias_cargada(),
                Rol::Sso if f.is_main() != 0 => crate::sso_vpn::pagina_cargada(),
                _ => {}
            }
        }

        fn on_load_error(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            let (Some(b), Some(f)) = (browser, frame) else { return };
            if f.is_main() == 0 {
                return;
            }
            let codigo = *error_code.as_ref() as i32;
            let url = failed_url.map(|u| u.to_string()).unwrap_or_default();
            let texto = error_text.map(|t| t.to_string()).unwrap_or_default();
            match &self.rol {
                Rol::Escritorio => visor::fallo_de_carga(b, codigo, &url, &texto),
                Rol::Pestana(_) => navegador::fallo_de_carga(f, codigo, &url, &texto),
                _ => {}
            }
        }
    }
}

wrap_keyboard_handler! {
    struct Teclado {
        rol: Rol,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut sys::XEvent>,
            _is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let (Some(b), Some(e)) = (browser, event) else { return 0 };
            // Solo la pulsación (no el soltado ni el carácter).
            if e.type_ != KeyEventType::RAWKEYDOWN {
                return 0;
            }
            match &self.rol {
                Rol::Escritorio => visor::tecla(b, e.windows_key_code, e.modifiers) as _,
                Rol::Pestana(id) => navegador::tecla(id, b, e.windows_key_code, e.modifiers) as _,
                _ => 0,
            }
        }
    }
}

wrap_focus_handler! {
    struct Foco {
        rol: Rol,
    }

    impl FocusHandler {
        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            // Cuando la página toma el teclado (clic en ella), la ventana del navegador pasa al frente en el shell.
            if let Rol::Pestana(id) = &self.rol {
                navegador::tomo_el_foco(id);
            }
        }
    }
}

wrap_context_menu_handler! {
    struct Menu {
        rol: Rol,
    }

    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            if matches!(self.rol, Rol::Pestana(_)) {
                if let Some(m) = model {
                    // CEF no trae «Guardar imagen como…»: sobre una imagen con dirección propia, se suma y baja el archivo por el gestor de descargas.
                    if let Some(p) = params {
                        let enlace = CefString::from(&p.link_url()).to_string();
                        if !enlace.is_empty() && navegador::url_web(&enlace) {
                            if m.count() > 0 {
                                m.insert_item_at(0, MenuId::USER_FIRST.get_raw() as i32 + 2, Some(&cs("Abrir enlace en una pestaña nueva")));
                                m.insert_separator_at(1);
                            } else {
                                m.add_item(MenuId::USER_FIRST.get_raw() as i32 + 2, Some(&cs("Abrir enlace en una pestaña nueva")));
                            }
                        }
                        let url = CefString::from(&p.source_url()).to_string();
                        if p.media_type() == ContextMenuMediaType::IMAGE && !url.is_empty() {
                            if m.count() > 0 {
                                m.add_separator();
                            }
                            m.add_item(MenuId::USER_FIRST.get_raw() as i32 + 1, Some(&cs("Descargar imagen")));
                        }
                    }
                    if m.count() > 0 {
                        m.add_separator();
                    }
                    m.add_item(MenuId::USER_FIRST.get_raw() as i32, Some(&cs("Inspeccionar")));
                }
                return;
            }
            // El escritorio conserva el menú nativo solo en texto editable o seleccionado (copiar, pegar, correcciones): en el resto, el shell tiene sus menús.
            if !matches!(self.rol, Rol::Escritorio) {
                return;
            }
            let (Some(p), Some(m)) = (params, model) else { return };
            let seleccion = !CefString::from(&p.selection_text()).to_string().is_empty();
            let enlace = !CefString::from(&p.link_url()).to_string().is_empty();
            let util = (p.is_editable() != 0 || seleccion) && !enlace;
            if !util {
                m.clear();
            }
        }

        fn on_context_menu_command(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            command_id: i32,
            _event_flags: EventFlags,
        ) -> i32 {
            let guardar = command_id == MenuId::USER_FIRST.get_raw() as i32 + 1;
            let nueva = command_id == MenuId::USER_FIRST.get_raw() as i32 + 2;
            if !matches!(self.rol, Rol::Pestana(_)) || (!guardar && !nueva && command_id != MenuId::USER_FIRST.get_raw() as i32) {
                return 0;
            }
            let (Some(b), Some(p)) = (browser, params) else { return 0 };
            if let (true, Rol::Pestana(id)) = (nueva, &self.rol) {
                navegador::abrir_en_pestana_nueva(id, &CefString::from(&p.link_url()).to_string(), true);
                return 1;
            }
            let Some(host) = b.host() else { return 0 };
            if guardar {
                host.start_download(Some(&CefString::from(&p.source_url())));
                return 1;
            }
            let punto = Point { x: p.xcoord(), y: p.ycoord() };
            let mut cliente = Cliente::new(Rol::Inspector);
            host.show_dev_tools(
                Some(&WindowInfo::default()),
                Some(&mut cliente),
                Some(&BrowserSettings::default()),
                Some(&punto),
            );
            1
        }
    }
}

wrap_download_handler! {
    struct Descargas {
        rol: Rol,
    }

    impl DownloadHandler {
        // CEF las prohíbe por omisión (sin esto `on_before_download` ni se llama y la descarga se pierde sin avisar). A esta altura la política de navegación
        // (`on_before_browse`) ya dejó pasar la dirección; el destino lo fija `on_before_download`.
        fn can_download(&self, _browser: Option<&mut Browser>, _url: Option<&CefString>, _request_method: Option<&CefString>) -> ::std::os::raw::c_int {
            (!matches!(self.rol, Rol::Archivo)) as _
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(item), Some(cb)) = (download_item, callback) else { return 0 };
            let sugerido = suggested_name.map(|n| n.to_string()).unwrap_or_default();
            let admitida = INICIOS.with(|i| admitir_descarga(&mut i.borrow_mut(), Instant::now()));
            match admitida.then(|| destino_descarga(&sugerido)).flatten() {
                Some(ruta) => {
                    DESTINOS.with(|d| d.borrow_mut().insert(item.id(), ruta.clone()));
                    cb.cont(Some(&cs(&ruta.to_string_lossy())), 0);
                    avisar_descarga_en(&self.rol, item, "en curso", None, true, Some(&ruta.to_string_lossy()));
                    1
                }
                None => {
                    let motivo = if admitida { "No hay dónde guardar la descarga" } else { "Demasiadas descargas seguidas: espera un minuto" };
                    registrar(format!("descarga rechazada: {motivo}"));
                    RECHAZADAS.with(|r| r.borrow_mut().insert(item.id()));
                    avisar_descarga(&self.rol, item, "fallida", Some(motivo), true);
                    // Con el estilo Alloy, devolver falso la cancela. Seguir con una ruta vacía la guardaría en la carpeta temporal.
                    0
                }
            }
        }

        fn on_download_updated(&self, _browser: Option<&mut Browser>, download_item: Option<&mut DownloadItem>, callback: Option<&mut DownloadItemCallback>) {
            let Some(item) = download_item else { return };
            let id = item.id();
            let acabo = item.is_complete() != 0 || item.is_canceled() != 0 || item.is_interrupted() != 0;
            if RECHAZADAS.with(|r| r.borrow().contains(&id)) {
                // Ya se avisó por qué: solo se asegura la cancelación.
                if let Some(cb) = callback {
                    cb.cancel();
                }
                DESCARGAS.with(|d| d.borrow_mut().remove(&id));
                if acabo {
                    RECHAZADAS.with(|r| r.borrow_mut().remove(&id));
                }
            } else if item.is_complete() != 0 {
                avisar_descarga(&self.rol, item, "terminada", None, true);
                DESCARGAS.with(|d| d.borrow_mut().remove(&id));
            } else if item.is_canceled() != 0 {
                avisar_descarga(&self.rol, item, "cancelada", None, true);
                DESCARGAS.with(|d| d.borrow_mut().remove(&id));
            } else if item.is_interrupted() != 0 {
                registrar(format!("descarga fallida (motivo {})", *item.interrupt_reason().as_ref() as i32));
                avisar_descarga(&self.rol, item, "fallida", Some("La descarga se interrumpió"), true);
                DESCARGAS.with(|d| d.borrow_mut().remove(&id));
            } else {
                if let Some(cb) = callback {
                    DESCARGAS.with(|d| d.borrow_mut().insert(id, cb.clone()));
                }
                avisar_descarga(&self.rol, item, "en curso", None, false);
            }
            if acabo {
                DESTINOS.with(|d| d.borrow_mut().remove(&id));
            }
            if matches!(self.rol, Rol::Pestana(_)) && !hay_descargas() {
                navegador::descarga_termino();
            }
        }
    }
}

// File choosers of every view go to the shell's picker (see `dialogo_archivos`), never to CEF's GTK dialog.
wrap_dialog_handler! {
    struct Dialogos;

    impl DialogHandler {
        fn on_file_dialog(
            &self,
            _browser: Option<&mut Browser>,
            mode: FileDialogMode,
            title: Option<&CefString>,
            default_file_path: Option<&CefString>,
            accept_filters: Option<&mut CefStringList>,
            accept_extensions: Option<&mut CefStringList>,
            accept_descriptions: Option<&mut CefStringList>,
            callback: Option<&mut FileDialogCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            // `take` keeps CEF's borrowed list (reading it does not free it); `clone` would copy the opaque C struct by value.
            let lista = textos;
            let texto = |t: Option<&CefString>| t.map(|t| t.to_string()).unwrap_or_default();
            dialogo_archivos::pedir(
                mode,
                &texto(title),
                &texto(default_file_path),
                &lista(accept_filters),
                &lista(accept_extensions),
                &lista(accept_descriptions),
                cb.clone(),
            );
            1
        }
    }
}

// «¿Deseas abandonar el sitio?»: lo pregunta el shell con su propio diálogo (ver `dialogo_salir`). Alert, confirm y prompt siguen siendo de CEF.
wrap_jsdialog_handler! {
    struct DialogosJs;

    impl JsdialogHandler {
        fn on_before_unload_dialog(
            &self,
            _browser: Option<&mut Browser>,
            _message_text: Option<&CefString>,
            is_reload: ::std::os::raw::c_int,
            callback: Option<&mut JsdialogCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            crate::dialogo_salir::pedir(is_reload != 0, cb.clone()) as _
        }

        // Chromium cancela el aviso sin pasar por el shell (la página navegó o se cerró): hay que destapar las vistas, o la de Teams no vuelve a verse.
        fn on_reset_dialog_state(&self, _browser: Option<&mut Browser>) {
            crate::dialogo_salir::descartar();
        }

        fn on_dialog_closed(&self, _browser: Option<&mut Browser>) {
            crate::dialogo_salir::descartar();
        }
    }
}

wrap_client! {
    pub struct Cliente {
        rol: Rol,
    }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(Vida::new(self.rol.clone()))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(Pedidos::new(self.rol.clone()))
        }

        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(Permisos::new(self.rol.clone()))
        }

        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(Pantalla::new(self.rol.clone()))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(Carga::new(self.rol.clone()))
        }

        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(Teclado::new(self.rol.clone()))
        }

        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(Foco::new(self.rol.clone()))
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(Menu::new(self.rol.clone()))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(Descargas::new(self.rol.clone()))
        }

        fn dialog_handler(&self) -> Option<DialogHandler> {
            Some(Dialogos::new())
        }

        fn jsdialog_handler(&self) -> Option<JsdialogHandler> {
            Some(DialogosJs::new())
        }

        fn print_handler(&self) -> Option<PrintHandler> {
            Some(crate::imprimir::Impresion::new())
        }

        fn on_process_message_received(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> ::std::os::raw::c_int {
            let (Rol::Escritorio, Some(b), Some(f), Some(m)) = (&self.rol, browser, frame, message) else { return 0 };
            // Solo el marco principal del shell puede hablarle al visor: el resto de los mensajes se descarta (ver `motor::mensaje_del_puente`).
            if let Some((canal, datos)) = motor::mensaje_del_puente(shell_id(), b, f, m) {
                visor::puente(&canal, &datos);
            }
            1
        }
    }
}

// ───────────────────────────── descargas ─────────────────────────────
