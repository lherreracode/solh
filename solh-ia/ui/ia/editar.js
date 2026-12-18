// El agente que escribe código (E5 de docs/editar.md): le pide al modelo cargado un cambio en el proyecto abierto en el Editor y
// muestra lo que propone como diff, archivo por archivo, con Aceptar o Rechazar. El modelo nunca escribe en el disco: «Aplicar»
// manda solo lo aceptado, y el servicio no aplica nada si algún archivo cambió desde que se propuso. Cada pedido se guarda en este
// equipo con lo aceptado y lo rechazado (no se usa para entrenar). El Editor recarga solo lo que cambió en el disco.
import { api } from '../../../api.js';
import { h } from '../../../dom.js';
import { markdown } from './markdown.js';

const TIPOS = { modificar: 'Modifica', crear: 'Crea', borrar: 'Borra' };
const numero = (n, d = 1) => Number(n).toLocaleString('es', { maximumFractionDigits: d });
const plural = (n, uno, varios) => `${n} ${n === 1 ? uno : varios}`;

/** El diff unificado, con una clase por tipo de línea. */
function verDiff(diff) {
  const lineas = diff.replace(/\n$/, '').split('\n').map((l, i) => {
    const clase = i < 2 ? 'cabecera' : l.startsWith('@@') ? 'trozo' : l[0] === '+' ? 'mas' : l[0] === '-' ? 'menos' : '';
    return h('span', { class: `ia-ed-l ${clase}`, texto: l + '\n' });
  });
  return h('pre', { class: 'ia-ed-diff', tabindex: 0 }, ...lineas);
}

/**
 * Pide `pedido` sobre `carpeta` y pinta el avance y la propuesta en un nodo que devuelve enseguida. Opciones: `abrir(rutaAbsoluta,
 * linea)`, `seguir` (de chat.js), `signal`, `copiar(texto)`, `modelo` (el repo cargado, para el registro) y `alTerminar()` (cuando
 * termina la propuesta, no cuando se aplica). Devuelve `{ nodo, cancelar }`.
 */
export function editar(carpeta, pedido, { abrir, seguir, signal, copiar, modelo, alTerminar }) {
  const titulo = h('div', { class: 'ia-rev-titulo' },
    h('strong', { texto: 'Cambios en el código' }),
    h('span', { class: 'ia-rev-carpeta', title: carpeta, texto: carpeta.split('/').filter(Boolean).pop() ?? carpeta }));
  const estado = h('div', { class: 'ia-rev-estado', role: 'status', texto: 'Leyendo el proyecto…' });
  const barra = h('progress', { class: 'ia-rev-barra', 'aria-label': 'Avance del pedido' });
  const bDetener = h('button', { type: 'button', class: 'aj-boton peligro', texto: 'Detener', onclick: () => cancelar() });
  const cuerpo = h('div', { class: 'ia-rev-cuerpo' });
  const nodo = h('article', { class: 'ia-msg ia-rev ia-ed' }, h('div', { class: 'ia-quien', texto: 'IA LH' }),
    h('div', { class: 'ia-rev-caja' }, titulo, h('div', { class: 'ia-rev-avance' }, barra, bDetener), estado, cuerpo));
  let trabajo = null, cancelado = false;

  async function cancelar() {
    cancelado = true;
    bDetener.disabled = true;
    if (trabajo) { try { await api('/api/ia/trabajos/cancelar', { metodo: 'POST', json: { id: trabajo }, signal }); } catch { /* ya terminó */ } }
  }

  function pintarPropuesta(p) {
    const cambios = p.cambios ?? [];
    const partes = [plural(p.llamadas, 'llamada', 'llamadas') + (p.errores ? ` (${p.errores} con error)` : ''),
      `${p.tokens} tokens`, `${numero(p.segundos)} s`, p.modelo].filter(Boolean);
    const prefijo = p.cancelado ? 'Detenido: ' : p.incompleto ? 'Sin terminar: ' : '';
    estado.textContent = prefijo + (cambios.length ? plural(cambios.length, 'archivo cambiado', 'archivos cambiados') : 'No propuso cambios')
      + ' · ' + partes.join(' · ');
    const avisos = [];
    if (p.sin_arreglar) {
      avisos.push(h('p', { class: 'ia-ed-aviso', texto: `Atención: ${plural(p.sin_arreglar, 'archivo sigue', 'archivos siguen')} con errores de sintaxis.` }));
    }
    if (p.incompleto && !p.cancelado) {
      avisos.push(h('p', { class: 'ia-ed-aviso', texto: 'El modelo no llegó a terminar: lo propuesto puede estar a medias.' }));
    }
    const resumen = p.respuesta ? [h('div', { class: 'ia-ed-respuesta' }, markdown(p.respuesta, copiar))] : [];
    if (!cambios.length) { cuerpo.replaceChildren(...resumen, ...avisos); return; }

    // null: sin decidir; true: aceptado; false: rechazado
    const decision = cambios.map(() => null);
    const raiz = carpeta.replace(/\/$/, '');
    const items = cambios.map((c, i) => {
      const bSi = h('button', { type: 'button', class: 'aj-boton', texto: 'Aceptar', 'aria-pressed': 'false', onclick: () => decidir(i, true) });
      const bNo = h('button', { type: 'button', class: 'aj-boton', texto: 'Rechazar', 'aria-pressed': 'false', onclick: () => decidir(i, false) });
      const lugar = abrir && c.tipo !== 'crear'
        ? h('button', { type: 'button', class: 'ia-rev-lugar', title: `Abrir ${c.ruta}`, texto: c.ruta, onclick: () => abrir(`${raiz}/${c.ruta}`, 1) })
        : h('code', { class: 'ia-rev-lugar', texto: c.ruta });
      const li = h('li', { class: `ia-ed-cambio ${c.tipo}` },
        h('div', { class: 'ia-ed-cabeza' },
          h('span', { class: 'ia-rev-gravedad', texto: TIPOS[c.tipo] ?? c.tipo }), lugar,
          h('span', { class: 'ia-ed-cuenta' }, h('span', { class: 'mas', texto: `+${c.agregadas}` }), ' ', h('span', { class: 'menos', texto: `−${c.quitadas}` })),
          h('span', { class: 'ia-ed-botones' }, bSi, bNo)),
        verDiff(c.diff));
      return { li, bSi, bNo };
    });
    const bTodos = h('button', { type: 'button', class: 'aj-boton', texto: 'Aceptar todos', onclick: () => cambios.forEach((_, i) => decidir(i, true)) });
    const bAplicar = h('button', { type: 'button', class: 'aj-boton principal', disabled: true, onclick: () => aplicar() });
    const resultado = h('div', { class: 'ia-rev-estado', role: 'status' });

    function pintarBotones() {
      items.forEach((it, i) => {
        it.bSi.setAttribute('aria-pressed', String(decision[i] === true));
        it.bNo.setAttribute('aria-pressed', String(decision[i] === false));
        it.li.classList.toggle('aceptado', decision[i] === true);
        it.li.classList.toggle('rechazado', decision[i] === false);
      });
      const n = decision.filter(d => d === true).length;
      const faltan = decision.filter(d => d === null).length;
      bAplicar.disabled = faltan > 0;
      bAplicar.textContent = faltan ? `Faltan decidir ${faltan}` : n ? `Aplicar ${plural(n, 'cambio', 'cambios')}` : 'Descartar todo';
    }
    function decidir(i, si) { decision[i] = si; pintarBotones(); }

    async function aplicar() {
      const aceptados = cambios.filter((_, i) => decision[i]).map(c => c.ruta);
      const todos = [bAplicar, bTodos, ...items.flatMap(it => [it.bSi, it.bNo])];
      todos.forEach(b => { b.disabled = true; });
      resultado.classList.remove('error');
      resultado.textContent = aceptados.length ? 'Aplicando…' : 'Guardando…';
      try {
        const r = await api('/api/ia/aplicar', { metodo: 'POST', signal, json: {
          carpeta, pedido, modelo: modelo ?? null, aceptados,
          cambios: cambios.map(({ ruta, antes, despues }) => ({ ruta, antes, despues })),
        } });
        resultado.textContent = (r.aplicados ? `${plural(r.aplicados, 'cambio aplicado', 'cambios aplicados')}.` : 'No se aplicó nada.')
          + (r.aviso ? ` ${r.aviso}` : ' Lo que aceptaste y rechazaste quedó guardado en este equipo.');
      } catch (e) {
        if (signal?.aborted) return;
        resultado.textContent = 'No se aplicó nada: ' + e.message;
        resultado.classList.add('error');
        todos.forEach(b => { b.disabled = false; });
        pintarBotones();
      }
    }

    pintarBotones();
    cuerpo.replaceChildren(...resumen, ...avisos,
      h('p', { class: 'ia-rev-nota', texto: 'Nada se escribió todavía. Revisá cada cambio: solo se aplica lo que aceptes, y si un archivo cambió mientras tanto no se aplica ninguno.' }),
      h('ul', { class: 'ia-ed-lista' }, ...items.map(it => it.li)),
      h('div', { class: 'ia-rev-acciones' }, bTodos, bAplicar),
      resultado);
  }

  (async () => {
    try {
      const r = await api('/api/ia/editar', { metodo: 'POST', signal, json: { carpeta, pedido } });
      trabajo = r.trabajo;
      if (cancelado) await cancelar();
      await seguir(trabajo, e => {
        if (e.tipo === 'avance') {
          barra.max = Math.max(1, e.total);
          barra.value = e.hecho;
          estado.textContent = `Paso ${e.hecho} de ${e.total}: ${e.ruta}`
            + (e.hallazgos ? ` (${plural(e.hallazgos, 'archivo cambiado', 'archivos cambiados')})` : '');
        } else if (e.tipo === 'fin') {
          pintarPropuesta(e.propuesta);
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
