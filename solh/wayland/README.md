# solh-wayland

Acceso directo a Wayland para SOLH, sin programas externos (ni `grim`, `wlr-randr` ni `swaylock`), para la sesión con labwc. Lo usan `solhd` y `solh-sesion`.
Tiene la conexión (`Conn::abrir`, que se usa por `&Conn`), la lista de globales que ofrece el compositor, `pantallas` (salidas, modos, rotación), `monitores` (posición,
principal, `organizar` y `organizar_en`), `capturas`, `ventanas`, `portapapeles`, `energia` (inactividad y apagado de pantallas), `bloqueo` (`ext-session-lock`), `capa`
(superficies de `wlr-layer-shell`, el splash), `teclado` (xkbcommon) y `shm` (buffers de memoria compartida).

## Pruebas

```sh
PATH=$HOME/.cargo/bin:$PATH cargo test --release --manifest-path wayland/Cargo.toml
```

## Clientes de prueba (`examples/`)

Sirven para ver qué hace un compositor sin escribir código de SOLH. Corren contra la sesión que indique `WAYLAND_DISPLAY`, por ejemplo un `labwc` anidado:

| Ejemplo | Qué hace |
|---|---|
| `probar globals` | lista los globales del compositor y cuáles de los que SOLH necesita faltan |
| `probar pantallas \| monitores \| organizar [PRINCIPAL] \| organizar-en 'N X Y;N X Y' \| fijar SALIDA ID [rotación]` | prueban `pantallas` y `monitores` contra un compositor (con `labwc` sin pantalla: `WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=2`) |
| `probar toplevels` | lista las ventanas (`app_id`, título, estado) por `wlr-foreign-toplevel-management` y `ext-foreign-toplevel-list` |
| `salidas [fijar NOMBRE ANCHO ALTO X Y \| apagar NOMBRE]` | lista y configura salidas con `wlr-output-management` |
| `capturar ARCHIVO.png [SALIDA]` | copia una salida a PNG con `wlr-screencopy` |
| `bloquear SEGUNDOS desbloquear\|morir` | bloqueo de sesión con `ext-session-lock-v1` |
| `portapapeles copiar TEXTO \| leer \| ofertas` | portapapeles con `wlr-data-control` |
| `ventana_grande APP_ID ANCHO ALTO [SEG ANCHO ALTO]` | una ventana `xdg_toplevel` para ver colocación y tamaño |

La lógica que no depende del protocolo (modos, EDID, disposición de monitores, recorte de capturas) vive en `../comun/` (`solh-comun::pantalla` y `::captura`), que `solhd` también usa directo.
