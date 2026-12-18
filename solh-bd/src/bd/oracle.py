"""Ejecuta consultas Oracle en modo Thin y devuelve resultados JSON por stdout."""
import datetime
import json
import sys
import time


def celda(valor):
    if valor is None:
        return None
    if isinstance(valor, bytes):
        return f"<blob {len(valor)} bytes>"
    if isinstance(valor, (datetime.datetime, datetime.date)):
        return valor.isoformat()
    return str(valor)[:16384]


def resultado(pedido, oracledb):
    opciones = {
        "host": pedido["host"], "port": pedido["puerto"],
        "service_name": pedido["base"], "retry_count": 0,
        "tcp_connect_timeout": min(pedido["tiempo"], 10),
    }
    if pedido["ssl"] == "exigir":
        opciones.update(protocol="tcps", ssl_server_dn_match=True)
    inicio = time.monotonic()
    fase = "conexion"
    try:
        with oracledb.connect(user=pedido["usuario"], password=pedido["clave"],
                              params=oracledb.ConnectParams(**opciones)) as conexion:
            conexion.call_timeout = pedido["tiempo"] * 1000
            if pedido["probar"]:
                return {"version": conexion.version}
            fase = "consulta"
            with conexion.cursor() as cursor:
                cursor.arraysize = min(pedido["limite"] + 1, 100)
                cursor.execute("SET TRANSACTION READ ONLY")
                cursor.execute(pedido["sql"])
                columnas = [col[0] for col in cursor.description]
                filas = []
                restante = 16 * 1024 * 1024
                truncado = False
                for fila in cursor:
                    datos = ["<LOB>" if isinstance(valor, oracledb.LOB) else celda(valor) for valor in fila]
                    restante -= len(json.dumps(datos, ensure_ascii=True))
                    if len(filas) >= pedido["limite"] or restante < 0:
                        truncado = True
                        break
                    filas.append(datos)
                return {"columnas": columnas, "filas": filas, "truncado": truncado,
                        "ms": int((time.monotonic() - inicio) * 1000)}
    except (oracledb.Error, OSError, TypeError, ValueError) as error:
        detalle = str(error)[:2000]
        if pedido["clave"]:
            detalle = detalle.replace(pedido["clave"], "••••")
        return {"error": detalle, "fase": fase}


def main():
    pedido = json.load(sys.stdin)
    try:
        import oracledb
    except ImportError:
        return {"error": "Falta el controlador python3-oracledb.", "fase": "controlador"}
    oracledb.defaults.fetch_decimals = True
    return resultado(pedido, oracledb)


if __name__ == "__main__":
    print(json.dumps(main(), ensure_ascii=True))
