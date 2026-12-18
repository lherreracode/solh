# solh-vpn

Complemento **VPN** de SOLH (se instala desde la Tienda). Conecta a Cisco AnyConnect / Secure Client, Juniper/Pulse, GlobalProtect, F5, Fortinet y Array **usando OpenConnect**: no reimplementa ningún protocolo.

## Piezas

- `src/main.rs`: el mismo binario hace de servicio (`servir`, lo arranca `solhd`; API en `/api/vpn/*`), de ayudante con privilegios (`ayudante …`) y de «navegador» de OpenConnect para SAML (`solh-vpn https://…`).
- `src/ayudante.rs`: lo único que corre como root, por `sudo` (`sudoers/solh-vpn`, solo `ayudante conectar *` y `ayudante desconectar`). Valida de nuevo todo y arma él mismo la orden de `openconnect`: nadie le pasa opciones ni scripts.
- `src/conexion.rs`: arranca la conexión, interpreta la salida de openconnect y mantiene el estado (conectando, conectada, error). La contraseña viaja por la entrada estándar, nunca por la línea de órdenes, y no se guarda.
- `src/perfiles.rs`: conexiones guardadas en `~/.config/solh/vpn.json` (servidor, tipo, usuario, grupo; sin contraseña).
- `ui/`: la interfaz del shell (`vpn.js`, `vpn.css`). Manifiesto en `manifiesto.json`; entrada de la Tienda en `solh/profiles/kiosk/tienda/catalogo.json`.

## Inicio de sesión en el navegador (SAML)

Con «Iniciar sesión en el navegador», openconnect se lanza con `--external-browser=/usr/bin/solh-vpn`; este anota la dirección en su salida, el servicio la lee y la interfaz la abre en el Navegador SOLH. OpenConnect espera solo a que termine el inicio de sesión.

## Preguntas durante el inicio de sesión (segundo factor)

openconnect corre interactivo (`--passwd-on-stdin`) y el servicio mantiene abierta su entrada. Una línea sin terminar que lleva 600 ms quieta y acaba en «:» o «?» se toma como pregunta: «Verification Code:», un PIN, la contraseña de un certificado, «Enter 'yes' to accept…» del certificado del servidor, etc. La interfaz la muestra con las últimas líneas del registro y manda la respuesta por `/api/vpn/responder`. Solo la pregunta «Password:» a secas se contesta sola con la contraseña dada al conectar (que se olvida al usarla); la respuesta nunca se guarda ni se anota en el registro.

## Certificados de cliente y verificación del equipo

- **Certificado** (`--certificate`, `--sslkey`): el archivo debe ser del usuario que llamó a `sudo` y estar dentro de su carpeta personal (se resuelven los enlaces); así root nunca lee archivos ajenos. Si tiene contraseña, openconnect la pregunta.
- **HostScan** (`--csd-wrapper`): solo acepta un script de root, ejecutable, no modificable por otros y en `/usr` u `/opt`, o cualquiera podría hacer ejecutar lo que quisiera como root. **SOLH no trae ninguna verificación del equipo ni la simula**: la de Cisco es un programa propietario que baja del servidor y revisa la máquina, y lo tiene que instalar quien administra la VPN.

## Límites

- Probado con pruebas unitarias y con el servicio en modo simulado (`SOLH_SIMULAR=1`, que pregunta un código). **Sin probar contra un servidor VPN real**: la detección de preguntas depende de cómo escribe openconnect en una tubería.
- El dispositivo `tun` y el script `vpnc-script` los pone el sistema (dependencias `openconnect` y `vpnc-scripts`).

## Probar

```sh
PATH=$HOME/.cargo/bin:$PATH cargo test
./construir-deb.sh --help   # arma el .deb y lo deja en el repositorio apt (ver ../solh-repo)
```
