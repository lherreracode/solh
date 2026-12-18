/** Error de un nodo del explorador: título, qué hacer, el detalle técnico y «Reintentar». */

const CAUSAS = [
  [/connection refused|os error 111/i, 'El servidor rechazó la conexión. Revisa que esté encendido y que el puerto sea el correcto.'],
  [/timed? ?out|os error 110/i, 'El servidor no respondió a tiempo. Revisa la red o la VPN.'],
  [/lookup address|name or service not known|no address associated|could not resolve/i, 'No se encontró el servidor. Revisa el nombre y la red o la VPN.'],
  [/password|contraseñ|access denied|authentication/i, 'El servidor rechazó el usuario o la contraseña.'],
  [/no route to host|network is unreachable|os error 11[13]/i, 'No hay camino hasta el servidor. Revisa la red o la VPN.'],
];

/** `No se pudo conectar. — detalle` → título, explicación (si se reconoce la causa) y detalle. */
export function partesError(texto) {
  const i = texto.indexOf(' — ');
  const titulo = i < 0 ? 'No se pudo cargar' : texto.slice(0, i).replace(/\.$/, '');
  const detalle = i < 0 ? texto : texto.slice(i + 3);
  return { titulo, causa: CAUSAS.find(([patron]) => patron.test(detalle))?.[1] ?? '', detalle };
}

export function errorNodo(h, texto, reintentar) {
  const { titulo, causa, detalle } = partesError(texto);
  return h('div', { class: 'bd-error-nodo', role: 'alert' },
    h('strong', { texto: titulo }),
    causa ? h('p', { texto: causa }) : null,
    h('code', { texto: detalle }),
    h('button', { type: 'button', class: 'aj-boton', texto: 'Reintentar', onclick: reintentar }));
}
