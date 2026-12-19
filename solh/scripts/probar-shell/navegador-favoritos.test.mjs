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
