// Markdown de las respuestas del modelo, armado con nodos del DOM (nunca innerHTML): el texto que genera un modelo no es de
// confianza. Cubre lo que usan los modelos de chat: bloques de código (también sin cerrar, mientras llegan), títulos, listas,
// párrafos, `código`, **negrita**, *cursiva* y enlaces, que se muestran como texto con la dirección al lado: no navegan.
import { h } from '../../../dom.js';

function enLinea(texto) {
  const nodos = [];
  const patron = /`([^`\n]+)`|\*\*([^*\n]+)\*\*|__([^_\n]+)__|\*([^*\n]+)\*|_([^_\n]+)_|\[([^\]\n]+)\]\(([^)\s]+)\)/g;
  let ultimo = 0;
  for (const m of texto.matchAll(patron)) {
    if (m.index > ultimo) nodos.push(texto.slice(ultimo, m.index));
    if (m[1] !== undefined) nodos.push(h('code', { texto: m[1] }));
    else if (m[2] !== undefined || m[3] !== undefined) nodos.push(h('strong', {}, ...enLinea(m[2] ?? m[3])));
    else if (m[4] !== undefined || m[5] !== undefined) nodos.push(h('em', {}, ...enLinea(m[4] ?? m[5])));
    else nodos.push(h('span', { class: 'ia-enlace', title: m[7] }, m[6], m[6] === m[7] ? null : ` (${m[7]})`));
    ultimo = m.index + m[0].length;
  }
  if (ultimo < texto.length) nodos.push(texto.slice(ultimo));
  return nodos;
}

function bloqueCodigo(lenguaje, lineas, copiar) {
  const codigo = lineas.join('\n');
  const boton = h('button', { type: 'button', class: 'aj-boton ia-copiar', texto: 'Copiar' });
  boton.addEventListener('click', async () => {
    try {
      await copiar(codigo);
      boton.textContent = 'Copiado';
    } catch {
      boton.textContent = 'No se pudo copiar';
    }
    setTimeout(() => { boton.textContent = 'Copiar'; }, 1500);
  });
  return h('div', { class: 'ia-codigo' },
    h('div', { class: 'ia-codigo-cab' }, h('span', { texto: lenguaje || 'código' }), boton),
    h('pre', {}, h('code', { texto: codigo })));
}

/** Convierte `texto` en nodos. `copiar(texto)` es la función que pone un bloque de código en el portapapeles. */
export function markdown(texto, copiar = t => navigator.clipboard.writeText(t)) {
  const salida = document.createDocumentFragment();
  const lineas = texto.replace(/\r\n?/g, '\n').split('\n');
  let parrafo = [];
  let lista = null;
  const cerrarParrafo = () => {
    if (parrafo.length) salida.append(h('p', {}, ...enLinea(parrafo.join(' '))));
    parrafo = [];
  };
  const cerrarLista = () => {
    if (lista) salida.append(lista);
    lista = null;
  };
  for (let i = 0; i < lineas.length; i++) {
    const linea = lineas[i];
    const cerca = /^\s*(```+|~~~+)\s*([\w+#.-]*)/.exec(linea);
    if (cerca) {
      cerrarParrafo(); cerrarLista();
      const cierre = cerca[1];
      const cuerpo = [];
      i++;
      while (i < lineas.length && !lineas[i].trimStart().startsWith(cierre)) cuerpo.push(lineas[i++]);
      salida.append(bloqueCodigo(cerca[2], cuerpo, copiar));
      continue;
    }
    const titulo = /^(#{1,6})\s+(.*)$/.exec(linea);
    if (titulo) {
      cerrarParrafo(); cerrarLista();
      salida.append(h(`h${Math.min(titulo[1].length + 2, 6)}`, {}, ...enLinea(titulo[2])));
      continue;
    }
    const item = /^\s*([-*+]|\d+[.)])\s+(.*)$/.exec(linea);
    if (item) {
      cerrarParrafo();
      const ordenada = /\d/.test(item[1]);
      if (!lista || (lista.tagName === 'OL') !== ordenada) {
        cerrarLista();
        lista = h(ordenada ? 'ol' : 'ul');
      }
      lista.append(h('li', {}, ...enLinea(item[2])));
      continue;
    }
    if (!linea.trim()) {
      cerrarParrafo(); cerrarLista();
      continue;
    }
    cerrarLista();
    parrafo.push(linea.trim());
  }
  cerrarParrafo(); cerrarLista();
  return salida;
}
