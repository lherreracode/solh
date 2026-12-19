# Se carga desde /etc/profile solo en el inicio de sesión local de la cuenta del escritorio (uid 1000: el instalador puede renombrarla), en tty1.
# Esa sesión entra sola, sin contraseña: no puede terminar en una consola abierta. El `exec` reemplaza a la shell de inicio, así que cortar el arranque
# (Ctrl+C) cierra la sesión en vez de dejar el símbolo del sistema. Si el kiosk termina o se rinde, la consola de reparación pide la contraseña, salvo
# donde el equipo ya arranca sin pedirla (USB en vivo, `SOLH_ACCESO=0`). No se vuelve a arrancar solo, para no repetir un fallo sin fin.
if [ "$(id -u)" = 1000 ] && [ -z "${DISPLAY:-}" ] && [ "$(tty 2>/dev/null)" = /dev/tty1 ]; then
  exec /bin/sh -c '
    /usr/local/bin/solh-sesion kiosk
    grep -qsx SOLH_ACCESO=0 /etc/solh/kiosk.conf && exec /bin/bash
    printf "\nLa sesion grafica termino. Para abrir la consola de reparacion, escribe la clave de tu usuario.\n"
    exec /bin/su "$(id -un)" -s /bin/bash'
fi
