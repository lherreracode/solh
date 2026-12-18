// Revisión de código con IA LH (R3 de docs/revisar.md): revisa los cambios del proyecto abierto en el Editor con el modelo cargado
// y muestra los hallazgos; cada uno abre el archivo en su línea. Es de solo lectura: el servicio corre git con opciones seguras y
// no ejecuta nada del repo. Lo usa el chat (chat.js) cuando quien lo aloja le dice cuál es el proyecto.
import { api } from '../../../api.js';
import { h } from '../../../dom.js';
import { markdown } from './markdown.js';

const GRAVEDADES = { error: 'Error', riesgo: 'Riesgo', estilo: 'Estilo' };
const numero = (n, d = 1) => Number(n).toLocaleString('es', { maximumFractionDigits: d });

/**
 * Revisa `carpeta` y pinta el avance y el informe en un nodo que devuelve enseguida. Opciones: `base` (referencia de git; sin ella,
 * los cambios sin commit o el último commit), `agente` (R5: busca en el repo las definiciones que usa el cambio y analiza antes de
 * responder; más lento), `abrir(rutaAbsoluta, linea)`, `seguir` (de chat.js), `signal`, `copiar(texto)` y `alTerminar()`.
 * Devuelve `{ nodo, cancelar }`.
 */
export function revisar(carpeta, { base, agente = false, abrir, seguir, signal, copiar, alTerminar }) {
  const titulo = h('div', { class: 'ia-rev-titulo' },
    h('strong', { texto: agente ? 'Revisión de código a fondo' : 'Revisión de código' }),
    h('span', { class: 'ia-rev-carpeta', title: carpeta, texto: carpeta.split('/').filter(Boolean).pop() ?? carpeta }));
  const estado = h('div', { class: 'ia-rev-estado', role: 'status', texto: 'Juntando los cambios…' });
  const barra = h('progress', { class: 'ia-rev-barra', max: 1, value: 0, 'aria-label': 'Avance de la revisión' });
  const bDetener = h('button', { type: 'button', class: 'aj-boton peligro', texto: 'Detener', onclick: () => cancelar() });
  const cuerpo = h('div', { class: 'ia-rev-cuerpo' });
  const nodo = h('article', { class: 'ia-msg ia-rev' }, h('div', { class: 'ia-quien', texto: 'IA LH' }),
    h('div', { class: 'ia-rev-caja' }, titulo, h('div', { class: 'ia-rev-avance' }, barra, bDetener), estado, cuerpo));
  let trabajo = null, cancelado = false;

  async function cancelar() {
    cancelado = true;
    bDetener.disabled = true;
    if (trabajo) { try { await api('/api/ia/trabajos/cancelar', { metodo: 'POST', json: { id: trabajo }, signal }); } catch { /* ya terminó */ } }
  }

  function pintarInforme(inf, md) {
    const lista = inf.hallazgos ?? [];
    const cuenta = g => lista.filter(x => x.gravedad === g).length;
    const partes = [`${inf.pedazos} ${inf.pedazos === 1 ? 'pedazo' : 'pedazos'} en ${numero(inf.segundos)} s`, inf.modelo];
    estado.textContent = (inf.cancelado ? 'Detenida: ' : '') + (lista.length
      ? `${lista.length} hallazgos (errores ${cuenta('error')}, riesgos ${cuenta('riesgo')}, estilo ${cuenta('estilo')}) · ${partes.join(' · ')}`
      : `Sin hallazgos · ${partes.join(' · ')}`);
    const unir = r => `${inf.raiz.replace(/\/$/, '')}/${r}`;
    const items = lista.map(x => {
      const lugar = x.linea ? `${x.ruta}:${x.linea}` : x.ruta;
      return h('li', { class: `ia-rev-hallazgo ${x.gravedad}` },
        h('span', { class: 'ia-rev-gravedad', texto: GRAVEDADES[x.gravedad] ?? x.gravedad }),
        abrir
          ? h('button', { type: 'button', class: 'ia-rev-lugar', title: `Abrir ${lugar}`, texto: lugar, onclick: () => abrir(unir(x.ruta), x.linea ?? 1) })
          : h('code', { class: 'ia-rev-lugar', texto: lugar }),
        h('div', { class: 'ia-rev-texto' }, markdown(x.texto, copiar)));
    });
    const extra = [];
    if (inf.otros?.length) {
      extra.push(h('details', { class: 'ia-rev-extra' }, h('summary', { texto: `Otros comentarios (${inf.otros.length})` }),
        h('ul', {}, ...inf.otros.map(o => h('li', {}, h('code', { texto: o.ruta }), ' ', o.texto)))));
    }
    if (inf.omitidos?.length) {
      extra.push(h('details', { class: 'ia-rev-extra' }, h('summary', { texto: `No revisado (${inf.omitidos.length})` }),
        h('ul', {}, ...inf.omitidos.map(o => h('li', {}, h('code', { texto: o.ruta }), `: ${o.motivo}`)))));
    }
    cuerpo.replaceChildren(
      h('p', { class: 'ia-rev-nota', texto: `${inf.comparacion}. Revisión automática con un modelo local: comprobá cada hallazgo en el código.` }),
      ...(items.length ? [h('ul', { class: 'ia-rev-lista' }, ...items)] : []),
      ...extra,
      h('div', { class: 'ia-rev-acciones' },
        h('button', { type: 'button', class: 'aj-boton', texto: 'Copiar informe', onclick: () => copiar(md).catch(() => {}) })));
  }

  (async () => {
    try {
      const r = await api('/api/ia/revisar', { metodo: 'POST', signal, json: { carpeta, ...(base ? { base } : {}), ...(agente ? { agente } : {}) } });
      trabajo = r.trabajo;
      if (cancelado) await cancelar();
      await seguir(trabajo, e => {
        if (e.tipo === 'avance') {
          barra.max = Math.max(1, e.total);
          barra.value = e.hecho;
          estado.textContent = e.total === 0 ? 'No hay cambios para revisar.'
            : e.hecho === 0 ? `${e.total} ${e.total === 1 ? 'pedazo' : 'pedazos'} para revisar…`
              : `${e.hecho} de ${e.total}: ${e.ruta} (${e.hallazgos} hallazgos)`;
        } else if (e.tipo === 'fin') {
          pintarInforme(e.informe, e.markdown);
        } else if (e.tipo === 'error') {
          estado.textContent = 'Error: ' + e.mensaje;
          estado.classList.add('error');
        }
      }, signal);
    } catch (e) {
      if (signal?.aborted) return;
      estado.textContent = 'Error: ' + e.message;
      estado.classList.add('error');
    } finally {
      barra.remove();
      bDetener.remove();
      if (!signal?.aborted) alTerminar?.();
    }
  })();
  return { nodo, cancelar };
}
