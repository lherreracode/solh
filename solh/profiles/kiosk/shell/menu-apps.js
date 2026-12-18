// El menú de SOLH: las aplicaciones en cuadrícula (por páginas) o en lista, con búsqueda y orden propio arrastrando. Aquí no se sabe nada de ventanas:
// main.js dice cómo abrir cada una. Se arma de nuevo cada vez que se abre.
import { iconoApp } from './dock.js';

/**
 * `buscarApp(id)` da la aplicación; `extras` son los ids que salen en el menú sin poder fijarse; `fijable(id)` dice si puede ir al dock;
 * `alAbrirMenu()` se llama cada vez que se abre.
 */
export function crearMenuApps({ nodo, h, ico, almacen, dock, buscarApp, fijable, extras, juegos, abrir, abrirNueva = abrir, menuContextual, alAbrirMenu }) {
  let vistaLista = false;
  let repintar;
  nodo.addEventListener('beforetoggle', e => {
    if (e.newState !== 'open') return;
    alAbrirMenu();
    const normalizar = texto => texto.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().trim();
    const ordenMenu = [...new Set(almacen.leer('menu.orden', dock.orden.join(',')).split(',').filter(Boolean))];
    let pagina = 0;
    let arrastrada = null;
    let destinoMarcado = null;
    const resultados = h('div', { class: 'menu-apps' });
    const paginas = h('div', { class: 'menu-paginas' });
    const buscar = h('input', { type: 'search', placeholder: 'Buscar aplicaciones', 'aria-label': 'Buscar aplicaciones', autofocus: true,
      oninput: () => { pagina = 0; pintar(); },
      onkeydown: e => { if (e.key === 'Enter') { e.preventDefault(); resultados.querySelector('button')?.click(); } } });
    const modos = [false, true].map(lista => {
      const titulo = lista ? 'Vista de lista' : 'Vista de cuadrícula';
      return h('button', { type: 'button', title: titulo, 'aria-label': titulo, onclick: () => { vistaLista = lista; pagina = 0; pintar(); } },
        ico(lista ? 'lista' : 'cuadricula'));
    });
    function aplicacionesOrdenadas() {
      return [...new Set([...ordenMenu, ...dock.orden, ...extras])].map(buscarApp).filter(Boolean);
    }
    function marcarDestino(boton) {
      destinoMarcado?.classList.remove('destino-arrastre');
      destinoMarcado = boton;
      destinoMarcado?.classList.add('destino-arrastre');
    }
    function terminarArrastre() {
      arrastrada = null;
      marcarDestino(null);
    }
    function moverAplicacion(destino, paginaDestino = pagina) {
      const ids = aplicacionesOrdenadas().map(app => app.id);
      ids.splice(ids.indexOf(arrastrada), 1);
      ids.splice(destino, 0, arrastrada);
      ordenMenu.splice(0, ordenMenu.length, ...ids);
      almacen.guardar('menu.orden', ids.join(','));
      terminarArrastre();
      pagina = paginaDestino;
      pintar();
    }
    function recibirArrastre(destino, paginaDestino) {
      return {
        ondragover: e => {
          if (!arrastrada || e.currentTarget.dataset.id === arrastrada) return;
          e.preventDefault();
          e.dataTransfer.dropEffect = 'move';
          marcarDestino(e.currentTarget);
        },
        ondragleave: e => {
          if (destinoMarcado === e.currentTarget && !e.currentTarget.contains(e.relatedTarget)) marcarDestino(null);
        },
        ondrop: e => {
          if (!arrastrada || e.currentTarget.dataset.id === arrastrada) return;
          e.preventDefault();
          moverAplicacion(destino, paginaDestino);
        },
      };
    }
    function pintar() {
      terminarArrastre();
      const aplicaciones = aplicacionesOrdenadas();
      const consulta = normalizar(buscar.value);
      const coincidencias = aplicaciones.filter(app => normalizar(app.nombre + (juegos.includes(app.id) ? ' juegos' : '')).includes(consulta));
      const cantidad = vistaLista ? 1 : Math.ceil(coincidencias.length / 15);
      pagina = Math.min(pagina, Math.max(0, cantidad - 1));
      const visibles = vistaLista ? coincidencias : coincidencias.slice(pagina * 15, (pagina + 1) * 15);
      modos.forEach((b, i) => b.setAttribute('aria-pressed', String(Boolean(i) === vistaLista)));
      resultados.classList.toggle('en-lista', vistaLista);
      resultados.replaceChildren(...visibles.map((app, i) => h('button', {
        type: 'button', 'data-id': app.id, draggable: String(!consulta),
        ...recibirArrastre(vistaLista ? i : pagina * 15 + i),
        ondragstart: e => {
          arrastrada = app.id;
          e.dataTransfer.setData('application/x-solh-app', app.id);
          e.dataTransfer.effectAllowed = 'move';
        },
        ondragend: terminarArrastre,
        oncontextmenu: e => {
          if (!fijable(app.id)) return; // juegos y Ajustes no van al dock
          e.preventDefault();
          const fijada = dock.fijada(app.id);
          menuContextual(e.clientX, e.clientY, [
            ['Abrir', () => { nodo.hidePopover(); if (app.abrir) app.abrir(); else abrirNueva(app); }],
            [fijada ? 'Liberar del dock' : 'Agregar al dock', () => dock.alternarFijo(app.id, !fijada)],
          ], nodo);
        },
        onclick: () => {
          nodo.hidePopover();
          if (app.abrir) app.abrir();
          else abrir(app);
        },
      }, h('span', { class: 'menu-icono', 'data-tono': app.tono, style: app.estilo }, iconoApp(app, { h, ico }), app.aviso ? h('span', { class: 'aviso-punto', 'aria-hidden': 'true' }) : null), app.nombre)));
      if (!visibles.length) resultados.append(h('p', { role: 'status', texto: 'Sin coincidencias.' }));
      paginas.replaceChildren();
      for (let i = 0; cantidad > 1 && i < cantidad; i++) {
        paginas.append(h('button', { type: 'button', 'aria-label': 'Página ' + (i + 1), 'aria-current': String(i === pagina),
          ...(i === pagina ? {} : recibirArrastre(i * 15, i)),
          onclick: () => { pagina = i; pintar(); paginas.children[i].focus(); } }));
      }
      resultados.scrollTop = 0;
    }
    repintar = pintar;
    nodo.replaceChildren(h('div', { class: 'menu-busqueda' }, ...modos, buscar), resultados, paginas);
    pintar();
  });
  return {
    /** Vuelve a dibujar las aplicaciones si el menú está a la vista (se instaló o se quitó una). */
    repintar() { if (nodo.matches(':popover-open')) repintar(); },
  };
}
