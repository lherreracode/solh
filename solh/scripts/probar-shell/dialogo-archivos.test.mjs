import test from 'node:test';
import assert from 'node:assert/strict';
import { coincide, dentroDe, elegirRutas, nombreInvalido, opcionesValidas, solicitudValida } from '../../profiles/kiosk/shell/dialogo-archivos.js';

test('a file matches the chosen filter by extension, ignoring case', () => {
  assert.equal(coincide('conexiones.DBP', ['.dbp']), true);
  assert.equal(coincide('copia.tar.gz', ['.zip', '.tar.gz']), true);
  assert.equal(coincide('foto.png', ['.dbp']), false);
  assert.equal(coincide('dbp', ['.dbp']), false);
  assert.equal(coincide('lo-que-sea', []), true);
});

test('a name to save must be a plain file name', () => {
  assert.equal(nombreInvalido('datos.csv'), '');
  assert.notEqual(nombreInvalido(''), '');
  assert.notEqual(nombreInvalido('   '), '');
  assert.notEqual(nombreInvalido('a/b.csv'), '');
  assert.notEqual(nombreInvalido('.'), '');
  assert.notEqual(nombreInvalido('..'), '');
  assert.notEqual(nombreInvalido('a\0b'), '');
});

test('only well-formed requests from the visor are shown', () => {
  const buena = { tipo: 'elegir', pedido: 3, modo: 'abrir', titulo: '', nombre: null, filtros: [{ descripcion: '.dbp', extensiones: ['.dbp'] }] };
  assert.deepEqual(solicitudValida(buena), { pedido: 3, modo: 'abrir', titulo: '', nombre: '', filtros: [{ descripcion: '.dbp', extensiones: ['.dbp'] }] });
  assert.equal(solicitudValida({ ...buena, modo: 'borrar' }), null);
  assert.equal(solicitudValida({ ...buena, pedido: -1 }), null);
  assert.equal(solicitudValida({ ...buena, tipo: 'otro' }), null);
  assert.equal(solicitudValida(null), null);
  assert.deepEqual(solicitudValida({ ...buena, filtros: [{ descripcion: 'x', extensiones: [1, '.txt'] }, 'basura'] }).filtros, [{ descripcion: 'x', extensiones: ['.txt'] }]);
  assert.equal(solicitudValida({ ...buena, modo: 'guardar', nombre: 'datos.csv' }).nombre, 'datos.csv');
});

test('elegirRutas: sin el shell iniciado o con un pedido inválido no muestra nada y devuelve null', async () => {
  assert.equal(await elegirRutas({ modo: 'carpeta' }), null);
  assert.equal(await elegirRutas({ modo: 'borrar' }), null);
});

test('dentroDe: la carpeta raíz y lo que cuelga de ella, nada más', () => {
  assert.equal(dentroDe('/home/solh', '/home/solh'), true);
  assert.equal(dentroDe('/home/solh/Proyectos/x', '/home/solh'), true);
  assert.equal(dentroDe('/home/solh2', '/home/solh'), false);
  assert.equal(dentroDe('/home', '/home/solh'), false);
  assert.equal(dentroDe('/cualquiera', ''), true, 'sin raíz no hay límite');
  assert.equal(dentroDe('/home/solh/x', '/home/solh/'), true, 'la barra final de la raíz no cuenta');
});

test('opcionesValidas: carpeta inicial, botón, «Nueva carpeta» y raíz, limpias', () => {
  assert.deepEqual(opcionesValidas({}), { inicial: '', boton: '', crearCarpeta: false, raiz: '' });
  assert.deepEqual(opcionesValidas({ inicial: '/home/solh/Documentos', boton: 'Abrir esta carpeta', crearCarpeta: true, raiz: '/home/solh' }),
    { inicial: '/home/solh/Documentos', boton: 'Abrir esta carpeta', crearCarpeta: true, raiz: '/home/solh' });
  // rutas relativas, tipos raros y textos largos no pasan
  assert.deepEqual(opcionesValidas({ inicial: 'Documentos', boton: 5, crearCarpeta: 'si', raiz: '../x' }), { inicial: '', boton: '', crearCarpeta: false, raiz: '' });
  assert.equal(opcionesValidas({ boton: 'x'.repeat(100) }).boton.length, 40);
  // una carpeta inicial fuera de la raíz se descarta
  assert.equal(opcionesValidas({ inicial: '/etc', raiz: '/home/solh' }).inicial, '');
});
