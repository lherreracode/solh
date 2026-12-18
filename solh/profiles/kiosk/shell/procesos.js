// Procesos: consumo de CPU y memoria y cierre de procesos del propio usuario.
// El servicio (solhd) rechaza lo esencial para la sesión aunque la interfaz lo pidiera; aquí solo se explica por qué.
import { api } from './api.js';
import { h, ico, bytes } from './dom.js';
import { crearDialogos } from './dialogos.js';

const COLUMNAS = [['nombre', 'Nombre'], ['pid', 'PID'], ['usuario', 'Usuario'], ['cpu', 'CPU'], ['memoria', 'Memoria'], ['estado', 'Estado']];
const ESTADOS = { R: 'En ejecución', S: 'Durmiendo', D: 'Esperando disco', I: 'Inactivo', T: 'Detenido', t: 'Detenido', Z: 'Zombi', X: 'Terminado' };
const natural = new Intl.Collator('es', { numeric: true, sensitivity: 'base' });
const pausa = ms => new Promise(r => setTimeout(r, ms));
const clave = p => `${p.pid}:${p.inicio}`;
const fmtCpu = c => (c == null ? '—' : c.toLocaleString('es', { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + ' %');

export async function montar(contenedor) {
  const P = { lista: [], nucleos: 1, solo: true, filtro: '', orden: ['cpu', -1], sel: null, error: '', temporizador: null, ocupado: false };

  const filtro = h('input', { type: 'search', class: 'aj-campo pr-buscar', placeholder: 'Filtrar por nombre, usuario o PID', 'aria-label': 'Filtrar procesos', spellcheck: 'false', autocomplete: 'off',
    oninput: e => { P.filtro = e.target.value; pintar(); } });
  const soloMios = h('input', { type: 'checkbox', checked: true, onchange: e => { P.solo = e.target.checked; pintar(); } });
  const resumen = h('span', { class: 'pr-resumen', role: 'status' });
  const barra = h('div', { class: 'pr-barra' }, filtro, h('label', { class: 'pr-check' }, soloMios, h('span', { texto: 'Solo mis procesos' })), resumen,
    h('button', { type: 'button', class: 'aj-boton', title: 'Actualizar ahora', onclick: () => refrescar() }, ico('actualizar'), h('span', { texto: ' Actualizar' })));
  const cabecera = h('tr', {}, COLUMNAS.map(([id, texto]) => h('th', { scope: 'col', 'data-col': id, 'aria-sort': 'none' },
    h('button', { type: 'button', onclick: () => ordenar(id) }, h('span', { texto }), h('i', { class: 'pr-flecha', 'aria-hidden': 'true' })))));
  const cuerpoTabla = h('tbody');
  const tabla = h('table', { class: 'pr-tabla' }, h('thead', {}, cabecera), cuerpoTabla);
  const vacio = h('p', { class: 'pr-vacio', hidden: true });
  const scroll = h('div', { class: 'pr-scroll' }, tabla, vacio);
  const detalle = h('aside', { class: 'pr-detalle', 'aria-label': 'Detalle del proceso' });
  const raiz = h('div', { class: 'pr' }, barra, h('div', { class: 'pr-cuerpo' }, scroll, detalle));
  contenedor.replaceChildren(raiz);
  const { confirmar, aviso } = crearDialogos(raiz, () => filtro);

  function ordenar(col) {
    P.orden = P.orden[0] === col ? [col, -P.orden[1]] : [col, ['nombre', 'usuario', 'estado'].includes(col) ? 1 : -1];
    pintar();
  }

  const visibles = () => {
    const f = P.filtro.trim().toLowerCase();
    const [col, dir] = P.orden;
    const v = P.lista.filter(p => (!P.solo || p.mio) && (!f || p.nombre.toLowerCase().includes(f) || p.usuario.toLowerCase().includes(f) || p.comando.toLowerCase().includes(f) || String(p.pid) === f));
    const val = p => (col === 'cpu' ? p.cpu ?? -1 : col === 'memoria' ? p.memoria : col === 'pid' ? p.pid : String(p[col]));
    return v.sort((a, b) => (typeof val(a) === 'number' ? val(a) - val(b) : natural.compare(val(a), val(b))) * dir || a.pid - b.pid);
  };

  function pintar() {
    const v = visibles();
    const hijosDe = new Map();
    for (const p of P.lista) hijosDe.set(p.ppid, (hijosDe.get(p.ppid) ?? 0) + 1);
    cuerpoTabla.replaceChildren(...v.map(p => h('tr', {
      class: 'pr-fila' + (p.bloqueado ? ' bloqueado' : '') + (P.sel === clave(p) ? ' sel' : ''), tabindex: '0', 'aria-selected': String(P.sel === clave(p)),
      onclick: () => elegir(p), onkeydown: e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); elegir(p); } },
    },
      h('td', { class: 'pr-nombre', title: p.comando }, p.bloqueado && p.mio ? ico('candado') : null, h('span', { texto: p.nombre })),
      h('td', { class: 'num', texto: String(p.pid) }), h('td', { texto: p.usuario }),
      h('td', { class: 'num' + (p.cpu > 50 ? ' alto' : ''), texto: fmtCpu(p.cpu) }), h('td', { class: 'num', texto: bytes(p.memoria, 1) }),
      h('td', { class: 'pr-estado', texto: ESTADOS[p.estado] ?? p.estado }))));
    for (const th of cabecera.children) {
      const activo = th.dataset.col === P.orden[0];
      th.setAttribute('aria-sort', activo ? (P.orden[1] > 0 ? 'ascending' : 'descending') : 'none');
      th.querySelector('.pr-flecha').textContent = activo ? (P.orden[1] > 0 ? '▲' : '▼') : '';
    }
    vacio.hidden = v.length > 0 || !!P.error;
    vacio.textContent = P.lista.length ? 'Ningún proceso coincide con el filtro.' : 'Cargando…';
    const memoria = v.reduce((s, p) => s + p.memoria, 0), cpu = v.reduce((s, p) => s + (p.cpu ?? 0), 0);
    resumen.textContent = P.error ? P.error : `${v.length} procesos · CPU ${fmtCpu(cpu)} (de ${P.nucleos * 100} %) · Memoria ${bytes(memoria, 1)}`;
    resumen.classList.toggle('aviso-texto', !!P.error);
    pintarDetalle(hijosDe);
  }

  function elegir(p) { P.sel = clave(p); pintar(); }

  function pintarDetalle(hijosDe) {
    const p = P.lista.find(x => clave(x) === P.sel);
    if (!p) {
      P.sel = null;
      detalle.replaceChildren(h('p', { class: 'pr-vacio', texto: 'Elige un proceso para ver su detalle y poder cerrarlo.' }));
      return;
    }
    const hijos = hijosDe.get(p.pid) ?? 0;
    const arbol = h('input', { type: 'checkbox', disabled: !!p.bloqueado || !hijos });
    const accion = (texto, senal, clase) => h('button', { type: 'button', class: 'aj-boton ' + clase, texto, disabled: !!p.bloqueado || P.ocupado, onclick: () => enviar(p, senal, arbol.checked, hijos) });
    detalle.replaceChildren(...[
      h('h3', { texto: p.nombre }),
      h('dl', { class: 'pr-dl' },
        h('dt', { texto: 'PID' }), h('dd', { texto: `${p.pid} (padre ${p.ppid})` }),
        h('dt', { texto: 'Usuario' }), h('dd', { texto: p.usuario }),
        h('dt', { texto: 'CPU · Memoria' }), h('dd', { texto: `${fmtCpu(p.cpu)} · ${bytes(p.memoria, 1)}` }),
        h('dt', { texto: 'Hilos · Hijos' }), h('dd', { texto: `${p.hilos} · ${hijos}` }),
        h('dt', { texto: 'Comando' }), h('dd', { class: 'pr-comando', texto: p.comando })),
      p.bloqueado ? h('p', { class: 'pr-motivo', role: 'note' }, ico('candado'), h('span', { texto: ' ' + p.bloqueado + ' No se puede cerrar desde aquí.' })) : null,
      h('div', { class: 'pr-acciones' }, accion('Terminar', 'TERM', 'principal'), accion('Forzar cierre', 'KILL', 'peligro')),
      h('label', { class: 'pr-check' }, arbol, h('span', { texto: 'Incluir sus procesos hijos' })),
      h('p', { class: 'pr-ayuda', texto: '«Terminar» le pide al programa que se cierre (puede guardar antes). «Forzar cierre» lo detiene al instante y puede perder datos sin guardar.' })].filter(Boolean)); // replaceChildren convertiría un null en el texto «null»
  }

  async function enviar(p, senal, conHijos, hijos) {
    const fuerte = senal === 'KILL';
    const incluye = conHijos && hijos ? `\n\nSe cerrarán también sus procesos hijos (${hijos}).` : '';
    const r = await confirmar(fuerte ? 'Forzar el cierre' : 'Terminar el proceso',
      fuerte ? `«${p.nombre}» (PID ${p.pid}) se detendrá al instante. Puede perderse lo que no esté guardado.${incluye}` : `Se le pedirá a «${p.nombre}» (PID ${p.pid}) que se cierre.${incluye}`,
      [{ texto: 'Cancelar', valor: null }, { texto: fuerte ? 'Forzar cierre' : 'Terminar', valor: 'si', peligro: true }]);
    if (r !== 'si') return;
    P.ocupado = true; pintar();
    try {
      await api('/api/procesos/terminar', { metodo: 'POST', params: { pid: p.pid, inicio: p.inicio, senal, arbol: conHijos ? '1' : '0' } });
      await pausa(fuerte ? 400 : 1200);
      await refrescar();
      const sigue = P.lista.find(x => clave(x) === clave(p) && x.estado !== 'Z');
      if (sigue) await aviso('Sigue en marcha', fuerte ? `«${p.nombre}» no desapareció todavía; actualiza la lista en unos segundos.` : `«${p.nombre}» no se cerró. Puede estar guardando o ignorando la orden: espera un momento o usa «Forzar cierre».`);
    } catch (e) { await aviso('No se pudo cerrar', e.message); }
    P.ocupado = false; pintar();
  }

  async function refrescar() {
    try {
      const d = await api('/api/procesos');
      P.lista = d.procesos; P.nucleos = d.nucleos; P.error = '';
    } catch (e) { P.error = e.message; }
    pintar();
  }

  const iniciarTemporizador = () => { clearInterval(P.temporizador); P.temporizador = setInterval(() => { if (!document.hidden && !P.ocupado) refrescar(); }, 2500); };
  pintar();
  await refrescar();
  iniciarTemporizador();
  return {
    // Con la ventana oculta no se consulta nada.
    mostrar() { refrescar(); iniciarTemporizador(); },
    ocultar() { clearInterval(P.temporizador); P.temporizador = null; },
  };
}
