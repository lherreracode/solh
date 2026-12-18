/** Vista de Markdown y de HTML, y resolución de enlaces locales.
 *  Tres modos por pestaña: el código solo, el código con la vista previa al lado (Ctrl+Mayús+V) o «Ver con formato» (Markdown) /
 *  «Ver como página» (HTML), que muestra solo el documento ocupando todo el espacio. Una barra sobre el documento dice
 *  «archivo · Markdown» o «archivo · HTML» y permite cambiar de modo.
 *  El HTML se muestra en un marco aislado (sandbox vacío: sin scripts, sin formularios y con un origen propio, así la página no llega al
 *  shell ni a su token). Se ve el HTML y sus <style>; lo que cargue de otros archivos o de la red no, porque el marco hereda la política
 *  de contenido del shell. */
export function crearVistaPrevia({ E, h, previa, docCuerpo, barraMd, vista, renderizarMarkdown, esMarkdown, esHtml, relativa, rutaRelativa, abrirArchivo, decir, pintarEstado }) {
  let temporizador = null, marco = null;
  const programarPrevia = () => { clearTimeout(temporizador); temporizador = setTimeout(pintarPrevia, 250); };
  const conVista = t => esMarkdown(t) || esHtml(t);
  const modoDe = t => (conVista(t) ? t.modoMd ?? (E.vistaMd ? 'lado' : 'codigo') : 'codigo');
  function pintarPrevia() {
    const t = E.activa; if (modoDe(t) === 'codigo') return;
    const texto = vista.state.doc.toString();
    if (esHtml(t)) {
      if (!marco || marco.parentNode !== previa) {
        marco = h('iframe', { class: 'ed-previa-pagina', sandbox: '', referrerpolicy: 'no-referrer', title: `Página: ${t.nombre}` });
        previa.replaceChildren(marco);
      }
      marco.title = `Página: ${t.nombre}`;
      if (marco.srcdoc !== texto) marco.srcdoc = texto;
      return;
    }
    marco = null;
    const arriba = previa.scrollTop;
    previa.innerHTML = renderizarMarkdown(texto, t.ruta);
    previa.scrollTop = arriba;
  }
  /** Ajusta la barra, el código y la vista previa al modo de la pestaña activa. */
  function aplicarModo() {
    const t = E.activa, md = esMarkdown(t), html = esHtml(t), modo = modoDe(t);
    previa.hidden = modo === 'codigo';
    previa.classList.toggle('md', !html);
    previa.classList.toggle('html', html);
    docCuerpo.classList.toggle('con-previa', modo === 'lado');
    docCuerpo.classList.toggle('solo-previa', modo === 'formato');
    barraMd.hidden = !md && !html;
    if (md || html) {
      const formato = modo === 'formato';
      const [tipo, ver, verTitulo] = html ? ['HTML', 'Ver como página', 'Ver la página como en un navegador'] : ['Markdown', 'Ver con formato', 'Ver solo el documento con formato'];
      barraMd.replaceChildren(
        h('span', { class: 'ed-barra-md-nombre', texto: `${t.nombre} · ${tipo}` }),
        h('span', { class: 'ed-barra-md-botones' },
          h('button', { type: 'button', class: 'aj-boton' + (modo === 'lado' ? ' activo' : ''), 'aria-pressed': String(modo === 'lado'), title: 'Código y vista previa lado a lado (Ctrl+Mayús+V)', texto: 'Al lado', onclick: () => cambiarModo(modo === 'lado' ? 'codigo' : 'lado') }),
          h('button', { type: 'button', class: 'aj-boton' + (formato ? ' activo' : ''), 'aria-pressed': String(formato), title: formato ? 'Volver al código' : verTitulo, texto: formato ? 'Volver a editar' : ver, onclick: () => cambiarModo(formato ? 'codigo' : 'formato') })));
    }
    if (modo !== 'codigo') pintarPrevia();
    vista.requestMeasure();
  }
  function cambiarModo(modo) {
    const t = E.activa;
    if (!conVista(t)) { decir('La vista previa es para archivos Markdown (.md) y HTML (.html).'); return; }
    t.modoMd = modo;
    E.vistaMd = modo === 'lado'; // lo que se recuerda para los demás Markdown y HTML: tener la vista previa al lado
    aplicarModo(); pintarEstado();
    if (modo === 'formato') previa.focus(); else vista.focus();
  }
  const alternarVistaPrevia = () => cambiarModo(modoDe(E.activa) === 'lado' ? 'codigo' : 'lado');
  const alternarFormato = () => cambiarModo(modoDe(E.activa) === 'formato' ? 'codigo' : 'formato');
  function seguirEnlace(e) {
    const a = e.target.closest('a[data-href]'); if (!a) return;
    e.preventDefault();
    const href = a.dataset.href;
    if (href.startsWith('#')) return;
    if (relativa(href)) abrirArchivo(rutaRelativa(href, E.activa.ruta)); else decir(`Enlace externo (no se abre desde el editor): ${href}`);
  }
  previa.tabIndex = -1;
  previa.addEventListener('click', seguirEnlace);
  function cerrar() {
    clearTimeout(temporizador);
    temporizador = null;
    marco = null;
    previa.removeEventListener('click', seguirEnlace);
  }
  return { programarPrevia, pintarPrevia, alternarVistaPrevia, alternarFormato, aplicarModo, modoDe, cerrar };
}
