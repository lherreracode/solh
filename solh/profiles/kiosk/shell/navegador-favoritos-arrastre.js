// Arrastrar y soltar en la lista de favoritos: cambiar el orden, meter en una carpeta o sacar de ella. Las carpetas también se ordenan.
const TIPO = 'application/x-solh-browser-favorite';
const MARCAS = ['nv-insertar-antes', 'nv-insertar-despues', 'nv-soltar-dentro'];

export function conectarArrastreFavoritos(panel, { favoritos, alSoltar }) {
  let origen = null; // { url, carpeta } de un favorito, o { nombre } de una carpeta

  const limpiar = () => { for (const marca of MARCAS) for (const n of panel.querySelectorAll('.' + marca)) n.classList.remove(marca); };
  const terminar = () => {
    origen = null;
    limpiar();
    panel.classList.remove('nv-sacando');
    for (const n of panel.querySelectorAll('.nv-arrastrando')) n.classList.remove('nv-arrastrando');
  };
  const mitadInferior = (nodo, y) => { const r = nodo.getBoundingClientRect(); return y >= r.top + r.height / 2; };

  // Qué pasaría al soltar en este punto: el nodo a marcar, su marca y el cambio.
  function destino(e) {
    const carpeta = e.target.closest('.nv-carpeta-fav');
    if (origen.nombre !== undefined) {
      if (!carpeta || carpeta.dataset.carpeta === origen.nombre) return null;
      const despues = mitadInferior(carpeta, e.clientY);
      return { nodo: carpeta, marca: despues ? MARCAS[1] : MARCAS[0], aplicar: () => favoritos.moverCarpeta(origen.nombre, carpeta.dataset.carpeta, despues) };
    }
    const { url } = origen;
    const fila = e.target.closest('.nv-fila-favorito');
    if (fila) {
      if (fila.dataset.url === url) return null;
      const despues = mitadInferior(fila, e.clientY);
      return { nodo: fila, marca: despues ? MARCAS[1] : MARCAS[0], aplicar: () => favoritos.mover(url, fila.dataset.carpeta, fila.dataset.url, despues) };
    }
    // Sobre la carpeta entra en ella; en cualquier otro lugar de la lista queda suelto, al final.
    const nombre = carpeta?.dataset.carpeta ?? '';
    return { nodo: carpeta ?? panel.querySelector('.nv-soltar-fuera'), marca: MARCAS[2], aplicar: () => favoritos.mover(url, nombre) };
  }

  panel.addEventListener('dragstart', e => {
    const fila = e.target.closest?.('.nv-fila-favorito');
    const titulo = e.target.closest?.('summary');
    const nodo = fila ?? titulo?.parentElement;
    if (!nodo) return;
    origen = fila ? { url: fila.dataset.url, carpeta: fila.dataset.carpeta } : { nombre: nodo.dataset.carpeta };
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData(TIPO, origen.url ?? origen.nombre);
    nodo.classList.add('nv-arrastrando');
    // En el siguiente turno: Chromium cancela el arrastre si la lista cambia durante dragstart.
    if (origen.carpeta) setTimeout(() => { if (origen) panel.classList.add('nv-sacando'); });
  });
  panel.addEventListener('dragover', e => {
    if (!origen) return;
    limpiar();
    const d = destino(e);
    if (!d) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'move';
    d.nodo?.classList.add(d.marca);
  });
  panel.addEventListener('dragleave', e => { if (!panel.contains(e.relatedTarget)) limpiar(); });
  panel.addEventListener('drop', e => {
    if (!origen) return;
    e.preventDefault();
    const d = destino(e);
    const ok = d && d.aplicar();
    terminar();
    if (d) alSoltar(ok);
  });
  panel.addEventListener('dragend', terminar);
}
