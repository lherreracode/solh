// Diagnóstico: comprueba el hardware y el firmware de la PC donde corre SOLH (sobre todo desde un USB) y deja un informe para copiar.
// El servicio (solhd) hace todas las lecturas; aquí solo se muestra el informe, se copia y se maneja la prueba de persistencia.
import { api, ErrorApi } from './api.js';
import { h } from './dom.js';

const MARCAS = { ok: ['✔', 'correcto'], aviso: ['⚠', 'aviso'], falla: ['✘', 'falla'], info: ['•', ''] };

/** Copia texto al portapapeles: la API moderna si está, y si no un campo oculto (el navegador del kiosco permite ambas con un clic). */
export async function copiarTexto(texto) {
  try { await navigator.clipboard.writeText(texto); return true; } catch { /* sigue con el método antiguo */ }
  const campo = h('textarea', { 'aria-hidden': 'true', tabindex: '-1', style: 'position:fixed;left:-9999px;top:0;opacity:0' });
  campo.value = texto;
  document.body.append(campo);
  campo.select();
  let ok = false;
  try { ok = document.execCommand('copy'); } catch { ok = false; }
  campo.remove();
  return ok;
}

export async function montar(contenedor) {
  const D = { informe: null, ocupado: false };
  const estado = h('span', { class: 'dg-estado', role: 'status' });
  const bEjecutar = h('button', { type: 'button', class: 'aj-boton', title: 'Volver a comprobar todo', texto: 'Volver a ejecutar', onclick: () => ejecutar() });
  const bCopiar = h('button', { type: 'button', class: 'aj-boton dg-principal', title: 'Copiar el informe completo como texto', texto: 'Copiar informe', disabled: true, onclick: () => copiar() });
  const resumen = h('div', { class: 'dg-resumen', hidden: true });
  const cuerpo = h('div', { class: 'dg-cuerpo' });
  const persistencia = h('section', { class: 'dg-seccion dg-persistencia', 'aria-label': 'Prueba de persistencia' });
  const raiz = h('div', { class: 'dg' }, h('div', { class: 'dg-barra' }, bCopiar, bEjecutar, estado), resumen, h('div', { class: 'dg-scroll' }, cuerpo, persistencia));
  contenedor.replaceChildren(raiz);

  function pintarInforme() {
    const i = D.informe;
    resumen.hidden = !i;
    bCopiar.disabled = !i || D.ocupado;
    bEjecutar.disabled = D.ocupado;
    if (!i) return;
    const parte = (n, un, plural) => `${n} ${n === 1 ? un : plural}`;
    resumen.className = 'dg-resumen ' + (i.fallas ? 'falla' : i.avisos ? 'aviso' : 'correcto');
    resumen.textContent = `${parte(i.correctos, 'comprobación correcta', 'comprobaciones correctas')} · ${parte(i.avisos, 'aviso', 'avisos')} · ${parte(i.fallas, 'falla', 'fallas')}`
      + (i.ruta ? ` — informe guardado en ${i.ruta}` : '');
    cuerpo.replaceChildren(...i.secciones.map(s => h('section', { class: 'dg-seccion', 'aria-label': s.titulo },
      h('h3', { texto: s.titulo }),
      h('ul', {}, ...s.items.map(it => {
        const [marca, clase] = MARCAS[it.estado] ?? MARCAS.info;
        return h('li', { class: 'dg-item ' + clase }, h('span', { class: 'dg-marca', 'aria-hidden': 'true', texto: marca }), h('span', { class: 'dg-texto', texto: it.texto }),
          clase ? h('span', { class: 'dg-sr', texto: ` (${clase})` }) : null);
      })))));
  }

  async function ejecutar() {
    if (D.ocupado) return;
    D.ocupado = true; estado.textContent = 'Comprobando…'; pintarInforme();
    try {
      D.informe = await api('/api/diagnostico');
      estado.textContent = '';
    } catch (e) {
      D.informe = null; cuerpo.replaceChildren(h('p', { class: 'dg-error', role: 'alert', texto: e instanceof ErrorApi ? e.message : 'No se pudo ejecutar el diagnóstico.' }));
      estado.textContent = '';
    } finally { D.ocupado = false; pintarInforme(); }
  }

  async function copiar() {
    if (!D.informe) return;
    estado.textContent = (await copiarTexto(D.informe.texto)) ? 'Informe copiado: pégalo donde lo necesites.' : 'No se pudo copiar. El informe está guardado en un archivo de tu carpeta personal.';
    setTimeout(() => { if (estado.textContent.startsWith('Informe copiado')) estado.textContent = ''; }, 6000);
  }

  // ---- prueba de persistencia
  const paquete = h('input', { type: 'text', class: 'aj-campo dg-paquete', value: 'cowsay', 'aria-label': 'Paquete de prueba', spellcheck: 'false', autocomplete: 'off' });
  const salida = h('pre', { class: 'dg-salida', hidden: true, role: 'status' });
  async function persistir(accion, extra = {}) {
    try {
      const r = await api('/api/diagnostico/persistencia', { metodo: 'POST', json: { accion, paquete: paquete.value.trim(), ...extra } });
      salida.textContent = r.texto; salida.className = 'dg-salida ' + (r.ok ? 'correcto' : 'aviso');
    } catch (e) {
      salida.textContent = e.message; salida.className = 'dg-salida falla';
    }
    salida.hidden = false;
  }
  persistencia.replaceChildren(
    h('h3', { texto: 'Prueba de persistencia entre reinicios' }),
    h('p', { class: 'dg-ayuda', texto: 'Deja un archivo, un ajuste y un paquete para comprobar que sobreviven a varios reinicios (también apagando del todo). Después de «Iniciar», instala el paquete con administrador y reinicia; al volver, toca «Verificar».' }),
    h('div', { class: 'dg-fila' }, h('label', { class: 'dg-etiqueta' }, 'Paquete de prueba ', paquete),
      h('button', { type: 'button', class: 'aj-boton', title: 'Crea el archivo y el ajuste de prueba', texto: 'Iniciar prueba', onclick: () => persistir('iniciar') }),
      h('button', { type: 'button', class: 'aj-boton', title: 'Comienza de nuevo, descartando la prueba anterior', texto: 'Reiniciar prueba', onclick: () => persistir('iniciar', { reiniciar: true }) }),
      h('button', { type: 'button', class: 'aj-boton dg-principal', title: 'Comprueba que todo sigue y cuenta los reinicios', texto: 'Verificar', onclick: () => persistir('verificar') })),
    salida);

  ejecutar();
  return { mostrar() { raiz.querySelector('button:not([disabled])')?.focus({ preventScroll: true }); } };
}
