# Seguridad y privacidad

- El juego es solo interfaz: no tiene servicio, no abre puertos ni llama a Internet. Todo se sirve desde `usr/share/solh/shell/apps/piloto/` y se ejecuta dentro del shell de SOLH.
- No hay publicidad, telemetría remota, microtransacciones, servicios de terceros ni dependencias de ejecución. No se usan fuentes ni recursos remotos.
- **No se usa `eval`, `new Function` ni interpretación de datos como código.** Los archivos de perfil y configuración se analizan con `JSON.parse` y se normalizan contra listas blancas de identificadores, límites numéricos y tamaños máximos.
- Los perfiles versionados (`solh.games.v2.piloto.perfil` y los de interfaz/audio cuando está activa la opción) migran las claves v1 sin borrar el progreso reconocible. Los datos corruptos se descartan solo en el campo afectado; el juego arranca con valores por omisión.
- La selección de aeronave solo acepta ids del registro; las rutas de sprites se construyen desde constantes del proyecto, nunca desde datos del perfil.
- El audio se inicializa después de una interacción del usuario; no se crea un `AudioContext` por efecto y no se registran grabaciones.
- Las herramientas de desarrollo (`herramientas/`) y las pruebas no se instalan en el paquete productivo, salvo los recursos bajo `ui/`. Los laboratorios no escriben el perfil real.
- El empaquetado Debian no incluye secretos ni credenciales. La clave de firma del repositorio está fuera de este proyecto y no se lee desde aquí.

Pendiente de validar en el entorno final: permisos reales de `localStorage` en el WebKitGTK del shell y la instalación limpia del `.deb` (sección 50 del pedido de la etapa 17). No se ha publicado nada.

