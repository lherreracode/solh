// Helper DOM mínimo y seguro: nunca interpola HTML con datos, así que un perfil importado no puede inyectar código.
export function h(etiqueta, atributos = {}, ...hijos) {
  const nodo = document.createElement(etiqueta);
  for (const [clave, valor] of Object.entries(atributos ?? {})) {
    if (valor === null || valor === undefined || valor === false) continue;
    switch (clave) {
      case 'clase':
      case 'class':
        nodo.className = String(valor);
        break;
      case 'texto':
        nodo.textContent = String(valor);
        break;
      case 'dataset':
        for (const [k, v] of Object.entries(valor)) nodo.dataset[k] = String(v);
        break;
      case 'estilo':
      case 'style':
        for (const [k, v] of Object.entries(valor)) nodo.style[k] = v;
        break;
      case 'aria':
        for (const [k, v] of Object.entries(valor)) if (v !== null && v !== undefined) nodo.setAttribute('aria-' + k, String(v));
        break;
      case 'disabled':
      case 'checked':
      case 'selected':
        nodo[clave] = !!valor;
        break;
      default:
        if (clave.startsWith('on') && typeof valor === 'function') nodo.addEventListener(clave.slice(2).toLowerCase(), valor);
        else nodo.setAttribute(clave, String(valor));
    }
  }
  for (const hijo of hijos.flat()) {
    if (hijo === null || hijo === undefined || hijo === false) continue;
    nodo.append(hijo instanceof Node ? hijo : document.createTextNode(String(hijo)));
  }
  return nodo;
}

/** Cambia un texto solo cuando cambia el valor: evita writes innecesarios al DOM durante el HUD. */
export function texto(nodo, valor) {
  const s = String(valor);
  if (nodo.textContent !== s) nodo.textContent = s;
  return nodo;
}

export function vaciar(nodo) { while (nodo.firstChild) nodo.firstChild.remove(); }

/** Crea un elemento SVG con namespace explícito (los iconos no son imágenes remotas). */
export function svg(trazos, tamano = 16) {
  const nodo = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  nodo.setAttribute('viewBox', '0 0 16 16');
  nodo.setAttribute('width', String(tamano));
  nodo.setAttribute('height', String(tamano));
  nodo.setAttribute('class', 'lh-icono');
  nodo.setAttribute('aria-hidden', 'true');
  nodo.setAttribute('focusable', 'false');
  for (const d of [].concat(trazos)) {
    const p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    p.setAttribute('d', d);
    nodo.append(p);
  }
  return nodo;
}
