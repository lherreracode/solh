// Reorder the existing objects; tab identity, native views and active ID stay unchanged.
export function moverPestana(pestanas, origen, destino, despues = false, clave = p => p.id) {
  if (origen === destino) return false;
  const from = pestanas.findIndex(p => clave(p) === origen);
  if (from < 0 || !pestanas.some(p => clave(p) === destino)) return false;
  const [tab] = pestanas.splice(from, 1);
  const to = pestanas.findIndex(p => clave(p) === destino) + Number(despues);
  pestanas.splice(to, 0, tab);
  return true;
}

export function conectarOrdenPestanas(lista, {
  pestanas, alTerminar, selector = '.nv-tab', clave = p => p.id, claseBase = 'nv',
  ignorar = '.ed-tab-x', tipoMime = 'application/x-solh-browser-tab',
}) {
  let origen = null;
  const nodos = () => [...lista.querySelectorAll(selector)];
  const limpiar = () => {
    for (const tab of nodos()) {
      tab.classList.remove(`${claseBase}-arrastrando`, `${claseBase}-insertar-antes`, `${claseBase}-insertar-despues`);
    }
  };
  const terminar = () => {
    if (origen === null) return;
    origen = null;
    limpiar();
    alTerminar();
  };
  const destino = x => {
    const tabs = nodos();
    const before = tabs.find(tab => {
      const rect = tab.getBoundingClientRect();
      return x < rect.left + rect.width / 2;
    });
    return before ? { tab: before, despues: false } : { tab: tabs.at(-1), despues: true };
  };
  lista.addEventListener('dragstart', event => {
    const tab = event.target.closest(selector);
    if (!tab || !lista.contains(tab) || event.target.closest(ignorar)) {
      event.preventDefault();
      return;
    }
    origen = tab.dataset.pestana;
    event.dataTransfer.effectAllowed = 'move';
    event.dataTransfer.setData(tipoMime, origen);
    tab.classList.add(`${claseBase}-arrastrando`);
    event.stopPropagation();
  });
  lista.addEventListener('dragover', event => {
    if (origen === null) return;
    event.preventDefault();
    event.stopPropagation();
    event.dataTransfer.dropEffect = 'move';
    const bounds = lista.getBoundingClientRect();
    if (event.clientX < bounds.left + 28) lista.scrollLeft -= 16;
    else if (event.clientX > bounds.right - 28) lista.scrollLeft += 16;
    const { tab, despues } = destino(event.clientX);
    for (const node of nodos()) {
      node.classList.toggle(`${claseBase}-insertar-antes`, node === tab && !despues && node.dataset.pestana !== origen);
      node.classList.toggle(`${claseBase}-insertar-despues`, node === tab && despues && node.dataset.pestana !== origen);
    }
  });
  lista.addEventListener('drop', event => {
    if (origen === null) return;
    event.preventDefault();
    event.stopPropagation();
    const { tab, despues } = destino(event.clientX);
    if (tab) moverPestana(pestanas(), origen, tab.dataset.pestana, despues, clave);
    terminar();
  });
  lista.addEventListener('dragend', terminar);
  return { get enCurso() { return origen !== null; } };
}
