import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { puntoImagen, dibujarFlecha } from '../../profiles/kiosk/shell/imagen-flechas.js';

function preparar() {
  const dibujados = [];
  class Nodo {
    constructor(tag, attrs = {}, ...hijos) {
      Object.assign(this, attrs, { tag, hijos: hijos.flat(), eventos: {}, capturas: new Set(), width: 0, height: 0 });
      if (tag === 'img') { this.naturalWidth = 800; this.naturalHeight = 400; }
      this.style = { removeProperty(k) { delete this[k]; } };
      const clases = new Set((attrs.class || '').split(' '));
      this.classList = { add: c => clases.add(c), remove: c => clases.delete(c), contains: c => clases.has(c), toggle: (c, valor) => valor ? clases.add(c) : clases.delete(c) };
    }
    closest() { return null; }
    setAttribute(k, v) { this[k] = v; }
    addEventListener(k, f) { this.eventos[k] = f; }
    replaceChildren(...hijos) { this.hijos = hijos; }
    prepend(n) { this.hijos.unshift(n); }
    remove() {}
    scrollTo() {}
    getBoundingClientRect() { return { left: 0, top: 0, width: 400, height: 400 }; }
    setPointerCapture(id) { this.capturas.add(id); }
    hasPointerCapture(id) { return this.capturas.has(id); }
    releasePointerCapture(id) { this.capturas.delete(id); }
    getContext() { return { clearRect() {}, save() {}, restore() {}, beginPath() {}, moveTo() {}, lineTo() {}, stroke() {}, drawImage: (...args) => dibujados.push(args) }; }
    toBlob(fn) { fn(new Blob(['PNG de prueba'], { type: 'image/png' })); }
  }
  const recorrer = n => [n, ...n.hijos.filter(v => v instanceof Nodo).flatMap(recorrer)];
  const fuente = readFileSync(new URL('../../profiles/kiosk/shell/archivos-visor.js', import.meta.url), 'utf8')
    .replace(/^import .*;$/gm, '').replaceAll('export ', '');
  const pedidos = [], selectores = [], exportaciones = [];
  let destino = ['/fotos/copia'], fallo = null;
  const documento = { createElement: tag => { const n = new Nodo(tag); exportaciones.push(n); return n; } };
  const montar = Function('api', 'urlVer', 'h', 'extension', 'unir', 'elegirRutas', 'puntoImagen', 'dibujarFlecha', 'ResizeObserver', 'document', fuente + '\nreturn montar;')(
    async (...args) => { pedidos.push(args); if (fallo) throw new Error(fallo); return { ok: true }; },
    v => v, (tag, attrs, ...hijos) => new Nodo(tag, attrs, ...hijos), () => 'png', (a, b) => a + '/' + b,
    async opciones => { selectores.push(opciones); return destino; }, puntoImagen, dibujarFlecha,
    class { observe() {} disconnect() {} }, documento);
  const contenedor = new Nodo('section');
  const visor = montar(contenedor);
  const galeria = { imagenes: [{ nombre: 'a.png' }, { nombre: 'b.png' }], indice: 0, obtenerUrl: i => '/fotos/' + i.nombre,
    obtenerRuta: i => '/fotos/' + i.nombre };
  visor.abrir(galeria);
  const nodos = () => recorrer(contenedor);
  const imagen = () => nodos().find(n => n.tag === 'img');
  const boton = texto => nodos().find(n => n.tag === 'button' && n.texto === texto);
  const overlay = nodos().find(n => n.tag === 'canvas');
  imagen().onload();
  const trazar = () => {
    if (boton('Flecha')['aria-pressed'] !== 'true') boton('Flecha').onclick();
    const evento = (x, y) => ({ clientX: x, clientY: y, pointerId: 1, button: 0, preventDefault() {} });
    overlay.eventos.pointerdown(evento(50, 150));
    overlay.eventos.pointermove(evento(300, 250));
    overlay.eventos.pointerup(evento(300, 250));
  };
  return { visor, nodos, imagen, boton, overlay, trazar, pedidos, selectores, exportaciones, dibujados,
    destinar: r => { destino = r; }, cancelar: () => { destino = null; }, fallar: () => { fallo = 'Sin espacio'; } };
}

test('dibujar y deshacer una flecha controla Guardar como y evita perder cambios al navegar', () => {
  const p = preparar();
  assert.equal(p.boton('Guardar como…').hidden, true);
  p.trazar();
  assert.equal(p.boton('Guardar como…').hidden, false);
  assert.equal(p.boton('Siguiente ›').disabled, true);
  p.boton('Siguiente ›').onclick();
  assert.match(p.imagen().src, /a\.png$/);
  p.boton('Deshacer').onclick();
  assert.equal(p.boton('Guardar como…').hidden, true);
  p.boton('Siguiente ›').onclick();
  assert.match(p.imagen().src, /b\.png$/);
});

test('Guardar como exporta imagen y flechas a PNG con resolución original', async () => {
  const p = preparar();
  p.trazar();
  await p.boton('Guardar como…').onclick();
  assert.equal(p.selectores[0].modo, 'guardar');
  assert.equal(p.selectores[0].nombre, 'a-editada.png');
  assert.equal(p.pedidos[0][0], '/api/archivos/guardar-imagen');
  assert.equal(p.pedidos[0][1].params.ruta, '/fotos/copia.png');
  // The picker answered without extension, so it never confirmed replacing «copia.png».
  assert.equal(p.pedidos[0][1].params.reemplazar, undefined);
  assert.equal(p.pedidos[0][1].texto.type, 'image/png');
  assert.equal(p.exportaciones[0].width, 800);
  assert.equal(p.exportaciones[0].height, 400);
  assert.equal(p.dibujados[0][0], p.imagen());
  assert.equal(p.dibujados[1][0], p.overlay);
  assert.equal(p.boton('Guardar como…').hidden, true);
  assert.equal(p.boton('Siguiente ›').disabled, false);
});

test('cancelar o fallar al guardar conserva las flechas y permite reintentar', async () => {
  for (const accion of ['cancelar', 'fallar']) {
    const p = preparar();
    p.trazar(); p[accion]();
    await p.boton('Guardar como…').onclick();
    assert.equal(p.boton('Guardar como…').hidden, false);
    assert.equal(p.boton('Guardar como…').disabled, false);
    assert.equal(p.boton('Deshacer').disabled, false);
    assert.equal(p.pedidos.length, accion === 'cancelar' ? 0 : 1);
  }
});

test('el zoom y Ajustar siguen actuando sobre la superficie de imagen y anotaciones', () => {
  const p = preparar();
  const zoom = p.nodos().find(n => n.type === 'range');
  const superficie = p.nodos().find(n => n.class === 'fm-visor-superficie');
  zoom.value = 200; zoom.oninput();
  assert.equal(superficie.style.width, '1600px');
  assert.equal(superficie.style.height, '800px');
  p.boton('Ajustar').onclick();
  assert.equal(superficie.style.width, undefined);
  assert.equal(superficie.style.height, undefined);
});

const evento = (x,y,id=1) => ({clientX:x,clientY:y,pointerId:id,button:0,preventDefault(){}});
test('la zona vacía no crea cambios, un trazo cancelado tampoco', () => {
 const p=preparar(); p.boton('Flecha').onclick();
 p.overlay.eventos.pointerdown(evento(20,20)); p.overlay.eventos.pointerup(evento(200,200));
 assert.equal(p.boton('Guardar como…').hidden,true);
 p.overlay.eventos.pointerdown(evento(30,140)); p.overlay.eventos.pointermove(evento(200,250));
 p.overlay.eventos.pointercancel(evento(200,250)); p.overlay.eventos.pointerup(evento(200,250));
 assert.equal(p.boton('Guardar como…').hidden,true);
});
test('un segundo puntero no termina el trazo del primero', () => {
 const p=preparar(); p.boton('Flecha').onclick();
 p.overlay.eventos.pointerdown(evento(30,140)); p.overlay.eventos.pointermove(evento(200,250,2));
 p.overlay.eventos.pointerup(evento(200,250,2)); assert.equal(p.boton('Guardar como…').hidden,true);
 p.overlay.eventos.pointerup(evento(200,250)); assert.equal(p.boton('Guardar como…').hidden,false);
});
test('no duplica extensión PNG y no guarda tras cerrar mientras selecciona destino', async () => {
 const p=preparar(); p.trazar(); p.destinar(['/fotos/copia.PNG']);
 await p.boton('Guardar como…').onclick(); assert.equal(p.pedidos[0][1].params.ruta,'/fotos/copia.PNG');
 const q=preparar(); q.trazar(); const guardado=q.boton('Guardar como…').onclick(); q.visor.cerrar(); await guardado;
 assert.equal(q.pedidos.length,0);
});
test('un error de escritura preserva trazo y bloqueo de navegación', async () => {
 const p=preparar(); p.trazar(); p.fallar(); await p.boton('Guardar como…').onclick();
 assert.equal(p.boton('Siguiente ›').disabled,true); assert.equal(p.boton('Guardar como…').hidden,false);
 assert.ok(p.nodos().some(n=>n.textContent==='Sin espacio'));
 p.boton('Deshacer').onclick(); assert.equal(p.boton('Siguiente ›').disabled,false);
});
test('mapea extremos e interiores con bandas horizontales y verticales sin desplazamiento', () => {
 for (const [ancho,alto,caja] of [[1200,300,{left:10,top:20,width:400,height:400}],[300,1200,{left:10,top:20,width:400,height:400}],[800,400,{left:-40,top:-60,width:1600,height:800}]]) {
  const factor=Math.min(caja.width/ancho,caja.height/alto);
  const ox=caja.left+(caja.width-ancho*factor)/2, oy=caja.top+(caja.height-alto*factor)/2;
  for (const [x,y] of [[0,0],[ancho/2,alto/2],[ancho,alto]]) assert.deepEqual(puntoImagen(ox+x*factor,oy+y*factor,caja,ancho,alto),{x,y});
 }
});

test('Guardar sobrescribe el PNG abierto sin elegir destino', async () => {
  const p = preparar();
  assert.equal(p.boton('Guardar').hidden, true);
  p.trazar();
  await p.boton('Guardar').onclick();
  assert.equal(p.selectores.length, 0);
  assert.deepEqual(p.pedidos[0][1].params, { ruta: '/fotos/a.png', reemplazar: '1' });
  assert.equal(p.boton('Guardar').hidden, true);
  assert.equal(p.boton('Siguiente ›').disabled, false);
  // Undoing after saving differs from the file on disk, so it can be saved again.
  p.boton('Deshacer').onclick();
  assert.equal(p.boton('Guardar').hidden, false);
});

test('Guardar no se ofrece si la imagen no es un PNG local', () => {
  for (const galeria of [{ imagenes: [{ nombre: 'a.jpg' }], obtenerRuta: i => '/fotos/' + i.nombre }, { imagenes: [{ nombre: 'a.png' }] }]) {
    const p = preparar();
    p.visor.abrir({ ...galeria, indice: 0, obtenerUrl: i => '/otra/' + i.nombre });
    p.imagen().onload();
    p.trazar();
    assert.equal(p.boton('Guardar').hidden, true);
    assert.equal(p.boton('Guardar como…').hidden, false);
  }
});
