/** Pantalla de inicio del Editor: abrir o crear un proyecto, los recientes y accesos a otras aplicaciones de SOLH. */
import { h, ico } from '../../../dom.js';
import { base } from './busqueda.js';
import { abrirPaleta } from './paleta.js';

export function crearInicio({ E, abrirArchivoDialogo, abrirCarpetaDialogo, abrirProyecto, comandos, crearNuevo, inicio, lateral, leerJSON, modal, raiz }) {
  /** Inicio del Editor (como el de codelh): abrir o crear un proyecto, los recientes y accesos a otras aplicaciones de SOLH.
   *  Sin proyecto abierto se ocultan el explorador local y la barra de estado. */
  function pintarInicio() {
    const sinNada = !E.proyecto && !E.activa;
    raiz.classList.toggle('ed-sin-proyecto', sinNada);
    lateral.hidden = !E.panelLateral || (sinNada && E.lateral !== 'ftp');
    if (E.activa) return;
    // Con un proyecto abierto (por omisión ~/Proyectos) no hay pantalla de inicio: queda el explorador y el área de edición vacía hasta abrir un archivo.
    if (E.proyecto) { inicio.replaceChildren(); inicio.hidden = true; return; }
    inicio.hidden = false;
    const rec = leerJSON('editor.recientes', []);
    const abrirApp = id => document.dispatchEvent(new CustomEvent('solh:abrir-web', { detail: id }));
    const flecha = () => h('span', { class: 'ed-ini-flecha', 'aria-hidden': 'true', texto: '↗' });
    const herramientas = [
      ['Archivos', 'Carpetas y documentos', 'files', () => abrirApp('archivos')],
      ['Navegador', 'Web y aplicaciones', 'browser', () => abrirApp('navegador')],
      ['Terminal', 'Tu sesión de comandos', 'terminal', () => abrirApp('terminal')],
      ['Docker', 'Contenedores y servicios', 'docker', () => abrirApp('docker')],
    ];
    inicio.replaceChildren(h('section', { class: 'ed-ini', 'aria-label': 'Inicio del Editor' },
      h('div', { class: 'ed-ini-marca' }, h('span', { class: 'ed-ini-simbolo' }, ico('codigo-llaves')), 'Tu entorno de desarrollo'),
      h('h1', { texto: 'Todo listo para crear.' }),
      h('p', { class: 'ed-ini-desc', texto: E.proyecto ? `Proyecto «${base(E.proyecto) || '/'}» abierto: elige un archivo en el explorador o abre una herramienta.` : 'Continúa un proyecto o abre una herramienta para empezar.' }),
      h('div', { class: 'ed-ini-acciones' },
        h('button', { type: 'button', class: 'ed-ini-principal', onclick: abrirCarpetaDialogo }, ico('carpeta'), 'Abrir proyecto'),
        h('button', { type: 'button', class: 'ed-ini-secundario', title: 'Crea una carpeta nueva y la abre como proyecto (para un archivo suelto, usa «Nuevo archivo»)', onclick: () => crearNuevo('carpeta') }, ico('carpeta-mas'), 'Crear proyecto'),
        h('button', { type: 'button', class: 'ed-ini-secundario', title: 'Crea un archivo nuevo y lo abre en el Editor', onclick: () => crearNuevo('archivo') }, ico('archivo-mas'), 'Nuevo archivo'),
        h('button', { type: 'button', class: 'ed-ini-secundario', title: 'Ctrl+Mayús+P', onclick: () => abrirPaleta({ h, modal, raiz, comandos: comandos() }) }, ico('buscar'), 'Buscar comandos'),
        h('button', { type: 'button', class: 'ed-ini-secundario', title: 'Abrir un archivo suelto', onclick: abrirArchivoDialogo }, ico('archivo'), 'Abrir archivo')),
      h('div', { class: 'ed-ini-secciones' },
        h('section', { 'aria-label': 'Proyectos recientes' },
          h('div', { class: 'ed-ini-titulo' }, h('h2', { texto: 'Proyectos recientes' }), h('span', { texto: rec.length ? `${rec.length} disponible${rec.length === 1 ? '' : 's'}` : 'Tu próximo proyecto empieza aquí' })),
          rec.length ? h('div', { class: 'ed-ini-lista' }, ...rec.map(r => h('button', { type: 'button', class: 'ed-ini-proyecto' + (r === E.proyecto ? ' actual' : ''), title: r, onclick: () => abrirProyecto(r) },
            h('span', { class: 'ed-ini-proy-ico' }, ico('carpeta')), h('span', { class: 'ed-ini-proy-texto' }, h('strong', { texto: base(r) || '/' }), h('span', { texto: r })), flecha())))
            : h('div', { class: 'ed-ini-vacio' }, ico('carpeta'), h('p', { texto: 'Los proyectos que abras aparecerán aquí.' }), h('button', { type: 'button', onclick: abrirCarpetaDialogo }, 'Elegir una carpeta ', flecha()))),
        h('section', { 'aria-label': 'Herramientas' },
          h('div', { class: 'ed-ini-titulo' }, h('h2', { texto: 'Herramientas' }), h('span', { texto: 'Sin abrir un proyecto' })),
          h('div', { class: 'ed-ini-lista' }, ...herramientas.map(([nombre, detalle, icono, accion]) => h('button', { type: 'button', class: 'ed-ini-herramienta', onclick: accion },
            h('span', { class: 'ed-ini-herr-ico' }, ico(icono)), h('span', { class: 'ed-ini-herr-texto' }, h('strong', { texto: nombre }), h('small', { texto: detalle })), flecha())))))));
  }
  return { pintar: pintarInicio };
}
