// Ventanas nativas (los programas que maneja labwc, como DBeaver) en el dock: al minimizarlas siguen a la vista y un clic las trae al frente.
// Van siempre al final, después de las aplicaciones fijadas; no se reordenan ni se guardan. Se consulta /api/ventanas mientras el escritorio está visible.
const CADA_MS = 2000;

const normal = t => String(t ?? '').toLowerCase().replace(/[^a-z0-9]/g, '');

/** La aplicación de Linux instalada que corresponde a una ventana, para usar su icono (p. ej. clase «DBeaver», id «dbeaver-ce»). */
export function appDeVentana(clase, apps) {
  const c = normal(clase.split('.').at(-1));
  if (c.length < 3) return null;
  return apps.find(a => normal(a.id) === c) ?? apps.find(a => normal(a.id).startsWith(c) || normal(a.nombre).startsWith(c)) ?? null;
}

export function iniciarDockNativas({ dock, api, h, ico, apps, alCambiar, pagina = document, esperar = setTimeout }) {
  const botones = new Map(); // id de ventana → botón
  function crear(v) {
    const app = appDeVentana(v.clase ?? '', apps);
    return h('button', {
      type: 'button', class: 'mosaico', draggable: 'false', 'data-nativa': String(v.id), 'data-tono': app ? 'linux' : null,
      style: app?.imagen ? 'background:none;box-shadow:none' : null, tabindex: '-1',
      onclick: () => api('/api/ventanas/activar', { metodo: 'POST', params: { id: String(v.id) } }).catch(e => console.error('No se pudo activar la ventana:', e)),
    }, app?.imagen ? h('img', { src: app.imagen, alt: '', draggable: 'false', style: 'width:100%;height:100%;object-fit:contain' }) : ico('maximizar'));
  }
  async function actualizar() {
    let lista;
    try { lista = (await api('/api/ventanas')).ventanas ?? []; } catch { return; } // sin respuesta: se deja como está
    const vivas = new Set(lista.map(v => v.id));
    let cambio = false;
    for (const [id, boton] of botones) if (!vivas.has(id)) { boton.remove(); botones.delete(id); cambio = true; }
    for (const v of lista) {
      let boton = botones.get(v.id);
      if (!boton) { boton = crear(v); botones.set(v.id, boton); dock.append(boton); cambio = true; }
      boton.setAttribute('data-tooltip', v.titulo);
      boton.setAttribute('aria-label', v.titulo);
      boton.setAttribute('aria-pressed', 'true');
    }
    if (cambio) alCambiar();
  }
  const sondear = async () => {
    if (!pagina.hidden) await actualizar();
    esperar(sondear, CADA_MS);
  };
  sondear();
  return { actualizar };
}
