// Winboy: administración de routers MikroTik por la API RouterOS. La interfaz es una página propia (winbox/) que el shell muestra en un marco del
// mismo origen; todo lo demás (conexión, lectura y cambios en el router) lo hace solhd en /api/winbox/*.
import { h } from '../../dom.js';

export async function montar(contenedor) {
  const marco = h('iframe', { class: 'wb-marco', src: 'apps/winbox/web/index.html', title: 'Winboy', allow: '' });
  contenedor.replaceChildren(marco);
  return { mostrar() { try { marco.contentWindow?.focus(); } catch { marco.focus(); } } };
}
