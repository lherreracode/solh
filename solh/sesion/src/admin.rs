//! solh-admin: lo que SOLH hace como root, en un binario aparte de la sesión. Es el único de SOLH que aparece en sudoers
//! (/etc/sudoers.d/solh-admin, del paquete solh-base), y solo con los subcomandos que `solhd` necesita; los demás los corren systemd o apt.
//!   tienda      ayudante de la Tienda (apt-get solo para paquetes del catálogo; lo llama solhd con sudo)
//!   driver-instalar ID  Ajustes → Drivers: instala un driver de la tabla si este equipo lo necesita (solhd, con sudo)
//!   impresora   Ajustes → Impresoras: lpinfo/lpadmin con argumentos validados (solhd, con sudo)
//!   instalar discos|ejecutar  el instalador del USB en vivo (solhd, con sudo; solo funciona en el USB en vivo)
//!   drivers     (una vez, ya instalado en el disco; unidad solh-drivers.service) detecta una placa NVIDIA e instala su driver con vuelta atrás
//!   initramfs-rapido  (una vez; unidad solh-initramfs-rapido.service) genera el initramfs `dep` de este equipo y, si algo falta, restaura el completo
//!   esp sincronizar  copia el kernel vigente a la partición EFI del medio (raíz cifrada). Como `zz-solh-esp` es el gancho de kernel de apt
//!   grub reparar  vuelve a poner el grub.cfg de SOLH si update-grub de Debian lo pisó. Como `update-grub` (enlace desviado por solh-base) hace lo mismo
//!   puertos abrir|cerrar  Docker → Exponer puertos: abrir pide la contraseña (solhd, con `sudo -k -S`); cerrar va sin ella en sudoers
//!   ssh activar|apagar  Ajustes → Bloqueo: enciende o apaga el acceso remoto (solhd, con `sudo -k -S`: siempre pide la contraseña)
//!   enlace esperar|confirmar|unir|cancelar|olvidar  Ajustes → Equipos enlazados: esperar y unir piden la contraseña; confirmar (solo con una
//!               unión pendiente y vigente), cancelar y olvidar van sin ella en sudoers
use solh_sesion::*;

fn main() {
    let mut todos = std::env::args();
    let nombre = todos.next().unwrap_or_default();
    let args: Vec<String> = todos.collect();
    // SAFETY: getuid y geteuid no tienen precondiciones ni pueden fallar.
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("solh-admin necesita permisos de administrador (sudo).");
        std::process::exit(2);
    }
    // Gancho de kernel: /etc/kernel/postinst.d/zz-solh-esp es un enlace a este binario (Debian lo llama con la versión y la ruta del kernel).
    if nombre.rsplit('/').next() == Some("zz-solh-esp") {
        std::process::exit(esp::gancho());
    }
    // /usr/sbin/update-grub es un enlace a este binario (solh-base desvía el de Debian): protege el grub.cfg de SOLH.
    if nombre.rsplit('/').next() == Some("update-grub") {
        std::process::exit(grub::como_update_grub());
    }
    let resto = &args.get(1..).unwrap_or(&[]).to_vec();
    let codigo = match args.first().map(String::as_str) {
        Some("tienda") => tienda::ejecutar(resto),
        Some("driver-instalar") => drivers::instalar_id(resto),
        Some("impresora") => impresoras::ejecutar(resto),
        Some("instalar") => instalar::ejecutar_cli(resto),
        Some("drivers") => drivers::ejecutar(),
        Some("initramfs-rapido") => initramfs::ejecutar(),
        Some("esp") => esp::ejecutar_cli(resto),
        Some("grub") => grub::ejecutar_cli(resto),
        Some("ssh") => ssh::ejecutar_cli(resto),
        Some("puertos") => puertos::ejecutar_cli(resto),
        Some("enlace") => enlace::ejecutar_cli(resto),
        _ => {
            eprintln!("Uso: solh-admin tienda|driver-instalar ID|impresora|instalar discos|ejecutar|drivers|initramfs-rapido|esp sincronizar|grub reparar|ssh activar|apagar|puertos abrir N|cerrar N|todos|enlace esperar RED|confirmar IP|unir IP|cancelar|olvidar");
            2
        }
    };
    std::process::exit(codigo);
}
