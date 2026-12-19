use super::api::*;
use super::*;
use std::os::unix::fs::symlink;

struct Falso {
    raiz: PathBuf,
}

impl Falso {
    fn nuevo(n: &str) -> Falso {
        let raiz = std::env::temp_dir().join(format!("solh-diag-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        for d in [
            "sys/block",
            "sys/class/block",
            "sys/class/drm",
            "sys/class/net",
            "proc/sys/kernel/random",
            "proc/bus/input",
            "proc/asound",
            "dev/disk/by-partuuid",
        ] {
            fs::create_dir_all(raiz.join(d)).unwrap();
        }
        Falso { raiz }
    }
    fn e(&self) -> Entorno {
        Entorno {
            sys: self.raiz.join("sys"),
            proc_: self.raiz.join("proc"),
            dev: self.raiz.join("dev"),
        }
    }
    fn escribe(&self, rel: &str, c: &str) {
        let p = self.raiz.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, c).unwrap();
    }
    /// Disco con sus particiones, colgando de `puerto`.
    fn disco(&self, nombre: &str, puerto: &str, mib: u64, parts: &[&str]) {
        let base = self
            .raiz
            .join("sys")
            .join(puerto)
            .join("block")
            .join(nombre);
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join("size"), format!("{}\n", mib * 2048)).unwrap();
        symlink(&base, self.raiz.join("sys/block").join(nombre)).unwrap();
        symlink(&base, self.raiz.join("sys/class/block").join(nombre)).unwrap();
        fs::write(self.raiz.join("dev").join(nombre), "").unwrap();
        for p in parts {
            let d = base.join(p);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("partition"), "1\n").unwrap();
            symlink(&d, self.raiz.join("sys/class/block").join(p)).unwrap();
            fs::write(self.raiz.join("dev").join(p), "").unwrap();
        }
    }
    fn dev(&self, n: &str) -> String {
        self.raiz.join("dev").join(n).display().to_string()
    }
}

#[test]
fn reconoce_si_la_raiz_esta_en_un_usb_y_si_los_discos_internos_estan_libres() {
    let f = Falso::nuevo("raiz");
    f.disco("sda", "devices/pci0/usb3/3-1", 30_000, &["sda1", "sda2"]);
    f.disco(
        "nvme0n1",
        "devices/pci0/nvme",
        250_000,
        &["nvme0n1p1", "nvme0n1p2"],
    );
    // arranque desde el USB: «/dev/root» se resuelve con la línea de arranque (PARTUUID)
    f.escribe(
        "proc/mounts",
        "/dev/root / ext4 rw 0 0\nproc /proc proc rw 0 0\n",
    );
    f.escribe(
        "proc/cmdline",
        "BOOT_IMAGE=/vmlinuz root=PARTUUID=ABCD-01 rw quiet",
    );
    symlink(
        f.raiz.join("dev/sda2"),
        f.raiz.join("dev/disk/by-partuuid/abcd-01"),
    )
    .unwrap();
    let e = f.e();
    assert_eq!(
        arranque_usb(&e).estado,
        Estado::Ok,
        "{}",
        arranque_usb(&e).texto
    );
    assert!(
        arranque_usb(&e).texto.contains("/dev/sda2") && arranque_usb(&e).texto.contains("/dev/sda")
    );
    let d = discos_internos(&e);
    assert_eq!(
        (d.len(), d[0].estado),
        (1, Estado::Ok),
        "solo el NVMe cuenta como interno: {d:?}"
    );
    assert!(d[0].texto.contains("/dev/nvme0n1") && d[0].texto.contains("sin particiones montadas"));
    // el escritorio montó una partición interna → falla
    f.escribe(
        "proc/mounts",
        &format!(
            "{} / ext4 rw 0 0\n{} /run/media/x ntfs rw 0 0\n",
            f.dev("sda2"),
            f.dev("nvme0n1p2")
        ),
    );
    f.escribe(
        "proc/swaps",
        &format!(
            "Filename Type Size Used Priority\n{} partition 1024 0 -2\n",
            f.dev("nvme0n1p1")
        ),
    );
    let d = discos_internos(&e);
    assert_eq!(d[0].estado, Estado::Fallo);
    assert!(
        d[0].texto.contains("nvme0n1p2 en /run/media/x")
            && d[0].texto.contains("nvme0n1p1 en swap"),
        "{}",
        d[0].texto
    );
    // arrancado desde el disco interno: se avisa
    f.escribe(
        "proc/mounts",
        &format!("{} / ext4 rw 0 0\n", f.dev("nvme0n1p2")),
    );
    assert_eq!(arranque_usb(&e).estado, Estado::Aviso);
    assert!(arranque_usb(&e).texto.contains("NO es un disco USB"));
}

#[test]
fn una_raiz_cifrada_se_reconoce_en_su_usb() {
    let f = Falso::nuevo("luks");
    f.disco("sda", "devices/pci0/usb3/3-1", 30_000, &["sda1", "sda2"]);
    // /dev/mapper/solh-raiz → dm-0, apilado sobre sda2
    let dm = f.raiz.join("sys/devices/virtual/block/dm-0");
    fs::create_dir_all(dm.join("slaves")).unwrap();
    symlink(f.raiz.join("sys/class/block/sda2"), dm.join("slaves/sda2")).unwrap();
    symlink(&dm, f.raiz.join("sys/class/block/dm-0")).unwrap();
    fs::write(f.raiz.join("dev/dm-0"), "").unwrap();
    fs::create_dir_all(f.raiz.join("dev/mapper")).unwrap();
    symlink(f.raiz.join("dev/dm-0"), f.raiz.join("dev/mapper/solh-raiz")).unwrap();
    f.escribe(
        "proc/mounts",
        &format!("{} / ext4 rw 0 0\n", f.dev("mapper/solh-raiz")),
    );
    let r = arranque_usb(&f.e());
    assert_eq!(r.estado, Estado::Ok, "{}", r.texto);
    assert!(
        r.texto.contains("/dev/sda2") && r.texto.contains("cifrada"),
        "{}",
        r.texto
    );
}

#[test]
fn firmware_faltante_con_su_paquete() {
    let log = "iwlwifi 0000:00:14.3: Direct firmware load for iwlwifi-so-a0-gf-a0-89.ucode failed with error -2\n\
               amdgpu 0000:03:00.0: Direct firmware load for amdgpu/navi10_ta.bin failed with error -2\n\
               cfg80211: Loading compiled-in X.509 certificates for regulatory database\n\
               platform regulatory.0: Direct firmware load for regulatory.db failed with error -2\n\
               r8169 0000:02:00.0: firmware: failed to load rtl_nic/rtl8168h-2.fw (-2)\n\
               iwlwifi 0000:00:14.3: Direct firmware load for iwlwifi-so-a0-gf-a0-89.ucode failed with error -2\n\
               algo: Failed to load firmware weird/blob.bin\n\
               nvidia 0000:01:00.0: Direct firmware load for nvidia/tu104/gsp/gsp.bin failed with error -2\n\
               usb 1-1: nada que ver con firmware\n";
    assert_eq!(
        firmware_faltante(log),
        [
            "iwlwifi-so-a0-gf-a0-89.ucode",
            "amdgpu/navi10_ta.bin",
            "regulatory.db",
            "rtl_nic/rtl8168h-2.fw",
            "weird/blob.bin",
            "nvidia/tu104/gsp/gsp.bin"
        ],
        "sin repetir y sin ruido"
    );
    let it = firmware(Ok(log.into()));
    let por = |k: &str| it.iter().find(|i| i.texto.starts_with(k)).unwrap().clone();
    assert_eq!(por("iwlwifi-so").estado, Estado::Aviso);
    assert!(
        por("iwlwifi-so").texto.contains("firmware-iwlwifi")
            && por("iwlwifi-so").texto.contains("ya viene")
    );
    assert_eq!(
        (por("regulatory.db").estado, por("weird").estado),
        (Estado::Info, Estado::Aviso)
    );
    assert_eq!(
        por("nvidia/").estado,
        Estado::Fallo,
        "firmware-nvidia-graphics no viene en la imagen"
    );
    assert!(por("nvidia/").texto.contains("NO viene en la imagen"));
    assert_eq!(firmware(Ok("todo bien\n".into()))[0].estado, Estado::Ok);
    assert_eq!(firmware(Err("sin permiso".into()))[0].estado, Estado::Aviso);
    for (a, p) in [
        ("iwlwifi-cc-a0-77.ucode", "firmware-iwlwifi"),
        ("rtw89/rtw8852a_fw.bin", "firmware-realtek"),
        ("ath10k/QCA6174/hw3.0/board.bin", "firmware-atheros"),
        ("i915/tgl_dmc_ver2_12.bin", "firmware-intel-graphics"),
        ("intel/sof/sof-tgl.ri", "firmware-sof-signed"),
        ("mediatek/mt7921/x.bin", "firmware-mediatek"),
        ("brcm/brcmfmac43455-sdio.bin", "firmware-brcm80211"),
    ] {
        assert_eq!(paquete_de_firmware(a), Some(p), "{a}");
    }
    assert_eq!(paquete_de_firmware("cosa/rara.bin"), None);
}

#[test]
fn pantalla_red_sonido_y_entrada() {
    let f = Falso::nuevo("hw");
    // gráficos: un controlador real y uno básico; una pantalla conectada
    for (c, drv) in [("card0", "i915"), ("card1", "simpledrm")] {
        fs::create_dir_all(f.raiz.join(format!("sys/class/drm/{c}/device"))).unwrap();
        fs::create_dir_all(f.raiz.join(format!("sys/drivers/{drv}"))).unwrap();
        symlink(
            f.raiz.join(format!("sys/drivers/{drv}")),
            f.raiz.join(format!("sys/class/drm/{c}/device/driver")),
        )
        .unwrap();
        f.escribe(&format!("sys/class/drm/{c}/device/vendor"), "0x8086\n");
    }
    f.escribe("sys/class/drm/card0-eDP-1/status", "connected\n");
    f.escribe("sys/class/drm/card0-eDP-1/modes", "1920x1080\n1280x720\n");
    f.escribe("sys/class/drm/card0-HDMI-A-1/status", "disconnected\n");
    let p = pantalla(&f.e());
    assert!(p
        .iter()
        .any(|i| i.estado == Estado::Ok && i.texto.contains("card0") && i.texto.contains("i915")));
    assert!(p.iter().any(|i| i.estado == Estado::Aviso
        && i.texto.contains("card1")
        && i.texto.contains("básico")));
    assert!(
        p.iter()
            .any(|i| i.texto.contains("eDP-1") && i.texto.contains("1920x1080"))
            && !p.iter().any(|i| i.texto.contains("HDMI"))
    );
    // red: Ethernet con controlador, Wi-Fi sin controlador, rfkill duro, y ruido que se ignora
    for (n, wifi, drv) in [
        ("enp3s0", false, Some("r8169")),
        ("wlp2s0", true, None),
        ("docker0", false, None),
        ("lo", false, None),
    ] {
        f.escribe(&format!("sys/class/net/{n}/operstate"), "up\n");
        f.escribe(&format!("sys/class/net/{n}/type"), "1\n");
        if wifi {
            fs::create_dir_all(f.raiz.join(format!("sys/class/net/{n}/wireless"))).unwrap();
        }
        if let Some(d) = drv {
            fs::create_dir_all(f.raiz.join(format!("sys/drivers/{d}"))).unwrap();
            fs::create_dir_all(f.raiz.join(format!("sys/class/net/{n}/device"))).unwrap();
            symlink(
                f.raiz.join(format!("sys/drivers/{d}")),
                f.raiz.join(format!("sys/class/net/{n}/device/driver")),
            )
            .unwrap();
        }
    }
    f.escribe("sys/class/rfkill/rfkill0/type", "wlan\n");
    f.escribe("sys/class/rfkill/rfkill0/name", "phy0\n");
    f.escribe("sys/class/rfkill/rfkill0/hard", "1\n");
    f.escribe("sys/class/rfkill/rfkill0/soft", "0\n");
    let r = red(&f.e());
    assert!(r.iter().any(|i| i.estado == Estado::Ok
        && i.texto.contains("Ethernet enp3s0")
        && i.texto.contains("r8169")));
    assert!(r
        .iter()
        .any(|i| i.estado == Estado::Aviso && i.texto.contains("Wi-Fi wlp2s0")));
    assert!(r
        .iter()
        .any(|i| i.estado == Estado::Fallo && i.texto.contains("interruptor físico")));
    assert!(!r
        .iter()
        .any(|i| i.texto.contains("docker0") || i.texto.contains(" lo")));
    // sonido
    assert_eq!(audio(&f.e())[0].estado, Estado::Aviso, "sin tarjetas");
    f.escribe("proc/asound/cards", " 0 [PCH            ]: HDA-Intel - HDA Intel PCH\n                      HDA Intel PCH at 0xb1228000 irq 148\n");
    let a = audio(&f.e());
    assert_eq!((a.len(), a[0].estado), (1, Estado::Ok));
    // entrada
    f.escribe("proc/bus/input/devices", "I: Bus=0011\nN: Name=\"AT Translated Set 2 keyboard\"\nH: Handlers=sysrq kbd event3 leds\n\nI: Bus=0019\nN: Name=\"Power Button\"\nH: Handlers=kbd event0\n\nI: Bus=0011\nN: Name=\"SynPS/2 Synaptics TouchPad\"\nH: Handlers=mouse0 event5\n");
    let en = entrada(&f.e());
    assert!(
        en[0].texto.contains("AT Translated")
            && !en[0].texto.contains("Power Button")
            && en[1].texto.contains("TouchPad"),
        "{en:?}"
    );
}

#[test]
fn el_informe_completo_y_su_texto() {
    let f = Falso::nuevo("informe");
    f.escribe("sys/class/dmi/id/sys_vendor", "ACME\n");
    f.escribe("sys/class/dmi/id/product_name", "Portátil 3000\n");
    f.escribe(
        "proc/cpuinfo",
        "processor : 0\nmodel name\t: CPU de Prueba 3 GHz\n",
    );
    f.escribe("proc/meminfo", "MemTotal:       16384000 kB\n");
    f.escribe("proc/sys/kernel/osrelease", "6.12.117+deb13-amd64\n");
    f.escribe("proc/cmdline", "root=PARTUUID=x rw\n");
    fs::create_dir_all(f.raiz.join("sys/firmware/efi")).unwrap();
    f.escribe("proc/mounts", "");
    let s = informe(
        &f.e(),
        Ok(String::new()),
        &(std::sync::Arc::new(Reales) as Sistema),
    );
    let t = a_texto(&s);
    for parte in [
        "== Equipo ==",
        "ACME Portátil 3000",
        "CPU de Prueba",
        "15.6 GiB",
        "Arrancó por UEFI",
        "== Arranque desde USB ==",
        "== Discos internos ==",
        "== Firmware que el kernel no encontró ==",
        "== Para comprobar a mano",
        "persistencia iniciar",
    ] {
        assert!(t.contains(parte), "falta «{parte}» en:\n{t}");
    }
    // sin ningún dispositivo gráfico en el árbol de prueba, el informe lo marca como falla (y solo eso)
    assert!(
        t.contains("[FALLA] No hay ningún dispositivo gráfico")
            && s.iter()
                .flat_map(|x| &x.items)
                .filter(|i| i.estado == Estado::Fallo)
                .count()
                == 1,
        "{t}"
    );
    assert!(t.contains("[ok]   ") && t.contains("[aviso]"));
}

#[test]
fn persistencia_entre_reinicios() {
    let f = Falso::nuevo("persistencia");
    let casa = f.raiz.join("casa");
    fs::create_dir_all(&casa).unwrap();
    let e = f.e();
    let args = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert!(persistencia(&args(&["verificar"]), &casa, &e, &|_| true)
        .unwrap_err()
        .contains("No hay una prueba"));
    f.escribe("proc/sys/kernel/random/boot_id", "aaaa-1\n");
    let (t, ok) = persistencia(&args(&["iniciar", "sl"]), &casa, &e, &|_| true).unwrap();
    assert!(
        ok && t.contains("sudo apt-get install -y sl")
            && casa.join("Documentos/PRUEBA-USB-persistencia.txt").exists()
            && casa.join(".config/solh/prueba-ajuste").exists()
    );
    assert!(persistencia(&args(&["iniciar"]), &casa, &e, &|_| true)
        .unwrap_err()
        .contains("Ya hay una prueba"));
    // sin reinicio todavía: no se da por aprobada
    let (t, ok) = persistencia(&args(&["verificar"]), &casa, &e, &|_| true).unwrap();
    assert!(
        !ok && t.contains("reinicios sobrevividos: 0")
            && t.contains("Todavía no hubo ningún reinicio"),
        "{t}"
    );
    // tras un reinicio (otro boot_id), con todo en su lugar
    f.escribe("proc/sys/kernel/random/boot_id", "bbbb-2\n");
    let (t, ok) = persistencia(&args(&["verificar"]), &casa, &e, &|p| p == "sl").unwrap();
    assert!(
        ok && t.contains("reinicios sobrevividos: 1") && !t.contains("FALLA"),
        "{t}"
    );
    // verificar dos veces en el mismo arranque no cuenta otro reinicio
    let (t, _) = persistencia(&args(&["verificar"]), &casa, &e, &|_| true).unwrap();
    assert!(t.contains("reinicios sobrevividos: 1"));
    // un tercer arranque; el paquete desapareció y el ajuste fue pisado
    f.escribe("proc/sys/kernel/random/boot_id", "cccc-3\n");
    fs::write(casa.join(".config/solh/prueba-ajuste"), "otra cosa\n").unwrap();
    let (t, ok) = persistencia(&args(&["verificar"]), &casa, &e, &|_| false).unwrap();
    assert!(
        !ok && t.contains("reinicios sobrevividos: 2")
            && t.contains("[FALLA] el ajuste guardado")
            && t.contains("[FALLA] el paquete sl")
            && t.contains("[ok] el archivo creado"),
        "{t}"
    );
    assert!(persistencia(&args(&["iniciar", "--reiniciar"]), &casa, &e, &|_| true).is_ok());
    assert!(persistencia(&args(&["otra"]), &casa, &e, &|_| true).is_err());
}

#[test]
fn nombres_de_paquete_validos() {
    for ok in [
        "cowsay",
        "sl",
        "g++",
        "libssl3t64",
        "python3.13-minimal",
        "0ad",
    ] {
        assert!(nombre_de_paquete_valido(ok), "{ok}");
    }
    for mal in [
        "",
        "a",
        "Cowsay",
        "-x",
        "a b",
        "a;rm",
        "a/b",
        "$(x)",
        &"a".repeat(61),
    ] {
        assert!(!nombre_de_paquete_valido(mal), "{mal}");
    }
}

#[test]
fn el_informe_estructurado_coincide_con_el_texto() {
    let v = informe_json(
        false,
        &(std::sync::Arc::new(crate::ordenes::Simuladas::nuevas(Duration::ZERO)) as Sistema),
    );
    let n: usize = v["secciones"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["items"].as_array().unwrap().len())
        .sum();
    assert!(n > 10 && v["texto"].as_str().unwrap().contains("== Equipo =="));
    assert_eq!(v["ruta"], Value::Null, "sin guardar no escribe nada");
    assert!(["ok", "aviso", "falla", "info"]
        .contains(&v["secciones"][0]["items"][0]["estado"].as_str().unwrap()));
    assert!(
        v["fallas"].as_u64().unwrap()
            + v["avisos"].as_u64().unwrap()
            + v["correctos"].as_u64().unwrap()
            <= n as u64
    );
}

#[test]
fn el_espacio_libre_se_clasifica_y_el_rendimiento_se_mide_sin_dejar_rastro() {
    let d = std::env::temp_dir().join(format!("solh-diag-rend-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let v = espacio(&d, &d, &(std::sync::Arc::new(Reales) as Sistema));
    assert!(
        !v.is_empty() && v[0].texto.starts_with("Libre en "),
        "{v:?}"
    );
    let r = medir_rendimiento(&d, 8, 0.3).unwrap();
    assert!(
        r.escritura_mbs > 0.0
            && r.lectura_mbs > 0.0
            && r.lectura_iops > 0.0
            && r.escritura_iops > 0.0,
        "{:?}",
        (
            r.escritura_mbs,
            r.lectura_mbs,
            r.lectura_iops,
            r.escritura_iops
        )
    );
    assert_eq!(
        fs::read_dir(&d).unwrap().count(),
        0,
        "borra su archivo temporal"
    );
    let lento = Rendimiento {
        escritura_mbs: 5.0,
        lectura_mbs: 40.0,
        lectura_iops: 900.0,
        escritura_iops: 12.0,
        directo: true,
    };
    assert!(rendimiento_a_items(&lento)
        .iter()
        .any(|i| i.estado == Estado::Aviso && i.texto.contains("muy lenta")));
    let bueno = Rendimiento {
        escritura_mbs: 300.0,
        lectura_mbs: 400.0,
        lectura_iops: 9000.0,
        escritura_iops: 2000.0,
        directo: true,
    };
    assert!(rendimiento_a_items(&bueno)
        .iter()
        .any(|i| i.estado == Estado::Ok));
    assert!(medir_rendimiento(&d.join("no/existe"), 8, 0.1).is_err());
}
