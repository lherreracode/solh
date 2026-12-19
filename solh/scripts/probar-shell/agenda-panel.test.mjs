import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const h = (tag, attrs = {}, ...hijos) => ({ tag, attrs, hijos: hijos.flat().filter(Boolean),
  setAttribute(k, v) { this.attrs[k] = v; },
  addEventListener(k, f) { this.attrs['on' + k] = f; },
  replaceChildren(...hijos) { this.hijos = hijos; },
});
const nodos = n => [n, ...(n.hijos ?? []).flatMap(v => typeof v === 'object' ? nodos(v) : [])];
const textos = n => nodos(n).map(v => v.textContent ?? v.attrs?.texto ?? '').join(' ');
function preparar(api) {
  const guardado = new Map();
  const almacen = { getItem: k => guardado.get(k) ?? null, setItem: (k, v) => guardado.set(k, v) };
  const fuente = readFileSync(new URL('../../profiles/kiosk/shell/agenda-panel.js', import.meta.url), 'utf8')
    .replace(/^import .*;$/gm, '').replace('export function crearAgendaPanel', 'function crearAgendaPanel');
  let fecha = new Date(2026, 11, 10, 12), aperturas = 0, cambios = 0;
  const Reloj = class extends Date { constructor(...args) { super(...(args.length ? args : [fecha])); } };
  const crear = Function('api', 'h', 'ico', 'Date', 'localStorage', fuente + '\nreturn crearAgendaPanel;')(api, h, nombre => h('svg', { nombre }), Reloj, almacen);
  const boton = h('button');
  const agenda = crear(boton, () => aperturas++, () => cambios++);
  const cuerpo = h('section');
  const insignia = () => nodos(boton).find(n => n.attrs?.class === 'agenda-cantidad');
  return { agenda, boton, cuerpo, insignia, abrir: () => aperturas, cambios: () => cambios, fecha: v => { fecha = v; } };
}

test('el icono abre Agenda y comparte el total exacto y los eventos de hoy con la solapa', async () => {
  const pedidos = [];
  const p = preparar(async (ruta, opciones) => {
    pedidos.push([ruta, opciones]);
    return { total: 2010, eventos: [{ titulo: 'Ana', tipo: 'cumpleanos', todo_dia: true, inicio: 1 }, { titulo: 'Entrega', tipo: 'trabajo', inicio: new Date(2026, 11, 10, 16).getTime() }] };
  });
  await p.agenda.actualizar();
  assert.equal(pedidos[0][0], '/api/calendario/agenda');
  assert.deepEqual(pedidos[0][1].params, { desde: new Date(2026, 11, 10).getTime(), hasta: new Date(2026, 11, 11).getTime() });
  assert.match(textos(p.boton), /2010/);
  assert.match(p.boton.attrs['aria-label'], /2010 eventos hoy/);
  p.boton.attrs.onclick();
  assert.equal(p.abrir(), 1);
  p.agenda.pintar(p.cuerpo);
  for (const texto of ['Ana', 'Entrega', 'Todo el día', '2010', 'Abrir Agenda']) assert.ok(textos(p.cuerpo).includes(texto), texto);
  assert.ok(nodos(p.cuerpo).some(n => n.attrs?.nombre === 'ca-cumpleanos'));
  nodos(p.cuerpo).find(n => n.tag === 'button' && n.attrs?.texto === 'Abrir Agenda').attrs.onclick();
  assert.equal(p.abrir(), 2);
});

test('sin eventos o con un fallo no hay insignia, y el fallo no se presenta como cero', async () => {
  let falla = false;
  const p = preparar(async () => { if (falla) throw new Error('Sin conexión'); return { total: 0, eventos: [] }; });
  await p.agenda.actualizar();
  p.agenda.pintar(p.cuerpo);
  assert.equal(p.insignia().hidden, true);
  assert.match(textos(p.cuerpo), /No tienes eventos/);
  falla = true;
  await p.agenda.actualizar();
  p.agenda.pintar(p.cuerpo);
  assert.equal(p.insignia().hidden, true);
  assert.match(p.boton.attrs['aria-label'], /Agenda no disponible/);
  assert.match(textos(p.cuerpo), /Sin conexión/);
});

test('abrir la agenda quita la insignia hasta que aparezca algo nuevo', async () => {
  let eventos = [{ id: 'a', titulo: 'A', todo_dia: true }];
  const p = preparar(async () => ({ total: eventos.length, eventos }));
  const visible = () => p.insignia().hidden ? null : p.insignia().textContent;
  await p.agenda.actualizar();
  assert.equal(visible(), '1');
  p.boton.attrs.onclick();
  await p.agenda.actualizar();
  assert.equal(visible(), null);
  eventos = [...eventos, { id: 'b', titulo: 'B', todo_dia: true }];
  await p.agenda.actualizar();
  assert.equal(visible(), '1');
});

test('descarta respuestas antiguas y cambia el conteo al comenzar otro día', async () => {
  const pendientes = [];
  const p = preparar(() => new Promise(resolver => pendientes.push(resolver)));
  const primera = p.agenda.actualizar();
  const segunda = p.agenda.actualizar();
  pendientes[1]({ total: 2, eventos: [] }); await segunda;
  pendientes[0]({ total: 9, eventos: [] }); await primera;
  assert.match(textos(p.boton), /2/);
  p.fecha(new Date(2026, 11, 11, 0, 1));
  const tercera = p.agenda.actualizar();
  assert.ok(!textos(p.boton).includes('2'));
  pendientes[2]({ total: 1, eventos: [] }); await tercera;
  assert.match(textos(p.boton), /1/);
  assert.match(p.boton.attrs['aria-label'], /1 evento hoy/);
});

test('la barra y las cuatro solapas se conectan al acceso y a las actualizaciones', async () => {
  const fuente = readFileSync(new URL('../../profiles/kiosk/shell/panel.js', import.meta.url), 'utf8')
    .replace(/^import .*;$/gm, '').replace('export function iniciarPanel', 'function iniciarPanel');
  const elementos = new Map(), oyentes = new Map(), pedidos = [];
  const elemento = id => {
    if (!elementos.has(id)) elementos.set(id, h('div', { id }));
    return elementos.get(id);
  };
  const doc = { visibilityState: 'visible',
    addEventListener: (nombre, f) => oyentes.set(nombre, f), dispatchEvent: e => pedidos.push(e.detail) };
  let actualizaciones = 0, pintados = 0;
  const secciones = [];
  const crearAgenda = (boton, abrir) => {
    boton.addEventListener('click', abrir);
    return { actualizar() { actualizaciones++; }, pintar() { pintados++; } };
  };
  const codigo = fuente + `
    const horaHs = () => '12:00 hs';
    construirMetricas = pintarMetricas = pintarChipClima = consultar = () => {};
    pintarFecha = () => secciones.push('fecha');
    pintarSistema = () => secciones.push('sistema');
    pintarClima = () => secciones.push('clima');
    return { iniciarPanel, cambiarPestana, pintarPestana, pestanas: PESTANAS };
  `;
  const panel = Function('$', 'h', 'ico', 'crearAgendaPanel', 'clima', 'document', 'setTimeout', 'clearInterval', 'secciones', codigo)(
    selector => elemento(selector), h, nombre => nombre, crearAgenda,
    { alCambiar() {}, iniciarClima() {} }, doc, () => {}, () => {}, secciones);
  panel.iniciarPanel();
  assert.deepEqual(panel.pestanas.map(p => p[1]), ['Fecha y hora', 'Sistema', 'Clima', 'Agenda']);
  assert.equal(actualizaciones, 1);
  elemento('#btn-agenda').attrs.onclick();
  assert.deepEqual(pedidos, [{ id: 'calendario', seccion: 'agenda' }]);
  for (const seccion of ['fecha', 'sistema', 'clima', 'agenda']) panel.cambiarPestana(seccion, false);
  assert.deepEqual(secciones, ['fecha', 'sistema', 'clima']);
  assert.equal(pintados, 1);
  oyentes.get('solh:calendario-cambio')();
  const antes = actualizaciones;
  doc.visibilityState = 'hidden'; oyentes.get('visibilitychange')();
  assert.equal(actualizaciones, antes);
  doc.visibilityState = 'visible'; oyentes.get('visibilitychange')();
  assert.equal(actualizaciones, antes + 1);
});

test('reconsulta si una petición termina después de medianoche', async () => {
  for (const falla of [false, true]) {
    const pendientes = [];
    const p = preparar(() => new Promise((resolve, reject) => {
      pendientes.push({ resolve, reject });
    }));
    p.fecha(new Date(2026, 11, 10, 23, 59, 59));
    const consulta = p.agenda.actualizar();
    p.fecha(new Date(2026, 11, 11, 0, 0, 1));
    if (falla) pendientes[0].reject(new Error('Día anterior'));
    else pendientes[0].resolve({ total: 9, eventos: [] });
    await Promise.resolve();
    await Promise.resolve();
    assert.equal(pendientes.length, 2);
    pendientes[1].resolve({ total: 1, eventos: [] });
    await consulta;
    assert.match(p.boton.attrs['aria-label'], /1 evento hoy/);
  }
});
