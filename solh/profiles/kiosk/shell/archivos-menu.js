// Menú contextual del gestor de archivos: qué acciones se ofrecen según la selección y dónde, y su teclado.
// Recibe `P`, el contexto del panel (estado, nodos y funciones de archivos.js), y lo usa siempre como `P.nombre` al momento de
// llamar: así ve los valores actuales aunque cambien.
import { api } from './api.js';
import { h } from './dom.js';
import { DESCOMPRIMIBLE, unir } from './archivos-tipos.js';

export function crearMenu(P) {
  function abrirMenu(x, y, solo = null) {
    const todos = P.seleccion();
    const [uno, otro] = todos;
    const primera = uno ? unir(P.S.ruta, uno.nombre) : P.S.ruta;
    const basura = P.enPapelera();
    const items = solo ?? (P.remoto ? [
      ['Abrir', () => P.abrir(P.S.visibles.indexOf(uno)), uno?.tipo === 'carpeta' && !otro],
      ['Abrir en el Editor', () => P.abrir(P.S.visibles.indexOf(uno)), uno?.tipo === 'archivo' && !otro],
      ['Nueva carpeta…', () => P.crear('carpeta'), !!P.S.ruta && !P.S.cargando],
      ['Pegar archivos aquí', P.pegar, !!P.portapapeles.datos && !P.S.cargando],
      ['Renombrar…', P.renombrar, !!uno && !otro && !P.S.cargando],
      ['Eliminar del servidor…', () => P.borrarRemoto(...P.seleccion()), !!uno && !P.S.cargando],
      ['Actualizar', P.refrescar, true],
    ] : basura ? [
      ['Restaurar', P.restaurar, !!uno && P.S.ruta === P.rutaPapelera()],
      ['Enviar a la papelera…', () => P.descartar('papelera'), !!uno],
      ['Eliminar para siempre…', () => P.descartar('eliminar'), !!uno && P.S.ruta === P.rutaPapelera()],
      ['Vaciar papelera…', P.vaciar, true],
    ] : [
      ['Abrir', () => P.abrir(P.S.visibles.indexOf(uno)), !!uno && !otro],
      ['Abrir carpeta como proyecto', () => P.abrirEditor(primera, true), (!uno || uno.tipo === 'carpeta') && !otro],
      ['Nueva carpeta…', () => P.crear('carpeta'), true],
      ['Nuevo archivo…', () => P.crear('archivo'), true],
      ['Renombrar…', P.renombrar, !!uno && !otro],
      ['Copiar', () => P.guardarSeleccion(false), !!uno],
      ['Cortar', () => P.guardarSeleccion(true), !!uno],
      ['Pegar…', P.pegar, !!P.portapapeles.datos],
      ['Enviar a la papelera…', () => P.descartar('papelera'), !!uno],
      ['Eliminar para siempre…', () => P.descartar('eliminar'), !!uno],
      ['Comprimir…', () => P.comprimir(), !!uno],
      ['Descomprimir aquí', () => P.descomprimirAqui(primera), !!uno && !otro && uno.tipo === 'archivo' && DESCOMPRIMIBLE.test(uno.nombre)],
    ]);
    if (!solo && !P.remoto) items.push(
      ['Abrir en el Editor', () => P.abrirEditor(primera), uno?.tipo === 'archivo' && !otro && !basura],
      ['Propiedades…', P.propiedades, !!uno && !otro],
      ['Abrir con el programa del sistema', () => P.ejecutar(() => P.post('/api/archivos/abrir-externo', { ruta: primera })),
        uno?.tipo === 'archivo' && !otro && /\.(png|jpe?g|webp|gif|pdf|txt|odt|ods|odp|docx|xlsx|pptx)$/i.test(uno.nombre)],
      ['Ver como texto', () => P.vistaDatos(primera, uno.nombre, 'texto'), uno?.tipo === 'archivo' && !otro],
      ['Ver en hexadecimal', () => P.vistaDatos(primera, uno.nombre, 'hex'), uno?.tipo === 'archivo' && !otro],
      ['Abrir en la terminal', () => document.dispatchEvent(new CustomEvent('solh:abrir-terminal', { detail: { dir: uno?.tipo === 'carpeta' ? primera : P.S.ruta } })),
        (!uno || uno.tipo === 'carpeta') && !otro && !basura && !!(uno ? primera : P.S.ruta)],
      ['Anclar a Lugares', () => P.anclar(primera), (!uno || uno.tipo === 'carpeta') && !otro],
      ['Buscar por nombre…', () => P.buscarArchivos(), true],
      ['Calcular tamaños…', () => P.explorarTamanos(), true],
      ['Vista compacta', () => P.cambiarVista('compacta'), P.S.vista !== 'compacta'],
      ['Dividir pantalla (F3)', () => P.control.ciclar(P.indice, P.S.ruta), true],
    );
    P.menu.replaceChildren(...items.filter(([, , activo]) => activo).map(([texto, accion]) =>
      h('button', { type: 'button', role: 'menuitem', texto, onclick: () => { P.menu.hidden = true; P.lista.focus(); accion(); } })));
    const marco = P.contenedor.closest('.fm-marco').getBoundingClientRect();
    const margen = 5;
    const izquierda = Math.max(0, marco.left) + margen;
    const derecha = Math.min(window.innerWidth, marco.right) - margen;
    const arriba = Math.max(0, marco.top) + margen;
    const abajo = Math.min(window.innerHeight, marco.bottom) - margen;
    P.menu.style.maxHeight = Math.min(420, abajo - arriba) + 'px';
    P.menu.hidden = false;
    const alto = P.menu.offsetHeight;
    const top = y + alto <= abajo ? y : y - alto;
    P.menu.style.left = Math.max(izquierda, Math.min(x, derecha - P.menu.offsetWidth)) + 'px';
    P.menu.style.top = Math.max(arriba, Math.min(top, abajo - alto)) + 'px';
    P.menu.firstElementChild?.focus();
  }

  P.lista.addEventListener('contextmenu', e => {
    e.preventDefault();
    const fila = e.target.closest('[data-i]');
    if (fila && !P.S.sel.has(Number(fila.dataset.i))) P.seleccionar(Number(fila.dataset.i));
    if (!fila) { P.S.sel.clear(); P.S.activa = -1; P.marcarSeleccion(); }
    abrirMenu(e.clientX, e.clientY);
  });
  // Clic derecho sobre «Papelera» en Lugares: vaciarla.
  P.lugares.addEventListener('contextmenu', e => {
    if (!e.target.closest('[data-lugar="papelera"]')) return;
    e.preventDefault();
    abrirMenu(e.clientX, e.clientY, [['Vaciar papelera…', P.vaciar, true]]);
  });
  P.menu.addEventListener('keydown', e => {
    if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); e.stopPropagation(); P.menu.hidden = true; P.lista.focus(); }
    else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      const botones = [...P.menu.querySelectorAll('button:not(:disabled)')];
      const i = botones.indexOf(document.activeElement) + (e.key === 'ArrowUp' ? -1 : 1);
      e.preventDefault();
      botones[(i + botones.length) % botones.length]?.focus();
    }
  });
  document.addEventListener('pointerdown', e => { if (!P.menu.hidden && !P.menu.contains(e.target) && !P.bMenu.contains(e.target)) P.menu.hidden = true; }, { signal: P.signal });
  return { abrirMenu };
}
