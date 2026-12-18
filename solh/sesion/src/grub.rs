//! El grub.cfg de la raíz es de SOLH (lo escriben `scripts/empaquetar-usb.sh` y el instalador): arranque directo, con splash y la raíz `rw` por PARTUUID.
//!
//! Si se instala cualquier paquete de GRUB de Debian (p. ej. `libguestfs-tools` arrastra `grub-common`, y `construir.sh --usb` pide `grub-efi-amd64-*`),
//! sus scripts y el gancho de kernel `zz-update-grub` corren `update-grub`, que pisa ese archivo con el genérico de Debian: menú de 5 s, sin `quiet splash`
//! y la raíz `ro` (el fstab de SOLH no la monta, así que queda solo lectura y fallan las apps que escriben su perfil, como WhatsApp).
//!
//! Por eso solh-base desvía `/usr/sbin/update-grub` (dpkg-divert) y lo reemplaza por un enlace a solh-admin: llamado así, en vez de generar el grub.cfg de
//! Debian, comprueba que el de la raíz siga siendo el de SOLH y, si no, lo vuelve a escribir. `solh-admin grub reparar` hace lo mismo a mano (y lo llama el postinst).
use std::fs;
use std::path::Path;

type R<T> = Result<T, String>;
use crate::util::ejecutar_admin as ejecutar;
const GRUB_CFG: &str = "/boot/grub/grub.cfg";
const ETIQUETA_RAIZ: &str = "SOLH-RAIZ";

/// ¿Es un grub.cfg de SOLH (del USB o del instalador)? Los dos empiezan con «# Generado por …» y arrancan la raíz por PARTUUID.
pub fn es_de_solh(cfg: &str) -> bool {
    cfg.lines()
        .next()
        .is_some_and(|l| l.starts_with("# Generado por"))
        && cfg.contains("root=PARTUUID=")
}

/// Valor de `CLAVE="…"` en una línea de `lsblk -P`.
fn campo(linea: &str, clave: &str) -> String {
    let patron = format!("{clave}=\"");
    linea
        .split_whitespace()
        .find_map(|t| t.strip_prefix(&patron))
        .map(|v| v.trim_end_matches('"').to_string())
        .unwrap_or_default()
}

/// UUID y PARTUUID de la raíz, solo si es una partición SOLH-RAIZ sin cifrar (con la raíz cifrada GRUB arranca desde la partición EFI y no lee este archivo).
pub fn ids_de_raiz(lsblk: &str) -> R<(String, String)> {
    let l = lsblk.lines().next().unwrap_or("");
    let (tipo, etiqueta) = (campo(l, "TYPE"), campo(l, "PARTLABEL"));
    if tipo != "part" {
        return Err(format!(
            "la raíz no es una partición ({tipo}): no se toca el grub.cfg."
        ));
    }
    if etiqueta != ETIQUETA_RAIZ {
        return Err(format!("la raíz no es la partición {ETIQUETA_RAIZ} (etiqueta «{etiqueta}»): no es un disco de SOLH, no se toca el grub.cfg."));
    }
    let (uuid, partuuid) = (campo(l, "UUID"), campo(l, "PARTUUID"));
    let valido = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    if !valido(&uuid) || !valido(&partuuid) {
        return Err("no se pudieron leer el UUID y el PARTUUID de la raíz.".into());
    }
    Ok((uuid, partuuid))
}

/// Deja `/boot/grub/grub.cfg` como el de SOLH. Devuelve si hubo que reescribirlo.
pub fn reparar_en(cfg: &Path, lsblk: impl FnOnce() -> R<String>) -> R<bool> {
    let actual = fs::read_to_string(cfg).unwrap_or_default();
    if es_de_solh(&actual) {
        return Ok(false);
    }
    let (uuid, partuuid) = ids_de_raiz(&lsblk()?)?;
    let nuevo = crate::instalar::grub_cfg_raiz(&uuid, &partuuid);
    if let Some(dir) = cfg.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    if !actual.is_empty() {
        let copia = cfg.with_extension("cfg.debian");
        fs::write(&copia, &actual)
            .map_err(|e| format!("No se pudo guardar {}: {e}", copia.display()))?;
    }
    let tmp = cfg.with_extension("cfg.solh-tmp");
    fs::write(&tmp, nuevo).map_err(|e| e.to_string())?;
    fs::File::open(&tmp)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    fs::rename(&tmp, cfg).map_err(|e| e.to_string())?;
    Ok(true)
}

fn reparar() -> R<bool> {
    reparar_en(Path::new(GRUB_CFG), || {
        let dev = ejecutar("findmnt", &["-no", "SOURCE", "/"])?;
        ejecutar(
            "lsblk",
            &["-dnP", "-o", "TYPE,PARTLABEL,UUID,PARTUUID", &dev],
        )
    })
}

fn informar(r: R<bool>) {
    match r {
        Ok(true) => eprintln!("solh-grub: {GRUB_CFG} había sido reemplazado (update-grub de Debian); se restauró el de SOLH (el anterior quedó en grub.cfg.debian)."),
        Ok(false) => eprintln!("solh-grub: {GRUB_CFG} es el de SOLH; no se regenera (update-grub de Debian está desviado a update-grub.debian)."),
        Err(m) => eprintln!("solh-grub: aviso: {m}"),
    }
}

/// Llamado como `update-grub` (por los paquetes de GRUB o el gancho de kernel): nunca hace fallar a apt.
pub fn como_update_grub() -> i32 {
    informar(reparar());
    0
}

/// `solh-admin grub reparar`.
pub fn ejecutar_cli(args: &[String]) -> i32 {
    if args.first().map(String::as_str) != Some("reparar") {
        eprintln!("Uso: solh-admin grub reparar");
        return 2;
    }
    let r = reparar();
    let codigo = i32::from(r.is_err());
    informar(r);
    codigo
}

