"""Lee solo los archivos de configuración necesarios de un perfil de Thunderbird."""
import base64
import binascii
import configparser
import ctypes
import contextlib
import json
import pathlib
import re
import sqlite3
import sys
import tempfile
import urllib.parse
import zipfile

LIMITE = 16 * 1024 * 1024


def preferencias(datos):
    prefs = {}
    decoder = json.JSONDecoder()
    for linea in datos.decode("utf-8-sig").splitlines():
        if not linea.startswith("user_pref("):
            continue
        try:
            clave, fin = decoder.raw_decode(linea, len("user_pref("))
            prefs[clave] = json.loads(linea[fin:].removesuffix(");").lstrip(", "))
        except (ValueError, TypeError):
            continue
    return prefs


def perfil_directorio(ruta):
    if (ruta / "prefs.js").is_file():
        return ruta
    ini = configparser.ConfigParser(interpolation=None)
    ini.read(ruta / "profiles.ini", encoding="utf-8")
    orden = [ini[s].get("Default") for s in ini.sections() if s.startswith("Install")]
    orden.extend(ini[s].get("Path") for s in ini.sections()
                 if s.startswith("Profile") and ini[s].get("Default") == "1")
    for nombre in orden:
        if nombre:
            perfil = (ruta / nombre).resolve()
            if perfil.is_relative_to(ruta) and (perfil / "prefs.js").is_file():
                return perfil
    candidatos = [p.parent for p in ruta.glob("*/prefs.js") if p.resolve().is_relative_to(ruta)]
    activos = [p for p in candidatos if preferencias(leer_local(p, "prefs.js")).get("mail.accountmanager.accounts")]
    if len(activos) != 1:
        raise ValueError("Indica la carpeta del perfil de Thunderbird que contiene prefs.js.")
    return activos[0]


def leer_local(perfil, nombre):
    archivo = (perfil / nombre).resolve()
    if not archivo.is_relative_to(perfil) or not archivo.is_file():
        return b""
    with archivo.open("rb") as entrada:
        datos = entrada.read(LIMITE + 1)
    if len(datos) > LIMITE:
        raise ValueError("Un archivo de configuración de Thunderbird supera el tamaño admitido.")
    return datos


def perfil_zip(zip_archivo):
    perfiles = [i for i in zip_archivo.infolist()
                if pathlib.PurePosixPath(i.filename).name == "prefs.js"
                and "chrome_debugger_profile" not in pathlib.PurePosixPath(i.filename).parts]
    activos = [i for i in perfiles if preferencias(leer_zip(zip_archivo, i)).get("mail.accountmanager.accounts")]
    if len(activos) != 1:
        raise ValueError("El ZIP debe contener un único perfil de Thunderbird con cuentas.")
    return pathlib.PurePosixPath(activos[0].filename).parent


def leer_zip(zip_archivo, entrada):
    try:
        info = zip_archivo.getinfo(str(entrada)) if isinstance(entrada, pathlib.PurePosixPath) else entrada
    except KeyError:
        return b""
    if info.file_size > LIMITE:
        raise ValueError("Un archivo de configuración de Thunderbird supera el tamaño admitido.")
    with zip_archivo.open(info) as archivo:
        datos = archivo.read(LIMITE + 1)
    if len(datos) > LIMITE:
        raise ValueError("Un archivo de configuración de Thunderbird supera el tamaño admitido.")
    return datos


class SECItem(ctypes.Structure):
    _fields_ = [("tipo", ctypes.c_uint), ("datos", ctypes.c_void_p), ("largo", ctypes.c_uint)]


def claves(leer):
    base, logins = leer("key4.db"), leer("logins.json")
    if not base or not logins:
        return {}
    try:
        nss = ctypes.CDLL("libnss3.so")
        entradas = json.loads(logins).get("logins", [])
    except (OSError, ValueError):
        return {}

    nss.NSS_Init.argtypes = [ctypes.c_char_p]
    nss.PK11SDR_Decrypt.argtypes = [ctypes.POINTER(SECItem), ctypes.POINTER(SECItem), ctypes.c_void_p]
    nss.SECITEM_FreeItem.argtypes = [ctypes.POINTER(SECItem), ctypes.c_int]
    nss.SECITEM_FreeItem.restype = None

    def descifrar(valor):
        cifrado = base64.b64decode(valor, validate=True)
        buffer = ctypes.create_string_buffer(cifrado)
        entrada = SECItem(0, ctypes.addressof(buffer), len(cifrado))
        salida = SECItem()
        try:
            if nss.PK11SDR_Decrypt(ctypes.byref(entrada), ctypes.byref(salida), None) != 0:
                return ""
            return ctypes.string_at(salida.datos, salida.largo).decode("utf-8")
        finally:
            if salida.datos:
                nss.SECITEM_FreeItem(ctypes.byref(salida), 0)

    resultado = {}
    with tempfile.TemporaryDirectory(prefix="solh-thunderbird-") as carpeta:
        (pathlib.Path(carpeta) / "key4.db").write_bytes(base)
        if nss.NSS_Init(("sql:" + carpeta).encode()) != 0:
            return resultado
        try:
            for ficha in entradas:
                if not isinstance(ficha, dict):
                    continue
                try:
                    origen = urllib.parse.urlsplit(ficha["hostname"])
                    if origen.scheme not in ("imap", "smtp", "mailbox") or not origen.hostname:
                        continue
                    usuario = descifrar(ficha["encryptedUsername"])
                    clave = descifrar(ficha["encryptedPassword"])
                    if usuario and clave:
                        resultado[origen.scheme, origen.hostname.lower(), origen.port, usuario] = clave
                except (KeyError, ValueError, TypeError, binascii.Error):
                    continue
        finally:
            nss.NSS_Shutdown()
    return resultado


def contactos(prefs, leer):
    nombres = {"abook.sqlite", "history.sqlite"}
    nombres.update(v for k, v in prefs.items() if k.startswith("ldap_2.servers.")
                   and k.endswith(".filename") and isinstance(v, str)
                   and v.endswith(".sqlite") and pathlib.PurePosixPath(v).name == v)
    resultado = {}
    for nombre in sorted(nombres):
        datos = leer(nombre)
        if not datos:
            continue
        with contextlib.closing(sqlite3.connect(":memory:")) as conexion:
            # La copia en memoria usa el diario tradicional, incluso si el original usaba WAL.
            conexion.deserialize(datos[:18] + b"\x01\x01" + datos[20:])
            filas = conexion.execute(
                "SELECT card, name, value FROM properties WHERE name IN "
                "('PrimaryEmail', 'SecondEmail', 'DisplayName', 'WorkPhone', 'HomePhone', 'Notes', '_vCard') LIMIT 40000"
            )
            tarjetas = {}
            for tarjeta, campo, valor in filas:
                tarjetas.setdefault(tarjeta, {})[campo] = valor or ""
        for ficha in tarjetas.values():
            vcard = re.sub(r"\r?\n[ \t]", "", ficha.get("_vCard", ""))
            campos = {}
            for linea in vcard.splitlines():
                clave, separador, valor = linea.partition(":")
                if separador:
                    campos.setdefault(clave.split(";", 1)[0].upper(), []).append(valor)
            correos = [ficha.get("PrimaryEmail", ""), ficha.get("SecondEmail", ""), *campos.get("EMAIL", [])]
            for email in filter(None, correos):
                resultado.setdefault(email.strip().lower(), {
                    "email": email.strip(),
                    "nombre": (ficha.get("DisplayName") or campos.get("FN", [""])[0])[:120],
                    "telefono": (ficha.get("WorkPhone") or ficha.get("HomePhone") or campos.get("TEL", [""])[0])[:60],
                    "notas": (ficha.get("Notes") or campos.get("NOTE", [""])[0])[:2000],
                })
                if len(resultado) > 5000:
                    raise ValueError("La libreta de Thunderbird supera los 5000 contactos.")
    return list(resultado.values())


def configuracion(leer):
    prefs = preferencias(leer("prefs.js"))
    cuentas, omitidas = [], []
    tls = {0: "ninguno", 1: "starttls", 2: "starttls", 3: "implicito"}

    def servidor(prefijo, modo, puerto):
        return {"host": prefs.get(prefijo + "hostname", ""),
                "puerto": prefs.get(prefijo + "port") or puerto,
                "tls": tls.get(modo, "desconocido")}

    for cuenta in prefs.get("mail.accountmanager.accounts", "").split(","):
        clave = prefs.get(f"mail.account.{cuenta}.server", "")
        entrada = f"mail.server.{clave}."
        tipo = prefs.get(entrada + "type")
        if not tipo or tipo == "none":
            continue
        identidades = prefs.get(f"mail.account.{cuenta}.identities", "")
        for identidad in identidades.split(","):
            pref = f"mail.identity.{identidad}."
            email = prefs.get(pref + "useremail", "") if identidad else ""
            if tipo not in ("imap", "pop3") or not email:
                omitidas.append({"email": email, "motivo": tipo.upper() if tipo not in ("imap", "pop3") else "sin dirección"})
                continue
            smtp = prefs.get(pref + "smtpServer") or prefs.get("mail.smtp.defaultserver", "")
            salida = f"mail.smtpserver.{smtp}."
            cifrado_imap = prefs.get(entrada + "socketType", 0)
            cifrado_smtp = prefs.get(salida + "try_ssl", 0)
            html = prefs.get(pref + "htmlSigText", "")
            imap = servidor(entrada, cifrado_imap, 993 if cifrado_imap == 3 else 143)
            host_pop = ""
            if tipo == "pop3":
                # POP3 no existe en SOLH Correo: se pasa a IMAP en el mismo servidor (pop.X → imap.X). Los
                # mensajes que Thunderbird ya bajó quedan en su carpeta local; los del servidor se sincronizan.
                host_pop = imap["host"]
                imap = {"host": re.sub(r"^pop3?\.", "imap.", host_pop, flags=re.I),
                        "puerto": 993 if cifrado_imap == 3 else 143, "tls": tls.get(cifrado_imap, "desconocido")}
            cuentas.append({
                "pop3": tipo == "pop3",
                "pop3_host": host_pop,
                "email": email,
                "nombre": prefs.get(pref + "fullName") or prefs.get(entrada + "name", ""),
                "usuario": prefs.get(entrada + "userName") or email,
                "usuario_smtp": prefs.get(salida + "username") or "",
                "imap": imap,
                "smtp": servidor(salida, cifrado_smtp, 465 if cifrado_smtp == 3 else 587),
                "oauth_pendiente": 10 in (prefs.get(entrada + "authMethod"), prefs.get(salida + "authMethod")),
                "firmas": [{"id": "thunderbird", "nombre": "Thunderbird",
                            "texto": "" if prefs.get(pref + "htmlSigFormat") else html[:4000],
                            "html": html[:16000] if prefs.get(pref + "htmlSigFormat") else ""}] if html else [],
            })
    if any(not cuenta["oauth_pendiente"] for cuenta in cuentas):
        credenciales = claves(leer)
        for cuenta in cuentas:
            if cuenta["oauth_pendiente"]:
                continue
            usuario = cuenta["usuario"]
            encontradas = set()
            for protocolo in ("imap", "smtp"):
                servidor = cuenta[protocolo]
                anfitriones = [(protocolo, servidor["host"])]
                if protocolo == "imap" and cuenta["pop3_host"]:
                    anfitriones.append(("mailbox", cuenta["pop3_host"]))
                for esquema, host in anfitriones:
                    for puerto in {None, servidor["puerto"]}:
                        clave = credenciales.get((esquema, host.lower(), puerto, usuario))
                        if clave:
                            encontradas.add(clave)
            if len(encontradas) == 1:
                cuenta["clave"] = encontradas.pop()
    for cuenta in cuentas:
        cuenta.pop("pop3_host")
    return {"cuentas": cuentas, "omitidas": omitidas, "contactos": contactos(prefs, leer)}


def main():
    ruta = pathlib.Path(sys.argv[1]).resolve(strict=True)
    if ruta.is_dir():
        perfil = perfil_directorio(ruta)
        return configuracion(lambda nombre: leer_local(perfil, nombre))
    if ruta.is_file() and ruta.name == "prefs.js":
        return configuracion(lambda nombre: leer_local(ruta.parent, nombre))
    if not ruta.is_file() or ruta.suffix.lower() != ".zip":
        raise ValueError("Indica un ZIP de Thunderbird o la carpeta del perfil.")
    with zipfile.ZipFile(ruta) as archivo:
        perfil = perfil_zip(archivo)
        return configuracion(lambda nombre: leer_zip(archivo, perfil / nombre))


if __name__ == "__main__":
    try:
        print(json.dumps(main()))
    except (ValueError, OSError, sqlite3.Error, zipfile.BadZipFile, RuntimeError) as error:
        mensaje = str(error) if type(error) is ValueError else "No se pudo leer el respaldo de Thunderbird."
        print(json.dumps({"error": mensaje}))
