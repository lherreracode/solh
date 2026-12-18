#!/usr/bin/env python3
"""Prepara el paquete SOLH portable en la plataforma que lo va a ejecutar."""
import argparse
import json
import platform
import plistlib
import shutil
import subprocess
import tempfile
from pathlib import Path


PROYECTO = Path(__file__).resolve().parents[1]
IMAGEN = PROYECTO.parent / "imagenes" / "amd64-kiosk"
ARCHIVOS_IMAGEN = ("manifest.json", "base.qcow2", "vmlinuz", "initrd.img")


def plataforma():
    so = platform.system()
    cpu = platform.machine().lower()
    if so == "Darwin" and cpu in ("arm64", "aarch64"):
        return so, "aarch64-apple-darwin"
    if cpu in ("x86_64", "amd64"):
        destino = {
            "Linux": "x86_64-unknown-linux-gnu",
            "Darwin": "x86_64-apple-darwin",
            "Windows": "x86_64-pc-windows-msvc",
        }.get(so)
        if destino:
            return so, destino
    raise ValueError(f"Plataforma de empaquetado sin soporte: {so} {cpu}")


def compilar(destino, extension):
    raiz = PROYECTO / "launcher"
    compilados = raiz / "target"
    subprocess.run(
        ["cargo", "build", "--locked", "--release", "--target", destino,
         "--manifest-path", raiz / "Cargo.toml", "--target-dir", compilados],
        check=True,
    )
    return compilados / destino / "release" / f"solh{extension}"


def comprobar_runtime(runtime, so, extension):
    qemu = runtime / "bin" / f"qemu-system-x86_64{extension}"
    img = runtime / "bin" / f"qemu-img{extension}"
    firmware = runtime / "share" / "bios-256k.bin"
    for archivo in (qemu, img, firmware):
        if not archivo.is_file():
            raise ValueError(f"Falta un archivo del runtime de QEMU: {archivo}")
    subprocess.run([str(img), "--version"], check=True, capture_output=True, timeout=15)
    salida = subprocess.run([str(qemu), "-display", "help"], check=True, capture_output=True,
                            text=True, timeout=15)
    display = "cocoa" if so == "Darwin" else "sdl"
    if display not in salida.stdout.split():
        raise ValueError(f"El QEMU incluido necesita el backend gráfico {display}.")
    return img


def copiar_imagen(origen, destino, img):
    with (origen / "manifest.json").open(encoding="utf-8") as archivo:
        manifiesto = json.load(archivo)
    if (manifiesto.get("schema"), manifiesto.get("profile"), manifiesto.get("arch")) != (1, "kiosk", "amd64"):
        raise ValueError("Se necesita una imagen SOLH amd64 del perfil kiosk.")
    info = subprocess.run([str(img), "info", "--output=json", str(origen / "base.qcow2")],
                          check=True, capture_output=True, text=True, timeout=30)
    disco = json.loads(info.stdout)
    if disco.get("format") != "qcow2" or "backing-filename" in disco:
        raise ValueError("La imagen base debe ser un qcow2 independiente.")
    destino.mkdir()
    for nombre in ARCHIVOS_IMAGEN:
        shutil.copy2(origen / nombre, destino / nombre)


def empaquetar(salida, imagen, runtime, so, launcher, extension):
    if salida.exists() or salida.is_symlink():
        raise ValueError(f"La salida ya existe: {salida}")
    if salida.resolve().is_relative_to(runtime):
        raise ValueError("La salida debe estar fuera del directorio del runtime.")
    salida.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".solh-", dir=salida.parent) as temporal:
        paquete = Path(temporal) / "paquete"
        paquete.mkdir()
        ejecutables = recursos = paquete
        if so == "Darwin":
            contenido = paquete / "SOLH.app" / "Contents"
            ejecutables = contenido / "MacOS"
            recursos = contenido / "Resources"
            ejecutables.mkdir(parents=True)
            recursos.mkdir()
            with (contenido / "Info.plist").open("wb") as archivo:
                plistlib.dump({
                    "CFBundleExecutable": "SOLH",
                    "CFBundleIdentifier": "com.solh.portable",
                    "CFBundleName": "SOLH",
                    "CFBundlePackageType": "APPL",
                    "CFBundleShortVersionString": "0.1.0",
                    "CFBundleVersion": "1",
                }, archivo)
        shutil.copytree(runtime, recursos / "qemu")
        img = comprobar_runtime(recursos / "qemu", so, extension)
        copiar_imagen(imagen, recursos / "imagen", img)
        shutil.copy2(launcher, ejecutables / f"SOLH{extension}")
        (recursos / "solh-portable").touch()
        paquete.rename(salida)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--qemu", required=True, type=Path, help="Runtime relocatable con bin/ y share/")
    parser.add_argument("--imagen", type=Path, default=IMAGEN, help="Imagen kiosk amd64")
    parser.add_argument("--salida", required=True, type=Path, help="Directorio nuevo del paquete")
    args = parser.parse_args()
    try:
        so, destino = plataforma()
        extension = ".exe" if so == "Windows" else ""
        runtime = args.qemu.resolve()
        comprobar_runtime(runtime, so, extension)
        launcher = compilar(destino, extension)
        empaquetar(args.salida.absolute(), args.imagen.resolve(), runtime, so, launcher, extension)
    except subprocess.CalledProcessError as error:
        parser.exit(1, f"Falló {error.cmd[0]} (código {error.returncode}). {error.stderr or ''}\n")
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        parser.exit(1, f"SOLH portable: {error}\n")
    print(f"Paquete generado en {args.salida.absolute()}")


if __name__ == "__main__":
    main()
