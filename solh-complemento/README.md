# solh-complemento

Biblioteca común de los **complementos** de SOLH: los servicios que se instalan aparte desde la Tienda (`solh-discos`, `solh-correo`, `solh-bd`…). Es independiente de `solh/`.

Un complemento es un programa propio que `solhd` arranca cuando hace falta y al que le pasa las peticiones de su parte de la API por un **socket Unix privado** (`$XDG_RUNTIME_DIR/solh-<id>.sock`, modo 0600, solo el mismo usuario). `solhd` sigue siendo la única puerta: valida el token de sesión y el origen antes de pasar nada.

## Qué trae

| Módulo | Para qué |
|---|---|
| `servicio` | El servidor del socket (`principal`, `servir`): una línea de JSON por conexión, y se apaga solo tras un rato sin uso ni trabajo en curso (`ocupado`) |
| `http`, `error` | `Peticion`, `Respuesta` y `Error::Http(código, mensaje)`, los mismos tipos que tenía el código dentro de `solhd` |
| `entorno`, `ordenes`, `procesos`, `bloquear` | Vienen de [`solh-base`](../solh-base) (los comparte con `solhd`) y se reexportan: el entorno inyectable por hilo (`entorno::casa()`; las pruebas lo aíslan con `con_casa` / `con_vars`), las órdenes externas detrás de un trait y los procesos con su grupo |
| `seguridad` | Reexportado de `solh-base` (característica `secretos`): secretos en disco, clave maestra 0600 por dominio y cifrado ChaCha20-Poly1305 con AAD por dominio |
| `espacio` | `comprobar_espacio`: avisa «No hay espacio suficiente» antes de escribir |

## Protocolo

```text
petición   {"metodo":"POST","ruta":"/api/bd/ejecutar","consulta":[["id","x"]],"cuerpo":"{…}"}
respuesta  {"estado":200,"cuerpo":"{…}"}
```

## Usarla en un complemento nuevo

```toml
solh-complemento = { path = "../solh-complemento" }
```

```rust
fn main() {
    solh_complemento::servicio::principal("miapp", env!("CARGO_PKG_VERSION"), std::time::Duration::from_secs(180),
        std::sync::Arc::new(|p, simular| mi_modulo::rutas(p, simular)),   // Option<Respuesta>: None si la ruta no es suya
        std::sync::Arc::new(mi_modulo::ocupado));                         // ¿hay trabajo que impida apagarlo?
}
```

El programa se invoca como `<programa> servir [SOCKET]`; `SOLH_SIMULAR=1` pasa `simular = true` y `SOLH_INACTIVIDAD=<segundos>` cambia el tiempo sin uso antes de apagarse. Para que aparezca en SOLH hacen falta un `manifiesto.json` y un `paquete.json` (ver [`solh-repo`](../solh-repo)) y su entrada en el catálogo de la Tienda.

## Pruebas

`cargo test` (6): el servidor del socket, el entorno aislado, el cifrado y el espacio libre.
