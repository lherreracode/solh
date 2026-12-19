import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const fuente = readFileSync(new URL('../../profiles/kiosk/shell/calendario.js', import.meta.url), 'utf8')
  .replace(/^import .*;$/gm, '').replace('export async function montar', 'async function montar');
const nodos = n => [n, ...(n.hijos ?? []).flatMap(h => typeof h === 'object' ? nodos(h) : [])];
const clase = (n, c) => nodos(n).filter(h => h.attrs?.class?.split(' ').includes(c));
function h(tag, attrs = {}, ...hijos) {
  const nodo = { tag, attrs, hijos: hijos.flat().filter(Boolean), value: attrs.value ?? '', checked: attrs.checked ?? false,
    setAttribute(k, v) { this.attrs[k] = v; }, focus() {}, append(...h) { this.hijos.push(...h); }, replaceChildren(...h) { this.hijos = h; } };
  if (tag === 'select') nodo.value = (nodo.hijos.find(h => h.attrs.selected) ?? nodo.hijos[0])?.attrs.value;
  return nodo;
}

for (const [tipo, edicion] of [['evento', false], ['trabajo', false], ['trabajo', true], ['cumpleanos', false], ['cumpleanos', true]]) {
  test(`al ${edicion ? 'editar' : 'crear'} ${tipo}, el formulario conserva los datos y envía una sola operación al calendario`, async () => {
    const pedidos = [];
    let detalle = false;
    const cambios = [];
    const modal = async ({ titulo: encabezado, cuerpoNodo }) => {
      if (encabezado === 'Cumpleaños') {
        assert.ok(nodos(cuerpoNodo).some(n => n.attrs?.texto === 'Original'));
        detalle = true; return 'editar';
      }
      const campo = nombre => nodos(cuerpoNodo).find(n => n.tag === 'label' && n.hijos[0]?.attrs?.texto === nombre)?.hijos[1];
      const selector = campo('Tipo');
      assert.ok(selector, 'el formulario debe permitir elegir Evento o Trabajo');
      assert.deepEqual(selector.hijos.map(n => n.hijos[0]), ['Evento', 'Trabajo', 'Cumpleaños']);
      assert.equal(selector.value, edicion ? tipo : 'evento');
      assert.equal(selector.disabled, edicion);
      if (!edicion) selector.value = tipo;
      campo('Título').value = 'Preparar entrega';
      campo('Descripción').value = 'Comprobar el resultado';
      assert.equal(campo('Fecha').attrs.type, 'date');
      assert.equal(campo('Hora').attrs.type, 'time');
      return 'ok';
    };
    const existente = { id: 'vinculado', tipo, titulo: 'Original', inicio: Date.now(), fin: Date.now() + 3600000, creado: 123 };
    const api = async (ruta, opciones) => { pedidos.push([ruta, opciones]); return { eventos: edicion && ruta.endsWith('/eventos') ? [existente] : [] }; };
    const montar = Function('api', 'h', 'ico', 'crearDialogos', 'clima', 'crearTrabajos', 'document', `${fuente}\nreturn montar;`)(
      api, h, () => '', () => ({ modal, aviso: (_, texto) => { throw new Error(texto); } }),
      { estado: () => ({}), alCambiar: () => () => {} }, () => ({ mostrar() {} }), { dispatchEvent: e => cambios.push(e.type) });
    const contenedor = h('main');
    const app = await montar(contenedor);
    if (edicion) {
      clase(contenedor, 'ca-evento')[0].attrs.onclick({ stopPropagation() {} });
      await new Promise(resolver => setImmediate(resolver));
    } else await clase(contenedor, 'ca-nuevo')[0].attrs.onclick();
    if (edicion && tipo === 'cumpleanos') assert.equal(detalle, true);
    const guardados = pedidos.filter(([ruta, opciones]) => opciones?.metodo === 'POST');
    assert.equal(guardados.length, 1);
    assert.deepEqual(cambios, ['solh:calendario-cambio']);
    assert.equal(guardados[0][0], '/api/calendario/evento');
    assert.equal(guardados[0][1].json.tipo, tipo);
    if (edicion) {
      assert.equal(guardados[0][1].json.id, existente.id);
      assert.equal(guardados[0][1].json.creado, existente.creado);
    }
    assert.equal(guardados[0][1].json.titulo, 'Preparar entrega');
    assert.equal(guardados[0][1].json.descripcion, 'Comprobar el resultado');
    assert.ok(Number.isFinite(guardados[0][1].json.inicio));
    app.ocultar();
  });
}

test('el icono de cumpleaños muestra el nombre con clic y teclado', async () => {
  const modales = [];
  const evento = { id: 'c1', tipo: 'cumpleanos', titulo: 'Ana', inicio: Date.now(), fin: Date.now() + 3600000 };
  const montar = Function('api', 'h', 'ico', 'crearDialogos', 'clima', 'crearTrabajos', 'document', `${fuente}\nreturn montar;`)(
    async ruta => ({ eventos: ruta.endsWith('/eventos') ? [evento] : [] }), h, nombre => h('svg', { nombre }),
    () => ({ modal: async opciones => { modales.push(opciones); return null; } }),
    { estado: () => ({}), alCambiar: () => () => {} }, () => ({ mostrar() {} }));
  const contenedor = h('main');
  await montar(contenedor);
  const icono = clase(contenedor, 'ca-cumpleanos')[0];
  assert.ok(icono);
  assert.equal(icono.hijos[0].attrs.nombre, 'ca-cumpleanos');
  let detenidos = 0, prevenidos = 0;
  const ev = key => ({ key, stopPropagation() { detenidos++; }, preventDefault() { prevenidos++; } });
  await icono.attrs.onclick(ev());
  await icono.attrs.onkeydown(ev('Enter'));
  await icono.attrs.onkeydown(ev(' '));
  await icono.attrs.onkeydown(ev('Escape'));
  assert.equal(detenidos, 3);
  assert.equal(prevenidos, 2);
  assert.equal(modales.length, 3);
  assert.ok(modales.every(m => nodos(m.cuerpoNodo).some(n => n.attrs?.texto === 'Ana')));
});

for (const falla of [false, true]) {
  test(`borrar ${falla ? 'con error no' : 'correctamente'} avisa al contador de Agenda`, async () => {
    const cambios = [], avisos = [];
    const evento = { id: 'e1', tipo: 'evento', titulo: 'Reunión', inicio: Date.now(), fin: Date.now() + 3600000 };
    const api = async (ruta, opciones) => {
      if (opciones?.metodo === 'POST' && falla) throw new Error('Sin conexión');
      return { eventos: ruta.endsWith('/eventos') ? [evento] : [] };
    };
    const montar = Function('api', 'h', 'ico', 'crearDialogos', 'clima', 'crearTrabajos', 'document', `${fuente}\nreturn montar;`)(
      api, h, () => '', () => ({ modal: async () => 'borrar', confirmar: async () => 'si', aviso: async (_, mensaje) => avisos.push(mensaje) }),
      { estado: () => ({}), alCambiar: () => () => {} }, () => ({ mostrar() {} }), { dispatchEvent: e => cambios.push(e.type) });
    const contenedor = h('main');
    const app = await montar(contenedor);
    clase(contenedor, 'ca-evento')[0].attrs.onclick({ stopPropagation() {} });
    await new Promise(resolver => setImmediate(resolver));
    assert.deepEqual(cambios, falla ? [] : ['solh:calendario-cambio']);
    assert.deepEqual(avisos, falla ? ['Sin conexión'] : []);
    app.ocultar();
  });
}
