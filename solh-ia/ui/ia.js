// IA LH: administración del modelo local (qué bajar, cuál cargar y cuándo soltarlo), rendimiento y diagnóstico de la GPU.
// El chat no está aquí: vive en el panel de agentes del Editor (Ctrl+I, pestaña «IA LH»; ver ia/chat.js). Las descargas
// son trabajos del servicio que se siguen con sondeo largo.
import { api } from '../../api.js';
import { h, bytes } from '../../dom.js';
import { crearDialogos } from '../../dialogos.js';
import { seguir } from './ia/chat.js';
import { montarInstaladores } from './ia/herramientas.js';

const corto = s => (s ?? '').slice(0, 7);
const numero = (n, d = 1) => Number(n).toLocaleString('es', { maximumFractionDigits: d });

export function montar(contenedor, _opciones, signal) {
  const { confirmar, aviso } = crearDialogos(contenedor, () => botonesPestana[0]);
  const E = {
    estado: null,
    modelos: [],
    catalogo: [],
    siguiendo: new Set(),
    progreso: new Map(),
    cargando: null,
  };

  // ---- estructura ----
  const resumen = h('div', { class: 'ia-resumen', role: 'status' });
  const pestanas = ['Modelos', 'Rendimiento', 'Diagnóstico', 'Herramientas'];
  const botonesPestana = pestanas.map(n => h('button', { type: 'button', role: 'tab', class: 'ia-pestana', texto: n, onclick: () => mostrar(n) }));
  const paneles = Object.fromEntries(pestanas.map(n => [n, h('section', { role: 'tabpanel', class: 'ia-panel', 'aria-label': n, hidden: true })]));
  contenedor.replaceChildren(h('div', { class: 'ia' },
    h('div', { class: 'ia-principal' }, h('div', { class: 'ia-pestanas', role: 'tablist' }, h('span', { class: 'ia-titulo', texto: 'IA LH' }), botonesPestana),
      resumen, ...Object.values(paneles))));

  const refrescarHerramientas = montarInstaladores(paneles.Herramientas, signal);

  function mostrar(nombre) {
    pestanas.forEach((n, i) => {
      paneles[n].hidden = n !== nombre;
      botonesPestana[i].setAttribute('aria-selected', String(n === nombre));
    });
    if (nombre === 'Herramientas') refrescarHerramientas();
    if (nombre === 'Modelos') refrescarModelos();
    if (nombre === 'Rendimiento') pintarRendimiento();
    if (nombre === 'Diagnóstico' && !paneles['Diagnóstico'].dataset.listo) diagnostico();
  }

  /** Qué modelo está en la GPU y dónde se chatea con él. */
  function pintarResumen() {
    const c = E.estado?.modelo_cargado;
    resumen.replaceChildren(
      h('span', { class: 'ia-estado' + (c ? ' ok' : ''), texto: c ? `Cargado: ${c.repo} (${corto(c.revision)})` : (E.estado ? 'No hay un modelo cargado.' : 'Consultando el servicio…') }),
      h('span', { class: 'aj-sub', texto: 'El chat está en el Editor: panel de agentes (Ctrl+I), pestaña IA LH.' }),
      h('button', { type: 'button', class: 'aj-boton', texto: 'Abrir el Editor',
        onclick: () => document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'editor' } })) }));
  }

  // ---- modelos ----
  const instalados = h('div', { class: 'ia-lista' });
  const sugeridos = h('div', { class: 'ia-lista' });
  const otroRepo = h('input', { class: 'aj-campo', type: 'text', placeholder: 'organización/modelo (por ejemplo Qwen/Qwen2.5-Coder-1.5B-Instruct)', 'aria-label': 'Repositorio de Hugging Face', spellcheck: 'false' });
  const otraRevision = h('input', { class: 'aj-campo ia-revision', type: 'text', placeholder: 'commit (opcional)', 'aria-label': 'Revisión', spellcheck: 'false' });
  const vram = h('p', { class: 'aj-sub' });
  const examen = h('div', { class: 'ia-examen', 'aria-live': 'polite' });
  const bExaminar = h('button', { type: 'button', class: 'aj-boton principal', texto: 'Examinar', onclick: () => examinar() });
  otroRepo.addEventListener('keydown', e => { if (e.key === 'Enter') examinar(); });
  paneles.Modelos.append(
    h('h2', { texto: 'En tu equipo' }), instalados,
    h('h2', { texto: 'Sugeridos' }), vram, sugeridos,
    h('h2', { texto: 'Otro modelo de Hugging Face' }),
    h('p', { class: 'aj-sub', texto: 'Cualquier repositorio público en Safetensors. «Examinar» baja solo su config.json y dice si IA LH lo puede correr y si entra en tu GPU, antes de bajar los pesos. Se bajan solo los pesos, la configuración, el tokenizador y la licencia, y cada archivo se verifica con el hash que publica Hugging Face.' }),
    h('div', { class: 'ia-otro' }, otroRepo, otraRevision, bExaminar), examen);

  /** VRAM local del dispositivo que usa el motor (la RTX 3070 o el primero que no es CPU). */
  function vramGpu() {
    const ds = E.estado?.vulkan?.dispositivos ?? [];
    const d = ds.find(x => x.rtx_3070) ?? ds.find(x => x.tipo !== 'cpu');
    return d ? Math.max(0, ...(d.heaps ?? []).filter(x => x.local).map(x => x.bytes)) : null;
  }

  /** Tokens de contexto que entran en la GPU con `pesos` bytes de pesos, según los requisitos que calcula el servicio. */
  function contextoQueEntra(r, pesos) {
    const v = vramGpu();
    if (v == null || r?.kv_por_token == null || r?.trabajo == null || pesos == null) return null;
    const libre = v - pesos - r.trabajo - r.margen;
    return libre <= 0 ? 0 : Math.min(r.contexto_max ?? Infinity, Math.floor(libre / r.kv_por_token));
  }

  /**
   * Qué decir de un modelo según sus requisitos: `{ usable, cuantizar, clase, texto }`. `cuantizado`: ya tiene pesos de 4 bits (los
   * `bytes_pesos` son esos). `cuantizar`: solo entra cuantizado a 4 bits y todavía no lo está (M9).
   */
  function veredicto(r, cuantizado = false) {
    if (!r) return { usable: true, clase: '', texto: '' };
    if (!r.soportado) return { usable: false, clase: 'aviso', texto: `No se puede usar: ${r.motivo}.` };
    const n = contextoQueEntra(r, r.bytes_pesos);
    if (n == null) return { usable: true, clase: '', texto: `${r.arquitectura}: no se sabe si entra en tu GPU.` };
    const hasta = k => `hasta ${numero(k, 0)} tokens de contexto${r.contexto_max && k < r.contexto_max ? ` (el modelo admite ${numero(r.contexto_max, 0)})` : ''}`;
    if (n >= r.contexto_minimo) return { usable: true, clase: 'ok', texto: `${cuantizado ? 'Con pesos de 4 bits, e' : 'E'}ntra en tu GPU con ${hasta(n)}.` };
    const nq = cuantizado ? null : contextoQueEntra(r, r.bytes_q4);
    if (nq != null && nq >= r.contexto_minimo) {
      return { usable: true, cuantizar: true, clase: 'aviso', texto: `Tal como viene no entra en tu GPU; cuantizado a 4 bits (${bytes(r.bytes_q4)}) entra con ${hasta(nq)}. IA LH lo cuantiza en tu equipo (unos minutos).` };
    }
    return { usable: false, clase: 'aviso', texto: `No entra en tu GPU${cuantizado ? '' : ', ni cuantizado a 4 bits'}: queda muy poco lugar para el contexto.` };
  }

  async function examinar() {
    const repo = otroRepo.value.trim(), revision = otraRevision.value.trim();
    if (!repo) return;
    bExaminar.disabled = true;
    examen.replaceChildren(h('span', { class: 'ia-estado', texto: `Consultando ${repo} en Hugging Face…` }));
    try {
      const x = await api('/api/ia/modelos/examinar', { params: { repo, ...(revision ? { revision } : {}) }, signal });
      const r = x.requisitos, v = veredicto(r);
      const ya = x.instalado || E.modelos.some(m => m.repo === x.repo && m.revision === x.revision);
      examen.replaceChildren(h('div', { class: 'ia-modelo' },
        h('div', { class: 'ia-modelo-datos' }, h('strong', { texto: x.repo }),
          h('span', { class: 'aj-sub', texto: `${corto(x.revision)} · ${r.arquitectura || 'arquitectura desconocida'} · ${bytes(r.bytes_pesos)} de pesos · ${x.archivos} archivos` }),
          h('span', { class: 'ia-estado ' + v.clase, texto: v.texto })),
        h('div', { class: 'ia-acciones' }, h('button', { type: 'button', class: 'aj-boton' + (v.usable && !ya ? ' principal' : ''),
          texto: ya ? 'Ya está' : 'Descargar', disabled: ya || !v.usable,
          title: v.usable ? `Baja ${bytes(x.bytes)}` : v.texto,
          onclick: () => { examen.replaceChildren(); descargar(x.repo, x.revision, v.cuantizar); } }))));
    } catch (e) {
      if (!signal.aborted) examen.replaceChildren(h('p', { class: 'error', texto: e.message }));
    } finally {
      bExaminar.disabled = false;
    }
  }

  function progresoDe(id) {
    const p = E.progreso.get(id);
    if (!p) return h('span', { class: 'ia-estado', texto: 'Preparando la descarga…' });
    if (p.verificando) return h('span', { class: 'ia-estado', texto: `Verificando ${p.verificando}…` });
    if (p.cuantizando) {
      const pct = (100 * p.cuantizando.hechos) / p.cuantizando.total;
      return h('div', { class: 'ia-progreso' }, h('progress', { max: 100, value: pct.toFixed(1) }),
        h('span', { texto: `Cuantizando a 4 bits: ${p.cuantizando.hechos} de ${p.cuantizando.total} tensores` }));
    }
    const pct = p.total ? (100 * p.hechos) / p.total : 0;
    return h('div', { class: 'ia-progreso' }, h('progress', { max: 100, value: pct.toFixed(1) }),
      h('span', { texto: `${bytes(p.hechos)} de ${bytes(p.total)} (${numero(pct, 0)} %)${p.velocidad ? ` · ${bytes(p.velocidad)}/s` : ''}` }));
  }

  function pintarModelos() {
    const g = vramGpu();
    vram.textContent = g == null ? 'No se detectó la VRAM de la GPU: revisá Diagnóstico.' : `Tu GPU tiene ${bytes(g)} de VRAM.`;
    instalados.replaceChildren(...E.modelos.map(m => {
      const acciones = [];
      let estado;
      if (m.descarga) {
        estado = progresoDe(m.descarga);
        acciones.push(h('button', { type: 'button', class: 'aj-boton', texto: 'Cancelar', onclick: () => cancelarTrabajo(m.descarga) }));
      } else if (m.cuantizacion) {
        estado = progresoDe(m.cuantizacion);
      } else if (m.cargado) {
        estado = h('span', { class: 'ia-estado ok', texto: 'Cargado en la GPU' });
        acciones.push(h('button', { type: 'button', class: 'aj-boton', texto: 'Soltar', onclick: () => soltar() }));
      } else if (m.completo) {
        const v = veredicto(m.requisitos, m.cuantizado);
        estado = h('span', { class: 'ia-estado ' + (E.cargando === m.repo + m.revision ? '' : v.clase),
          texto: E.cargando === m.repo + m.revision ? 'Cargando…' : (v.texto || 'Listo para usar') });
        if (v.cuantizar) {
          acciones.push(h('button', { type: 'button', class: 'aj-boton principal', texto: 'Cuantizar a 4 bits', onclick: () => cuantizar(m) }));
        } else {
          acciones.push(h('button', { type: 'button', class: 'aj-boton' + (v.usable ? ' principal' : ''), texto: 'Cargar', disabled: !!E.cargando || !v.usable,
            title: v.usable ? '' : v.texto, onclick: () => cargar(m) }));
        }
      } else {
        estado = h('span', { class: 'ia-estado aviso', texto: 'Descarga incompleta' });
        acciones.push(h('button', { type: 'button', class: 'aj-boton', texto: 'Reanudar', onclick: () => descargar(m.repo, m.revision) }));
      }
      if (!m.descarga && !m.cargado) acciones.push(h('button', { type: 'button', class: 'aj-boton peligro', texto: 'Borrar', onclick: () => borrar(m) }));
      return h('div', { class: 'ia-modelo' },
        h('div', { class: 'ia-modelo-datos' }, h('strong', { texto: m.repo }), h('span', { class: 'aj-sub', texto: `${corto(m.revision) || 'resolviendo la revisión'} · ${bytes(m.bytes)}` }), estado),
        h('div', { class: 'ia-acciones' }, acciones));
    }));
    if (!E.modelos.length) instalados.append(h('p', { class: 'aj-sub', texto: 'Todavía no bajaste ningún modelo. Elegí uno de los sugeridos o escribí otro.' }));
    sugeridos.replaceChildren(...E.catalogo.map(s => {
      const ya = E.modelos.find(m => m.repo === s.repo);
      const v = veredicto(s.requisitos);
      return h('div', { class: 'ia-modelo' },
        h('div', { class: 'ia-modelo-datos' }, h('strong', { texto: s.nombre }), h('span', { texto: s.descripcion }),
          h('span', { class: 'aj-sub', texto: `${s.repo} · ${bytes(s.bytes)} · Licencia: ${s.licencia}` }),
          v.texto ? h('span', { class: 'ia-estado ' + v.clase, texto: v.texto }) : null),
        h('div', { class: 'ia-acciones' }, h('button', { type: 'button', class: 'aj-boton' + (ya ? '' : ' principal'), texto: ya ? 'Ya está' : 'Descargar', disabled: !!ya || !v.usable, title: v.usable ? '' : v.texto, onclick: () => descargar(s.repo, s.revision ?? undefined, v.cuantizar) })));
    }));
  }

  async function refrescarModelos() {
    try {
      [E.modelos, E.catalogo] = await Promise.all([api('/api/ia/modelos', { signal }), E.catalogo.length ? E.catalogo : api('/api/ia/catalogo', { signal })]);
      for (const m of E.modelos) if (m.descarga) seguirDescarga(m.descarga);
      pintarModelos();
    } catch (e) {
      if (!signal.aborted) instalados.replaceChildren(h('p', { class: 'error', texto: 'No se pudo consultar el servicio: ' + e.message }));
    }
  }

  function seguirDescarga(id) {
    if (E.siguiendo.has(id)) return;
    E.siguiendo.add(id);
    let antes = null;
    seguir(id, e => {
      const p = E.progreso.get(id) ?? {};
      if (e.tipo === 'plan') Object.assign(p, { total: e.total, hechos: 0 });
      else if (e.tipo === 'avance') {
        const ahora = performance.now();
        if (antes && ahora > antes.t + 500) p.velocidad = ((e.hechos - antes.b) * 1000) / (ahora - antes.t);
        if (!antes || ahora > antes.t + 500) antes = { t: ahora, b: e.hechos };
        Object.assign(p, { total: e.total, hechos: e.hechos, verificando: null });
      } else if (e.tipo === 'verificando') p.verificando = e.archivo;
      else if (e.tipo === 'cuantizando') Object.assign(p, { verificando: null, cuantizando: { hechos: e.hechos, total: e.total } });
      else if (e.tipo === 'error') aviso('Falló la descarga', e.mensaje);
      E.progreso.set(id, p);
      pintarModelos();
    }, signal).catch(() => {}).finally(() => {
      E.siguiendo.delete(id);
      E.progreso.delete(id);
      if (!signal.aborted) refrescarModelos();
    });
  }

  /** `cuantizar`: cuantizar a 4 bits apenas termine de bajar (cuando solo entra así en la GPU). */
  async function descargar(repo, revision, cuantizar = false) {
    if (!repo) return;
    try {
      const { trabajo } = await api('/api/ia/modelos/descargar', { metodo: 'POST', signal, json: { repo, ...(revision ? { revision } : {}), ...(cuantizar ? { cuantizar } : {}) } });
      seguirDescarga(trabajo);
      otroRepo.value = '';
      otraRevision.value = '';
      await refrescarModelos();
    } catch (e) {
      if (!signal.aborted) aviso('No se pudo descargar', e.message);
    }
  }

  async function cuantizar(m) {
    try {
      const { trabajo } = await api('/api/ia/modelos/cuantizar', { metodo: 'POST', signal, json: { repo: m.repo, revision: m.revision } });
      seguirDescarga(trabajo);
      await refrescarModelos();
    } catch (e) {
      if (!signal.aborted) aviso('No se pudo cuantizar', e.message);
    }
  }

  async function cancelarTrabajo(id) {
    try { await api('/api/ia/trabajos/cancelar', { metodo: 'POST', json: { id }, signal }); } catch { /* ya terminó */ }
  }

  async function cargar(m) {
    E.cargando = m.repo + m.revision;
    pintarModelos();
    try {
      const r = await api('/api/ia/modelos/cargar', { metodo: 'POST', signal, json: { repo: m.repo, revision: m.revision } });
      E.vramModelo = r.vram;
      E.contextoUtil = r.contexto_util;
      E.tiempoCarga = r.milisegundos;
    } catch (e) {
      if (!signal.aborted) aviso('No se pudo cargar el modelo', e.message);
    } finally {
      E.cargando = null;
      if (!signal.aborted) { await refrescarEstado(); await refrescarModelos(); }
    }
  }

  async function soltar() {
    try { await api('/api/ia/modelos/soltar', { metodo: 'POST', json: {}, signal }); } catch (e) { aviso('No se pudo soltar el modelo', e.message); }
    E.vramModelo = null;
    E.contextoUtil = null;
    await refrescarEstado();
    await refrescarModelos();
  }

  async function borrar(m) {
    const r = await confirmar('Borrar el modelo', `${m.repo} (${bytes(m.bytes)}) se borra de este equipo. Para usarlo otra vez hay que volver a bajarlo.`, [{ texto: 'Cancelar', valor: null }, { texto: 'Borrar', valor: 'ok', peligro: true, principal: true }]);
    if (r !== 'ok') return;
    try { await api('/api/ia/modelos/borrar', { metodo: 'POST', json: { repo: m.repo, revision: m.revision }, signal }); } catch (e) { aviso('No se pudo borrar', e.message); }
    refrescarModelos();
  }

  // ---- rendimiento ----
  async function pintarRendimiento() {
    const p = paneles.Rendimiento;
    try {
      const m = await api('/api/ia/metricas', { signal });
      const u = m.ultima;
      const filas = [
        ['Modelo', m.modelo_cargado ? `${m.modelo_cargado.repo} (${corto(m.modelo_cargado.revision)})` : 'ninguno cargado'],
        ['VRAM del motor', E.vramModelo ? bytes(E.vramModelo) : '—'],
        ['Contexto que entra', E.contextoUtil ? `${numero(E.contextoUtil, 0)} tokens` : '—'],
        ['Carga del modelo', E.tiempoCarga ? `${numero(E.tiempoCarga / 1000)} s` : '—'],
        ['Última respuesta', u ? `${u.tokens} tokens (prompt de ${u.tokens_prompt})` : '—'],
        ['Velocidad', u ? `${numero(u.tokens_por_segundo)} tokens/s` : '—'],
        ['Primer token (TTFT)', u ? `${u.ttft_ms} ms` : '—'],
      ];
      p.replaceChildren(h('h2', { texto: 'Rendimiento' }), h('dl', { class: 'ia-metricas' }, filas.flatMap(([k, v]) => [h('dt', { texto: k }), h('dd', { texto: v })])));
    } catch (e) {
      if (!signal.aborted) p.replaceChildren(h('p', { class: 'error', texto: 'No se pudo consultar el servicio: ' + e.message }));
    }
  }

  // ---- diagnóstico ----
  async function diagnostico() {
    const p = paneles['Diagnóstico'];
    p.dataset.listo = '1';
    const estado = h('p', { role: 'status', texto: 'Consultando la GPU…' });
    const lista = h('ul');
    const actualizar = h('button', { type: 'button', class: 'aj-boton', texto: 'Actualizar diagnóstico', onclick: () => diagnostico() });
    p.replaceChildren(h('h2', { texto: 'Diagnóstico de GPU' }), estado, lista, actualizar);
    actualizar.disabled = true;
    await refrescarEstado();
    actualizar.disabled = false;
    const d = E.estado;
    if (!d) { estado.textContent = 'No se pudo consultar el servicio.'; return; }
    estado.textContent = d.mensaje;
    if (d.simulado) return;
    const items = (d.controladores_pci ?? []).map(({ direccion, controlador }) => h('li', { texto: `RTX 3070 (${direccion}) · Controlador del kernel: ${controlador ?? 'sin identificar'}` }));
    if (d.vulkan?.disponible) {
      items.push(...d.vulkan.dispositivos.map(x => h('li', { texto: `${x.nombre} (${x.tipo === 'cpu' ? 'CPU' : x.tipo}) · ${x.controlador || 'controlador sin identificar'} · Vulkan ${x.api}` })));
    } else {
      estado.textContent += ' ' + (d.vulkan?.error || '');
    }
    lista.replaceChildren(...items);
  }

  async function refrescarEstado() {
    try { E.estado = await api('/api/ia/estado', { signal }); } catch { E.estado = E.estado ?? null; }
    if (signal.aborted) return;
    pintarResumen();
    if (!paneles.Modelos.hidden) pintarModelos(); // «Entra en tu GPU» depende de la VRAM que trae el estado
  }

  pintarResumen();
  mostrar('Modelos');
  return refrescarEstado().then(() => ({
    abrirSeccion(nombre) {
      if (pestanas.includes(nombre)) mostrar(nombre);
    },
  }));
}
