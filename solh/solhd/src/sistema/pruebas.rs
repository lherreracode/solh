use std::time::{Duration, Instant};

#[test]
fn las_gpus_salen_de_sysfs_solo_si_hay_datos_y_estan_todas() {
    use std::fs;
    let sin_nvml = |_: &str| None;
    let d = std::env::temp_dir().join(format!("solh-gpu-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    assert!(
        gpus_en(&d, sin_nvml).is_empty(),
        "sin tarjetas no hay datos"
    );
    // Una GPU virtual (virtio) y los conectores (card0-DP-1) no cuentan.
    fs::create_dir_all(d.join("card0/device")).unwrap();
    fs::create_dir_all(d.join("card0-DP-1")).unwrap();
    assert!(gpus_en(&d, sin_nvml).is_empty());
    // Intel: solo frecuencia.
    let drv = d.join("drivers/i915");
    fs::create_dir_all(&drv).unwrap();
    std::os::unix::fs::symlink(&drv, d.join("card0/device/driver")).unwrap();
    fs::write(d.join("card0/gt_act_freq_mhz"), "350\n").unwrap();
    fs::write(d.join("card0/gt_max_freq_mhz"), "1450\n").unwrap();
    assert_eq!(
        gpus_en(&d, sin_nvml),
        [json!({"origen": "i915", "mhz": 350, "mhz_max": 1450})]
    );
    // Más una AMD: salen las dos, en orden de tarjeta.
    fs::create_dir_all(d.join("card1/device")).unwrap();
    let amd = d.join("drivers/amdgpu");
    fs::create_dir_all(&amd).unwrap();
    std::os::unix::fs::symlink(&amd, d.join("card1/device/driver")).unwrap();
    fs::write(d.join("card1/device/gpu_busy_percent"), "37\n").unwrap();
    fs::write(d.join("card1/device/mem_info_vram_used"), "1073741824\n").unwrap();
    fs::write(d.join("card1/device/mem_info_vram_total"), "8589934592\n").unwrap();
    let amd_json = json!({"origen": "amdgpu", "uso": 37, "vram_usada": 1073741824u64, "vram_total": 8589934592u64});
    assert_eq!(
        gpus_en(&d, sin_nvml),
        [
            json!({"origen": "i915", "mhz": 350, "mhz_max": 1450}),
            amd_json.clone()
        ]
    );
    // NVIDIA propietario (card10, después de card1 aunque «card10» < «card2» como texto): sus datos vienen de NVML, buscada por el bus PCI.
    let pci = d.join("pci/0000:01:00.0");
    fs::create_dir_all(&pci).unwrap();
    let nv = d.join("drivers/nvidia");
    fs::create_dir_all(&nv).unwrap();
    std::os::unix::fs::symlink(&nv, pci.join("driver")).unwrap();
    fs::create_dir_all(d.join("card10")).unwrap();
    std::os::unix::fs::symlink(&pci, d.join("card10/device")).unwrap();
    let con_nvml =
        |bus: &str| (bus == "0000:01:00.0").then(|| json!({"origen": "nvidia", "uso": 12}));
    let todas = gpus_en(&d, con_nvml);
    assert_eq!(todas.len(), 3);
    assert_eq!(todas[2], json!({"origen": "nvidia", "uso": 12}));
    assert_eq!(gpus_en(&d, sin_nvml).len(), 2, "NVIDIA sin NVML no aparece");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn el_uso_de_la_integrada_amd_es_la_fraccion_de_lecturas_ocupadas() {
    assert_eq!(grbm::porcentaje(0, 0), None, "sin lecturas no hay uso");
    assert_eq!(grbm::porcentaje(0, 40), Some(0));
    assert_eq!(grbm::porcentaje(5, 40), Some(13), "12,5 % redondea a 13");
    assert_eq!(grbm::porcentaje(40, 40), Some(100));
}

#[test]
fn el_nodo_de_render_sale_de_la_carpeta_drm_de_la_placa() {
    use std::fs;
    let d = std::env::temp_dir().join(format!("solh-render-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    assert_eq!(
        nodo_render(&d),
        None,
        "sin carpeta drm (QEMU, pruebas) no hay nodo"
    );
    fs::create_dir_all(d.join("drm/card0")).unwrap();
    assert_eq!(nodo_render(&d), None, "solo la tarjeta, sin nodo de render");
    fs::create_dir_all(d.join("drm/renderD128")).unwrap();
    assert_eq!(
        nodo_render(&d),
        Some(std::path::PathBuf::from("/dev/dri/renderD128"))
    );
    let _ = fs::remove_dir_all(&d);
}

/// Mide la integrada AMD de este equipo, si la hay: el primer pedido arranca el hilo y no trae valor; el siguiente, un porcentaje.
#[test]
#[ignore = "necesita una GPU AMD integrada"]
fn mide_la_integrada_amd_de_este_equipo() {
    let render = (0..8)
        .filter_map(|i| nodo_render(Path::new(&format!("/sys/class/drm/card{i}/device"))))
        .find(|r| grbm::uso(r).is_some())
        .expect("no hay una integrada AMD que se pueda medir");
    std::thread::sleep(Duration::from_millis(2100));
    let uso = grbm::uso(&render).unwrap();
    println!("{} → {uso:?} %", render.display());
    assert!(uso.is_some_and(|u| u <= 100));
}

#[test]
fn el_bus_de_nvml_coincide_con_el_de_sysfs() {
    assert!(nvml::mismo_bus("00000000:01:00.0", "0000:01:00.0"));
    assert!(nvml::mismo_bus("00000000:0A:00.0", "0000:0a:00.0"));
    assert!(!nvml::mismo_bus("00000000:02:00.0", "0000:01:00.0"));
    assert!(!nvml::mismo_bus("00000000:01:00.0", ""));
}

#[test]
fn la_cpu_no_duerme_ni_bloquea_y_mide_contra_la_muestra_previa() {
    let mut m = Muestras {
        cpu: None,
        cpu_por_nucleo: BTreeMap::new(),
        red: None,
        disco: None,
    };
    let t0 = Instant::now();
    // primera lectura: punto de partida, sin esperar (el valor llega en la siguiente consulta)
    let antes = Instant::now();
    assert_eq!(cpu_con(&mut m.cpu, t0, 1000, 2000), None);
    assert!(antes.elapsed() < Duration::from_millis(50), "no duerme");
    // una consulta casi inmediata devuelve el último valor conocido (todavía ninguno)
    assert_eq!(
        cpu_con(&mut m.cpu, t0 + Duration::from_millis(100), 1000, 2000),
        None
    );
    // dos segundos después: de 1000 ticks nuevos, 750 inactivos → 25 % de CPU
    let v = cpu_con(&mut m.cpu, t0 + Duration::from_secs(2), 1750, 3000).unwrap();
    assert!((v - 25.0).abs() < 1e-9, "{v}");
    // consulta inmediata: repite el valor
    assert_eq!(
        cpu_con(&mut m.cpu, t0 + Duration::from_millis(2100), 1800, 3100),
        Some(v)
    );
    // una muestra de hace más de 10 s ya no sirve: se vuelve a empezar, sin dormir
    assert_eq!(
        cpu_con(&mut m.cpu, t0 + Duration::from_secs(30), 9000, 9999),
        None
    );
    let w = cpu_con(&mut m.cpu, t0 + Duration::from_secs(32), 9500, 10499).unwrap();
    assert!((w - 0.0).abs() < 1e-9, "todo inactivo: {w}");
}
#[test]
fn mide_por_cpu_logica_y_conserva_su_identificador() {
    let mut m = Muestras {
        cpu: None,
        cpu_por_nucleo: BTreeMap::new(),
        red: None,
        disco: None,
    };
    let ahora = Instant::now();
    let primera = "cpu 20 0 0 100 0\ncpu10 10 0 0 50 0\ncpu2 10 0 0 50 0";
    let segunda = "cpu 30 0 0 110 0\ncpu2 20 0 0 50 0\ncpu10 10 0 0 60 0\ncpu12 0 0 0 1 0";
    assert_eq!(
        cpu_porcentaje(&mut m, primera, ahora),
        (None, vec![(2, None), (10, None)])
    );
    assert_eq!(
        cpu_porcentaje(&mut m, segunda, ahora + Duration::from_secs(2)),
        (
            Some(50.0),
            vec![(2, Some(100.0)), (10, Some(0.0)), (12, None)]
        )
    );
}

#[test]
fn agrupa_hilos_no_consecutivos_y_espera_todas_las_muestras() {
    let cpus = [(0, Some(80.0)), (1, Some(40.0)), (2, Some(20.0)), (3, None)];
    let hermanos = |id| Some(if id % 2 == 0 { "0,2\n" } else { "1,3\n" }.into());
    assert_eq!(
        cpu_por_nucleo_fisico(&cpus, hermanos),
        Some(vec![(0, Some(50.0)), (1, None)])
    );
    assert_eq!(cpu_por_nucleo_fisico(&cpus, |_| None), None);
}

use super::*;

#[test]
fn contadores_de_red_solo_lee_rx_tx() {
    assert_eq!(
        contadores_red(" eth0: 10 1 2 3 4 5 6 7 20 9 8 7 6 5 4 3 2"),
        Some((10, 20))
    );
    assert_eq!(
        contadores_red("lo:\t0\t0\t0\t0\t0\t0\t0\t0\t31"),
        Some((0, 31))
    );
    assert_eq!(contadores_red("eth0: 10 1 2"), None);
    assert_eq!(contadores_red("eth0: x 1 2 3 4 5 6 7 20"), None);
}

#[test]
fn el_disco_cuenta_sectores_de_los_discos_fisicos() {
    assert_eq!(
        contadores_disco("  100 0 2048 80 50 0 4096 0 0 60 90"),
        Some(ContadoresDisco {
            sectores_leidos: 2048,
            sectores_escritos: 4096,
            ocupado_ms: 60
        })
    );
    assert_eq!(contadores_disco("1 2"), None);
    assert!(
        disco_fisico("sda")
            && disco_fisico("nvme0n1")
            && disco_fisico("vda")
            && disco_fisico("mmcblk0")
    );
    assert!(
        !disco_fisico("loop0")
            && !disco_fisico("dm-0")
            && !disco_fisico("zram0")
            && !disco_fisico("sr0")
    );
    let d = std::env::temp_dir().join(format!("solh-disco-{}", std::process::id()));
    for (n, stat) in [
        ("vda", "1 0 10 0 1 0 20 0 0 0 0"),
        ("loop0", "1 0 999 0 1 0 999 0 0 0 0"),
    ] {
        std::fs::create_dir_all(d.join(n)).unwrap();
        std::fs::write(d.join(n).join("stat"), stat).unwrap();
    }
    let antes = leer_discos_io(&d).unwrap();
    assert_eq!(antes.len(), 1);
    fs::write(d.join("vda/stat"), "1 0 12 9000 2 0 24 0 0 500 9000").unwrap();
    let despues = leer_discos_io(&d).unwrap();
    let tasas = despues
        .iter()
        .filter_map(|(nombre, c)| actividad_disco(antes.get(nombre)?, c, 2.0));
    assert_eq!(actividad_total(tasas), Some((512.0, 1024.0, 25.0)));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn solo_los_usb_montados_reciben_su_actividad() {
    use std::os::unix::fs::symlink;

    let d = std::env::temp_dir().join(format!("solh-montajes-usb-{}", std::process::id()));
    let particion = d.join("usb1/block/sdb/sdb1");
    let cifrado = d.join("virtual/block/dm-0");
    let interno = d.join("ata1/block/sda");
    let sys = d.join("dev/block");
    let montaje = d.join("montado");
    for ruta in [
        &particion,
        &cifrado.join("slaves"),
        &interno,
        &sys,
        &montaje,
    ] {
        fs::create_dir_all(ruta).unwrap();
    }
    fs::write(particion.join("partition"), "1").unwrap();
    symlink(&particion, cifrado.join("slaves/sdb1")).unwrap();
    symlink(&particion, sys.join("8:17")).unwrap();
    symlink(&cifrado, sys.join("253:0")).unwrap();
    symlink(&interno, sys.join("8:0")).unwrap();

    let tasas = BTreeMap::from([
        ("sda".into(), (0.0, 0.0, 100.0)),
        ("sdb".into(), (0.0, 0.0, 75.0)),
    ]);
    assert!(discos_montados("", &sys, &tasas).is_empty());
    for numero in ["8:17", "253:0", "8:0"] {
        let linea = format!(
            "25 1 {numero} / {} rw - ext4 /dev/prueba rw",
            montaje.display()
        );
        let discos = discos_montados(&linea, &sys, &tasas);
        assert_eq!(discos.len(), 1);
        if numero == "8:0" {
            assert!(discos[0].get("usb").is_none());
        } else {
            assert_eq!(discos[0]["usb"], true);
            assert_eq!(discos[0]["disco_io"]["actividad_porcentaje"], 75.0);
        }
    }
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn la_actividad_se_atribuye_al_disco_de_cada_volumen_y_los_discos_sin_montar_van_aparte() {
    use std::os::unix::fs::symlink;

    let d = std::env::temp_dir().join(format!("solh-actividad-disco-{}", std::process::id()));
    let raiz = d.join("ata1/block/sda");
    let usb = d.join("usb1/block/sdb");
    let suelto = d.join("ata2/block/sdc");
    let bloques = d.join("block");
    let sys = d.join("dev/block");
    let montaje = d.join("montado");
    for ruta in [&raiz, &usb, &suelto, &bloques, &sys, &montaje] {
        fs::create_dir_all(ruta).unwrap();
    }
    symlink(&raiz, sys.join("8:0")).unwrap();
    for (nombre, ruta) in [("sda", &raiz), ("sdb", &usb), ("sdc", &suelto)] {
        symlink(ruta, bloques.join(nombre)).unwrap();
    }
    // el disco del sistema casi no hace nada; el USB sin montar y el disco suelto trabajan a fondo
    let tasas = BTreeMap::from([
        ("sda".into(), (0.0, 0.0, 3.0)),
        ("sdb".into(), (9.0, 0.0, 98.0)),
        ("sdc".into(), (0.0, 0.0, 40.0)),
    ]);
    let linea = format!("25 1 8:0 / {} rw - ext4 /dev/prueba rw", montaje.display());
    let montados = discos_montados(&linea, &sys, &tasas);
    assert_eq!(
        montados[0]["disco_io"]["actividad_porcentaje"], 3.0,
        "la raíz muestra la actividad de su disco, no la del más ocupado"
    );
    let sueltos = discos_sin_montar(&linea, &sys, &bloques, &tasas);
    let nombres: Vec<&str> = sueltos
        .iter()
        .map(|v| v["nombre"].as_str().unwrap())
        .collect();
    assert_eq!(nombres, ["sdb", "sdc"], "el disco de la raíz no se repite");
    assert_eq!(
        (
            sueltos[0]["usb"].clone(),
            sueltos[0]["disco_io"]["actividad_porcentaje"].clone()
        ),
        (json!(true), json!(98.0))
    );
    assert_eq!(
        sueltos[1]["usb"], false,
        "un disco interno suelto no figura como USB"
    );
    // sin montajes, todos los discos con actividad son «sin montar»
    assert_eq!(discos_sin_montar("", &sys, &bloques, &tasas).len(), 3);
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn el_chequeo_de_espacio_solo_falla_cuando_falta_y_sabe_medirlo() {
    let libre = espacio_libre(&std::env::temp_dir()).expect("statvfs del temporal");
    assert!(libre > 0);
    assert!(comprobar_espacio(&std::env::temp_dir(), 0).is_ok());
    assert!(falta_espacio(libre, 0).is_none());
    assert!(falta_espacio(0, 1).is_some());
    assert!(
        comprobar_espacio(Path::new("/no/existe/solh"), 0).is_ok(),
        "sin medición se sigue"
    );
}

#[test]
fn sistema_red_sin_muestra_devuelve_tasas_nulas() {
    let mut muestras = Muestras {
        cpu: None,
        cpu_por_nucleo: BTreeMap::new(),
        red: None,
        disco: None,
    };
    let datos = red(&mut muestras);
    if let Some(objeto) = datos.as_object() {
        assert_eq!(objeto.len(), 3);
        assert!(datos["interfaz"].is_string());
        assert_eq!(datos["rx_por_s"], Value::Null);
        assert_eq!(datos["tx_por_s"], Value::Null);
    } else {
        assert_eq!(datos, Value::Null);
    }
}
