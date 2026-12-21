import test from 'node:test';
import assert from 'node:assert/strict';
import { favoritosDe } from '../../profiles/kiosk/shell/navegador-favoritos.js';

const memoria = () => {
  const valores = new Map();
  return {
    getItem: clave => valores.get(clave) ?? null,
    setItem: (clave, valor) => valores.set(clave, valor),
  };
};

test('guardar, volver a abrir y quitar un favorito', () => {
  const almacenamiento = memoria();
  const primero = favoritosDe(almacenamiento);
  const url = 'https://example.org/';
  assert.equal(primero.agregar('https://EXAMPLE.org', 'Ejemplo'), true);
  assert.equal(primero.agregar(url, 'No duplicar'), true);
  const despues = favoritosDe(almacenamiento);
  assert.deepEqual(despues.listar(), [{ url, titulo: 'Ejemplo' }]);
  assert.equal(despues.quitar(url), true);
  assert.deepEqual(favoritosDe(almacenamiento).listar(), []);
});

test('solo se guardan destinos web sin credenciales en la dirección', () => {
  const favoritos = favoritosDe(memoria());
  for (const url of ['about:blank', 'javascript:void(0)', 'https://usuario:secreto@example.org/']) {
    assert.equal(favoritos.agregar(url, 'No guardar'), false);
  }
  assert.deepEqual(favoritos.listar(), []);
});

const ICONO = 'data:image/png;base64,iVBORw0KGgo=';
const OTRO = 'data:image/png;base64,AAAA';

test('un favorito guarda el favicon de la página y descarta lo que no sea un PNG en data:', () => {
  const almacenamiento = memoria();
  const favoritos = favoritosDe(almacenamiento);
  favoritos.agregar('https://a.test/', 'A', ICONO);
  favoritos.agregar('https://b.test/', 'B', 'https://b.test/favicon.ico');
  assert.deepEqual(favoritosDe(almacenamiento).listar(), [
    { url: 'https://b.test/', titulo: 'B' },
    { url: 'https://a.test/', titulo: 'A', icono: ICONO },
  ]);
});

test('al visitar el sitio se completa o renueva el favicon', () => {
  const favoritos = favoritosDe(memoria());
  favoritos.agregar('https://a.test/login', 'A');
  assert.equal(favoritos.ponerIcono('https://otro.test/', ICONO), false);
  // Tras redirigir, otra página del mismo sitio completa un favorito sin icono, pero no pisa el que ya tiene.
  assert.equal(favoritos.ponerIcono('https://a.test/panel', ICONO), true);
  assert.equal(favoritos.ponerIcono('https://a.test/panel', OTRO), false);
  assert.equal(favoritos.ponerIcono('https://a.test/login', OTRO), true);
  assert.equal(favoritos.listar()[0].icono, OTRO);
  assert.equal(favoritos.ponerIcono('https://a.test/login', ''), false);
});

test('las carpetas se crean vacías, conservan su orden y al borrarlas no se pierden favoritos', () => {
  const almacenamiento = memoria();
  const favoritos = favoritosDe(almacenamiento);
  favoritos.agregar('https://a.test/', 'A', ICONO);
  favoritos.agregar('https://b.test/', 'B');
  favoritos.agregar('https://c.test/', 'C');
  assert.equal(favoritos.crearCarpeta('  Trabajo  '), true);
  assert.equal(favoritos.crearCarpeta('Correos'), true);
  assert.equal(favoritos.crearCarpeta('   '), false);
  assert.deepEqual(favoritos.carpetas(), ['Trabajo', 'Correos']);
  assert.equal(favoritos.moverCarpeta('Correos', 'Trabajo'), true);
  assert.equal(favoritos.mover('https://a.test/', 'Correos'), true);
  assert.equal(favoritos.mover('https://b.test/', 'Correos'), true);
  // Persisten, conservan el favicon y no se pierden al renovar el icono.
  const otra = favoritosDe(almacenamiento);
  assert.deepEqual(otra.carpetas(), ['Correos', 'Trabajo']);
  assert.deepEqual(otra.listar().find(f => f.url === 'https://a.test/'), { url: 'https://a.test/', titulo: 'A', icono: ICONO, carpeta: 'Correos' });
  otra.ponerIcono('https://b.test/', ICONO);
  assert.equal(otra.listar().find(f => f.url === 'https://b.test/').carpeta, 'Correos');
  assert.equal(otra.quitarCarpeta('Correos'), true);
  assert.deepEqual(otra.carpetas(), ['Trabajo']);
  assert.equal(otra.listar().length, 3);
  assert.ok(otra.listar().every(f => f.carpeta === undefined));
});

test('arrastrar cambia la posición de un favorito', () => {
  const favoritos = favoritosDe(memoria());
  for (const letra of ['c', 'b', 'a']) favoritos.agregar(`https://${letra}.test/`, letra);
  const orden = () => favoritos.listar().map(f => f.titulo).join('');
  assert.equal(favoritos.mover('https://a.test/', '', 'https://c.test/', true), true);
  assert.equal(orden(), 'bca');
  assert.equal(favoritos.mover('https://a.test/', '', 'https://b.test/'), true);
  assert.equal(orden(), 'abc');
  favoritos.mover('https://a.test/', 'X');
  favoritos.mover('https://a.test/', '');
  assert.deepEqual(favoritos.carpetas(), ['X']);
  assert.equal(favoritos.mover('https://no-existe.test/', 'X'), false);
});

test('el nombre de carpeta se recorta', () => {
  const otra = favoritosDe(memoria());
  otra.agregar('https://c.test/', 'C');
  assert.equal(otra.mover('https://c.test/', 'x'.repeat(80)), true);
  assert.equal(otra.listar().find(f => f.url === 'https://c.test/').carpeta.length, 40);
});
