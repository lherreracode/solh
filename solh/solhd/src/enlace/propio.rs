//! Este equipo: su huella, su ficha, su dirección en la red local y las órdenes con sudo.
use super::*;

/// La huella del certificado de Lan Mouse de este equipo (`~/.config/lan-mouse/lan-mouse.pem`, lo crea Lan Mouse la primera vez que arranca).
pub(super) fn huella_propia() -> Option<String> {
    let pem =
        std::fs::read_to_string(entorno::casa()?.join(".config/lan-mouse/lan-mouse.pem")).ok()?;
    let cuerpo = pem
        .split("-----BEGIN CERTIFICATE-----")
        .nth(1)?
        .split("-----END CERTIFICATE-----")
        .next()?;
    use base64::Engine;
    let limpio: String = cuerpo.chars().filter(|c| !c.is_whitespace()).collect();
    let der = base64::engine::general_purpose::STANDARD
        .decode(limpio)
        .ok()?;
    Some(protocolo::huella_de(&der))
}

pub(super) fn ficha_propia() -> Result<Ficha, Error> {
    let huella = huella_propia().ok_or_else(|| Error::Http(409, "Falta el certificado de mouse y teclado de este equipo (Lan Mouse todavía no arrancó).".into()))?;
    let nombre = std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|t| t.trim().to_string())
        .ok()
        .filter(|n| protocolo::nombre_valido(n))
        .unwrap_or_else(|| "SOLH".into());
    // La clave de la carpeta es nueva en cada unión. La llave de host la crea openssh-server al instalarse; sin ella, el otro no podrá montar
    // la carpeta de este equipo (todo lo demás funciona).
    let llave_host = std::fs::read_to_string("/etc/ssh/ssh_host_ed25519_key.pub")
        .map(|t| protocolo::llave_host_de(&t))
        .unwrap_or_default();
    Ok(Ficha {
        nombre,
        huella,
        clave: protocolo::clave_nueva(),
        llave_host,
    })
}

/// La IP de este equipo en su red local y el prefijo de esa red, de `ip -4 -o addr show scope global` (la primera dirección privada).
pub fn direccion_local(salida: &str) -> Option<(Ipv4Addr, u8)> {
    salida.lines().find_map(|l| {
        let mut partes = l.split_whitespace().skip_while(|p| *p != "inet").skip(1);
        let (ip, prefijo) = partes.next()?.split_once('/')?;
        let ip = ip.parse::<Ipv4Addr>().ok().filter(Ipv4Addr::is_private)?;
        let prefijo = prefijo
            .parse::<u8>()
            .ok()
            .filter(|p| (16..=32).contains(p))?;
        Some((ip, prefijo))
    })
}

/// La red de una dirección: `192.168.1.50/24` → `192.168.1.0/24`.
pub fn red_de(ip: Ipv4Addr, prefijo: u8) -> String {
    let mascara = u32::MAX.checked_shl(32 - prefijo as u32).unwrap_or(0);
    format!("{}/{prefijo}", Ipv4Addr::from(u32::from(ip) & mascara))
}

pub(super) fn local(sis: &Sistema) -> Result<(Ipv4Addr, u8), Error> {
    let orden = Orden::nueva("ip").args(["-4", "-o", "addr", "show", "scope", "global"]).env("LC_ALL", "C").plazo(PLAZO_RED)
        .si_simula("2: eth0    inet 192.168.1.50/24 brd 192.168.1.255 scope global eth0\\       valid_lft forever preferred_lft forever\n");
    let salida = sis.ejecutar(&orden).map_err(|_| {
        Error::Http(
            503,
            "No se pudo leer la dirección de red de este equipo.".into(),
        )
    })?;
    direccion_local(&salida)
        .ok_or_else(|| Error::Http(409, "Este equipo no está conectado a una red local.".into()))
}

/// `solh-admin` con la contraseña por la entrada estándar (la valida `sudo`), como Ajustes → Bloqueo → SSH.
pub(super) fn sudo_con_clave(sis: &Sistema, args: &[&str], clave: &str) -> Result<(), Error> {
    sudo_con_entrada(sis, args, format!("{clave}\n"))
}

/// Como `sudo_con_clave`; `entrada` empieza con la contraseña y puede seguir con lo que lee `solh-admin` (la clave de la carpeta).
pub(super) fn sudo_con_entrada(sis: &Sistema, args: &[&str], entrada: String) -> Result<(), Error> {
    let orden = Orden::nueva("sudo")
        .args(["-k", "-S", "-p", "", ADMIN])
        .args(args)
        .env("LC_ALL", "C")
        .entrada(entrada)
        .plazo(Duration::from_secs(30));
    let errores = match sis.ejecutar(&orden) {
        Ok(_) => return Ok(()),
        Err(Fallo::Vencio) => {
            return Err(Error::Http(
                504,
                "El cambio tardó demasiado y se canceló.".into(),
            ))
        }
        Err(Fallo::NoArranco(e)) => {
            return Err(Error::Http(503, format!("No se pudo ejecutar sudo: {e}")))
        }
        Err(Fallo::Salio { errores, .. }) => errores,
    };
    let e = errores.to_lowercase();
    if e.contains("incorrect password")
        || e.contains("no password was provided")
        || e.contains("try again")
    {
        std::thread::sleep(Duration::from_secs(1)); // frena los intentos repetidos
        return Err(Error::Http(403, "La contraseña no es correcta.".into()));
    }
    let detalle = errores
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("el sistema rechazó el cambio");
    Err(Error::Http(
        500,
        format!("No se pudo abrir el cortafuegos: {detalle}"),
    ))
}

/// `solh-admin` sin contraseña: solo los subcomandos que sudoers deja (`confirmar`, `cancelar`, `olvidar`).
pub(super) fn sudo_sin_clave(sis: &Sistema, args: &[&str]) -> Result<(), String> {
    let orden = Orden::sudo([ADMIN].into_iter().chain(args.iter().copied()))
        .env("LC_ALL", "C")
        .plazo(Duration::from_secs(30));
    sis.ejecutar(&orden).map(|_| ()).map_err(|f| match f {
        Fallo::Salio { errores, .. } => errores
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("el sistema rechazó el cambio")
            .to_string(),
        otro => format!("{otro:?}"),
    })
}

pub(super) fn leer_cuerpo(cuerpo: &[u8]) -> Result<(Value, String), Error> {
    let v: Value = serde_json::from_slice(cuerpo).map_err(|_| invalida())?;
    let clave = v["clave"].as_str().unwrap_or("").to_string();
    if !crate::ajustes::clave_valida(&clave) {
        return Err(Error::Http(400, "Escribe tu contraseña.".into()));
    }
    Ok((v, clave))
}

pub(super) fn ya_enlazado() -> Result<(), Error> {
    match equipo_enlazado() {
        Some(e) => Err(Error::Http(
            409,
            format!(
                "Este equipo ya está enlazado con «{}». Desenlázalo primero.",
                e.ficha.nombre
            ),
        )),
        None => Ok(()),
    }
}
