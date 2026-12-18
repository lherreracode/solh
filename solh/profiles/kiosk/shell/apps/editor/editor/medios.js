/** Presentación de archivos que el editor no abre como texto. */
export function crearRenderMedios({ medios, h, ico, urlVer }) {
  return function pintarMedios(tab) {
    const url = urlVer(tab.ruta);
    let nodo;
    if (tab.tipo === 'imagen') nodo = h('img', { class: 'ed-img', src: url, alt: tab.nombre });
    else if (tab.tipo === 'audio') nodo = h('div', { class: 'ed-audio' }, ico('musica', 't-musica'), h('p', { texto: tab.nombre }), h('audio', { controls: true, src: url, preload: 'metadata' }));
    else if (tab.tipo === 'video') nodo = h('video', { class: 'ed-video', controls: true, src: url, preload: 'metadata' });
    else nodo = h('div', { class: 'ed-info' }, ico('archivo'), h('h3', { texto: tab.nombre }), h('p', { texto: tab.mensaje || 'No se puede mostrar este archivo.' }));
    medios.replaceChildren(nodo);
  };
}
