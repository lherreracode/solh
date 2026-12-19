# Política de seguridad

SOLH incluye un servicio local (`solhd`), un cortafuegos y un gestor de sesión, así que los problemas de seguridad se toman en serio.

## Cómo informar una vulnerabilidad

**No abras un issue público.** Usa el aviso privado de GitHub: pestaña *Security* del repositorio → *Report a vulnerability*.

Incluye, si puedes: qué componente afecta, los pasos para reproducirlo y qué impacto tiene. Se responde en la medida de lo posible en pocos días.

## Alcance

- Servicios y herramientas de este repositorio (`solhd`, `solh-sesion`, `solh-admin`, `solh-visor`, complementos `solh-*`).
- El shell web y su comunicación con `solhd`.

Los fallos de Debian, CEF u otros programas de terceros hay que informarlos a sus proyectos.

## Qué no hay que publicar nunca

Claves de firma, contraseñas, tokens ni copias de `configuraciones/`. Si encuentras alguno en el historial, avísalo por el mismo canal privado.
