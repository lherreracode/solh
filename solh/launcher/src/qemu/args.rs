use super::*;

pub fn aceleracion(so: &str, nativa: bool, kvm: bool) -> &'static str {
    if !nativa {
        return "tcg";
    }
    match so {
        "Linux" => {
            if kvm {
                "kvm"
            } else {
                "tcg"
            }
        }
        "Darwin" => "hvf",
        "Windows" => "whpx",
        _ => "tcg",
    }
}

pub fn audio_preferido(
    so: &str,
    disponibles: &HashSet<String>,
    ejecucion: Option<&Path>,
) -> &'static str {
    let preferidos: &[&str] = match so {
        "Linux" => {
            if ejecucion.is_some_and(|r| r.join("pipewire-0").exists()) {
                &["pipewire", "pa", "alsa", "sdl"]
            } else {
                &["pa", "alsa", "pipewire", "sdl"]
            }
        }
        "Darwin" => &["coreaudio", "sdl"],
        "Windows" => &["dsound", "sdl"],
        _ => &[],
    };
    preferidos
        .iter()
        .find(|n| disponibles.contains(**n))
        .copied()
        .unwrap_or("none")
}

pub(crate) fn resolver_audio(s: &mut dyn Sistema, qemu: &str) -> String {
    let Ok(salida) = s.capturar(
        &[qemu.to_string(), "-audiodev".into(), "help".into()],
        Duration::from_secs(5),
    ) else {
        return "none".into();
    };
    let disponibles: HashSet<String> = salida.split_whitespace().map(String::from).collect();
    let ejecucion = s.variable("XDG_RUNTIME_DIR");
    audio_preferido(s.so(), &disponibles, ejecucion.as_deref().map(Path::new)).to_string()
}

#[allow(clippy::too_many_arguments)]
pub fn comando(
    arch: &str,
    accel: &str,
    kernel: &Path,
    initrd: &Path,
    disco: &Path,
    memoria: i64,
    cpus: i64,
    efimera: bool,
    graficos: bool,
    display: &str,
    gl: bool,
    cfg: &Cfg,
) -> Vec<String> {
    let arm = arch == "arm64";
    let cpu = cfg.cpu_model.clone().unwrap_or_else(|| {
        (if arm || accel != "whpx" {
            if accel == "tcg" {
                "max"
            } else {
                "host"
            }
        } else {
            "qemu64"
        })
        .to_string()
    });
    let consola = if graficos {
        "tty0".to_string()
    } else {
        format!("{},115200n8", if arm { "ttyAMA0" } else { "ttyS0" })
    };
    let escala = if cfg.escala.as_f64() != Some(1.0) {
        format!(" solh.escala={}", cfg.escala)
    } else {
        String::new()
    };
    let s = |x: &str| x.to_string();
    let mut a: Vec<String> = vec![
        s("-name"),
        s("SOLH"),
        s("-machine"),
        cfg.machine.get(arch).cloned().unwrap_or_default(),
        s("-accel"),
        s(accel),
        s("-cpu"),
        cpu,
        s("-m"),
        memoria.to_string(),
        s("-smp"),
        cpus.to_string(),
        s("-kernel"),
        kernel.display().to_string(),
        s("-initrd"),
        initrd.display().to_string(),
        s("-append"),
        format!("{}{} console={}", cfg.kernel_cmdline, escala, consola),
        s("-display"),
        if graficos {
            format!("{}{}", display, if gl { ",gl=on" } else { "" })
        } else {
            s("none")
        },
        s("-serial"),
        s(if graficos { "none" } else { "mon:stdio" }),
        // `discard=unmap` hace que lo que el invitado libera (fstrim, que Debian corre cada semana) se devuelva al anfitrión y el qcow2 no solo crezca, y `detect-zeroes=unmap`
        // hace lo mismo con los bloques que el invitado escribe en cero.
        s("-drive"),
        format!(
            "file={},format=qcow2,if={},discard=unmap,detect-zeroes=unmap",
            escapar_coma(disco),
            cfg.disk_interface
        ),
    ];
    if cfg.net_enabled {
        // El puerto de SSH se reenvía solo a 127.0.0.1 de tu PC (nunca a la red): `ssh -p 2222 solh@localhost`.
        let ssh = if cfg.net_mode == "user" && cfg.net_ssh_port > 0 {
            format!(",hostfwd=tcp:127.0.0.1:{}-:22", cfg.net_ssh_port)
        } else {
            String::new()
        };
        a.extend([
            s("-nic"),
            format!("{},model={}{}", cfg.net_mode, cfg.net_model, ssh),
        ]);
    } else {
        a.extend([s("-nic"), s("none")]);
    }
    if cfg.rng {
        a.extend([s("-device"), s("virtio-rng-pci")]);
    }
    if graficos {
        if cfg.fullscreen {
            a.push(s("-full-screen"));
        }
        // Solo salida de sonido: la VM no tiene micrófono (hda-output, no hda-duplex), así que no toma el del anfitrión.
        if cfg.audio != "auto" && cfg.audio != "none" {
            a.extend([
                s("-audiodev"),
                format!("{},id=solh-audio", cfg.audio),
                s("-device"),
                s("ich9-intel-hda"),
                s("-device"),
                s("hda-output,audiodev=solh-audio"),
            ]);
        }
        if !arm {
            a.extend([s("-vga"), s("none")]);
        }
        let gpu = match (arm, gl) {
            (true, true) => "virtio-gpu-gl-pci",
            (true, false) => "virtio-gpu-pci",
            (false, true) => "virtio-vga-gl",
            (false, false) => "virtio-vga",
        };
        // xres/yres: tamaño inicial que el invitado recibe por EDID; luego sigue a la ventana (ver `solh-sesion pantalla`).
        a.extend([
            s("-device"),
            format!(
                "{gpu},xres={},yres={}{}",
                cfg.ancho,
                cfg.alto,
                if cfg.monitores > 1 {
                    format!(",max_outputs={}", cfg.monitores)
                } else {
                    String::new()
                }
            ),
        ]);
        if !cfg.usb_devices.is_empty() {
            a.extend([s("-device"), s("qemu-xhci")]);
            for d in &cfg.usb_devices {
                a.extend([s("-device"), d.clone()]);
            }
        }
    }
    if efimera {
        a.push(s("-snapshot"));
    }
    a.extend(cfg.extra_qemu_args.iter().cloned());
    a
}
