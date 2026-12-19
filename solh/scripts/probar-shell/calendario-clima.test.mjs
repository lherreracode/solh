import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { describir, iconoColor } from '../../profiles/kiosk/shell/clima.js';

const fuente = readFileSync(new URL('../../profiles/kiosk/shell/calendario.js', import.meta.url), 'utf8')
  .replace(/^import .*;$/gm, '').replace('export async function montar', 'async function montar');
const crearMontaje = Function('api', 'h', 'ico', 'crearDialogos', 'clima', 'crearTrabajos', `${fuente}\nreturn montar;`);
const h = (tag, attrs = {}, ...hijos) => ({ tag, attrs, hijos: hijos.flat().filter(Boolean),
  setAttribute(k, v) { this.attrs[k] = v; }, focus() {}, append(...nuevos) { this.hijos.push(...nuevos); }, replaceChildren(...nuevos) { this.hijos = nuevos; } });
const buscar = (nodo, clase) => [nodo, ...(nodo.hijos ?? []).flatMap(hijo => typeof hijo === 'object' ? buscar(hijo, clase) : [])]
  .filter(n => n.attrs?.class?.split(' ').includes(clase));

async function preparar() {
  const fecha = new Date();
  const dia = `${fecha.getFullYear()}-${String(fecha.getMonth() + 1).padStart(2, '0')}-${String(fecha.getDate()).padStart(2, '0')}`;
  const estado = { lugar: { nombre: 'Ciudad' }, datos: { dias: [{ fecha: dia, codigo: 61 }] } };
  const oyentes = new Set();
  const pedidos = [];
  const modales = [];
  const clima = { estado: () => estado, describir, iconoColor, alCambiar: f => { oyentes.add(f); return () => oyentes.delete(f); } };
  const inicio = new Date(fecha.getFullYear(), fecha.getMonth(), fecha.getDate()).getTime();
  const montar = crearMontaje(async ruta => {
    pedidos.push(ruta);
    return { eventos: ruta.endsWith('/eventos') ? [{ titulo: 'Reunión', inicio, fin: inicio + 3600000 }] : [] };
  }, h, nombre => h('svg', { class: 'ico', nombre }), () => ({ modal: opciones => modales.push(opciones) }), clima, () => ({ mostrar() {} }));
  const contenedor = h('main');
  const app = await montar(contenedor);
  return { app, contenedor, estado, oyentes, pedidos, modales, avisar: () => oyentes.forEach(f => f()) };
}

test('el calendario muestra el pronóstico cargado solo en su fecha y conserva los eventos', async () => {
  const { contenedor, pedidos } = await preparar();
  const iconos = buscar(contenedor, 'ca-dia-clima');
  assert.equal(iconos.length, 1);
  assert.match(iconos[0].attrs.title, /Lluvia/);
  assert.equal(iconos[0].hijos[0].attrs.nombre, 'ca-w-lluvia');
  assert.equal(buscar(contenedor, 'ca-dia').length, 42);
  assert.equal(buscar(contenedor, 'ca-evento').length, 1);
  assert.deepEqual(pedidos, ['/api/calendario/eventos', '/api/calendario/proximos']);
});

test('sin datos no muestra iconos y se actualiza al cambiar el clima, soltando el oyente al ocultar', async () => {
  const { app, contenedor, estado, oyentes, avisar } = await preparar();
  estado.datos = null;
  avisar();
  assert.equal(buscar(contenedor, 'ca-dia-clima').length, 0);
  app.ocultar();
  assert.equal(oyentes.size, 0);
  app.mostrar();
  assert.equal(oyentes.size, 1);
  app.ocultar();
});


test('las solapas separan la agenda completa del tablero de trabajos', async () => {
  const { app, contenedor } = await preparar();
  const solapas = buscar(contenedor, 'ca-solapa');
  assert.deepEqual(solapas.map(n => n.attrs.texto), ['Agenda', 'Trabajos']);
  const agenda = buscar(contenedor, 'ca-agenda')[0];
  const trabajos = buscar(contenedor, 'ca-trabajos')[0];
  assert.equal(agenda.hidden, false);
  assert.equal(trabajos.hidden, true);
  await solapas[1].attrs.onclick();
  assert.equal(agenda.hidden, true);
  assert.equal(trabajos.hidden, false);
  assert.equal(solapas[1].attrs['aria-selected'], 'true');
  await app.abrirSeccion('agenda');
  assert.equal(agenda.hidden, false);
  assert.equal(buscar(agenda, 'ca-dia').length, 42);
  assert.equal(buscar(agenda, 'ca-evento').length, 1);
  assert.equal(buscar(agenda, 'ca-dia-clima').length, 1);
});

const textos = nodo => [nodo.attrs?.texto ?? '', ...(nodo.hijos ?? []).map(textos)].join(' ');
test('el icono abre los datos del día por clic y teclado sin activar eventos', async () => {
  const { contenedor, estado, modales, pedidos } = await preparar();
  Object.assign(estado.datos.dias[0], { maxima: 25, minima: 0, lluvia: 0, amanecer: '2026-12-10T05:30', atardecer: '2026-12-10T20:15' });
  const icono = buscar(contenedor, 'ca-dia-clima')[0];
  let detenidos = 0, prevenidos = 0;
  const ev = key => ({ key, stopPropagation() { detenidos++; }, preventDefault() { prevenidos++; } });
  icono.attrs.onclick(ev());
  icono.attrs.onkeydown(ev('Enter'));
  icono.attrs.onkeydown(ev(' '));
  icono.attrs.onkeydown(ev('Escape'));
  assert.equal(modales.length, 3);
  assert.equal(detenidos, 3);
  assert.equal(prevenidos, 2);
  assert.equal(icono.attrs.tabindex, '0');
  assert.match(modales[0].titulo, /Clima del/);
  for (const dato of ['Ciudad', 'Lluvia', '25 °C', '0 °C', '0 %', '05:30', '20:15']) assert.ok(textos(modales[0].cuerpoNodo).includes(dato), dato);
  assert.equal(pedidos.length, 2);
  delete estado.datos.dias[0].maxima;
  icono.attrs.onclick(ev());
  assert.match(textos(modales.at(-1).cuerpoNodo), /Sin datos/);
});
