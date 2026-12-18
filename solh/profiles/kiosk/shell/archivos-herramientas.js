// Herramientas del gestor de archivos: explorar qué ocupa espacio y buscar archivos.
// Recibe `P`, el contexto del panel (estado, nodos y funciones de archivos.js), y lo usa siempre como `P.nombre` al momento de
// llamar: así ve los valores actuales aunque cambien.
import { h, ico, bytes } from './dom.js';
import { unir } from './archivos-tipos.js';

export function crearHerramientas(P) {
  async function explorarTamanos() {
    if (P.soloLocal()) return;
    let ruta = P.S.ruta;
    while (ruta) {
      const r = await P.trabajo('Calculando tamaños', { accion: 'tamanos', ruta }, false);
      if (!r) return;
      let elegido = r.filas[0];
      const lista = h('div', { class: 'fm-resultados', role: 'radiogroup', 'aria-label': 'Contenido por tamaño' },
        r.filas.map((f, i) => h('label', { class: 'fm-resultado fm-tamano' },
          h('input', { type: 'radio', name: 'tamano-elegido', checked: i === 0, onchange: () => { elegido = f; } }),
          ico(f.carpeta ? 'carpeta' : 'archivo'), h('span', { texto: f.ruta.split('/').pop(), title: f.ruta }), h('small', { texto: bytes(f.bytes) }))));
      const papelera = P.rutaPapelera();
      const dentro = papelera && (ruta === papelera || ruta.startsWith(papelera + '/'));
      const botones = [{ texto: 'Cerrar', valor: null, iconoSolo: 'cerrar' }];
      if (ruta !== '/') botones.push({ texto: 'Subir', valor: 'subir', iconoSolo: 'subir' });
      botones.push({ texto: 'Ver esta carpeta en Archivos', valor: 'ubicar', iconoSolo: 'carpeta' });
      if (elegido) {
        if (!dentro) botones.push({ texto: 'Enviar a la papelera…', valor: 'papelera', iconoSolo: 'papelera' });
        if (!dentro || ruta === papelera) botones.push({ texto: 'Eliminar definitivamente…', valor: 'borrar', iconoSolo: 'papelera-definitiva', peligro: true });
        botones.push({ texto: 'Abrir', valor: 'abrir', iconoSolo: 'adelante', principal: true });
      }
      const accion = await P.dialogos.modal({ titulo: 'Tamaño del contenido', clase: 'fm-dialogo-tamanos', ancho: 820, botones,
        cuerpoNodo: h('div', { class: 'fm-explorar-tamanos' }, h('strong', { texto: ruta }),
          r.parcial ? h('p', { texto: 'Resultados parciales.' }) : null,
          elegido ? lista : h('p', { texto: 'Carpeta vacía.' })) });
      if (!accion) return;
      if (accion === 'subir') { ruta = ruta.slice(0, ruta.lastIndexOf('/')) || '/'; continue; }
      if (accion === 'ubicar') { await P.ir(ruta); return; }
      if (accion === 'abrir') {
        if (elegido.carpeta) { ruta = elegido.ruta; continue; }
        if (await P.ir(ruta)) {
          const entrada = P.S.entradas.find(e => unir(ruta, e.nombre) === elegido.ruta);
          if (entrada) await P.verArchivo(entrada, elegido.ruta);
        }
        return;
      }
      const permanente = accion === 'borrar';
      const titulo = permanente ? 'Eliminar definitivamente' : 'Enviar a la papelera';
      if (await P.confirmar(titulo, permanente ? `Se eliminará «${elegido.ruta}». Esta acción no se puede deshacer.` : elegido.ruta, permanente ? 'Eliminar' : 'Enviar')) {
        const resultado = await P.trabajo(titulo, { accion: permanente && dentro ? 'eliminar' : accion, rutas: [elegido.ruta] });
        if (!resultado && P.S.error) await P.dialogos.aviso(titulo, P.S.error);
      }
    }
  }

  async function buscarArchivos(sistema = false) {
    if (P.soloLocal()) return;
    const ruta = sistema ? '/' : P.S.ruta;
    const consulta = await P.dialogos.pedirTexto(sistema ? 'Buscar en el sistema' : 'Buscar en la carpeta y sus subcarpetas',
      'Parte del nombre', sistema ? '' : P.S.filtro, 'Buscar');
    if (!ruta || !consulta?.trim()) return;
    const r = await P.trabajo('Buscando archivos',
      { accion: 'buscar', ruta, consulta: consulta.trim() }, false);
    if (!r) return;
    const resultados = h('div', { class: 'fm-resultados' },
      r.parcial ? h('p', { class: 'aviso-texto', texto: 'Resultados parciales.' }) : null,
      r.filas.length ? r.filas.map(f => h('button', { type: 'button', class: 'fm-resultado', title: f.ruta, onclick: async () => {
        const cerrar = resultados.closest('.ed-modal')?.querySelector('.ed-modal-botones button');
        cerrar?.click();
        if (f.carpeta) await P.ir(f.ruta);
        else await mostrarArchivoEnLista(f.ruta);
      } }, ico(f.carpeta ? 'carpeta' : 'archivo'), h('span', { texto: f.ruta }), h('small', { texto: bytes(f.bytes) }))) : h('p', { texto: 'Sin resultados.' }));
    await P.dialogos.modal({ titulo: sistema ? 'Resultados en el sistema' : 'Resultados de la búsqueda', cuerpoNodo: resultados, ancho: 760,
      botones: [{ texto: 'Cerrar', valor: null }] });
  }

  async function mostrarArchivoEnLista(ruta) {
    const corte = ruta.lastIndexOf('/');
    if (!await P.ir(ruta.slice(0, corte) || '/')) return;
    const i = P.S.visibles.findIndex(e => e.nombre === ruta.slice(corte + 1));
    if (i >= 0) P.seleccionar(i);
  }
  return { explorarTamanos, buscarArchivos, mostrarArchivoEnLista };
}
