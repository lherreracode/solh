import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fijarApariencia, iniciarApariencia } from '../../profiles/kiosk/shell/apariencia.js';

const visor = readFileSync(new URL('../../visor/src/visor.rs', import.meta.url), 'utf8');
const estilosNavegador = readFileSync(new URL('../../profiles/kiosk/shell/navegador.css', import.meta.url), 'utf8');

test('el navegador LH tiene superficies propias y texto con contraste mínimo de 4,5:1', () => {
  const bloque = estilosNavegador.match(/:root\[data-tema="lh"\] \.nv\s*\{([^}]+)\}/)?.[1];
  assert.ok(bloque, 'La paleta del navegador debe limitarse al tema LH');
  const colores = Object.fromEntries([...bloque.matchAll(/--([\w-]+):\s*(#[\da-f]{6})/gi)].map(([, clave, valor]) => [clave, valor]));
  const luminancia = hexadecimal => {
    const canales = hexadecimal.slice(1).match(/../g).map(c => parseInt(c, 16) / 255)
      .map(c => c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4);
    return canales[0] * .2126 + canales[1] * .7152 + canales[2] * .0722;
  };
  for (const texto of ['texto', 'suave']) {
    for (const fondo of ['bg', 'panel-bg', 'barra', 'hover']) {
      assert.ok(colores[texto] && colores[fondo], `${texto} y ${fondo} deben estar definidos`);
      const valores = [luminancia(colores[texto]), luminancia(colores[fondo])].sort((a, b) => b - a);
      assert.ok((valores[0] + .05) / (valores[1] + .05) >= 4.5, `${texto} sobre ${fondo}`);
    }
  }
});
const script = visor.match(/let script = format!\(\s*r#"([\s\S]*?)"#/)[1]
  .replace('{origen_js}', JSON.stringify('http://localhost'))
  .replaceAll('{{', '{').replaceAll('}}', '}');

function entorno(guardado = 'oscuro') {
  const datos = new Map([['solh.tema', guardado]]);
  const raiz = { dataset: {}, style: { setProperty() {}, removeProperty() {} } };
  globalThis.document = { documentElement: raiz, dispatchEvent() {} };
  globalThis.window = new EventTarget();
  globalThis.localStorage = { getItem: clave => datos.get(clave) ?? null, setItem: (clave, valor) => datos.set(clave, valor) };
  return { raiz, datos };
}

test('LH se guarda y restaura sin convertirse en claro u oscuro', () => {
  const { raiz, datos } = entorno();
  fijarApariencia('tema', 'lh');
  assert.equal(raiz.dataset.tema, 'lh');
  assert.equal(datos.get('solh.tema'), 'lh');
  raiz.dataset.tema = '';
  iniciarApariencia();
  assert.equal(raiz.dataset.tema, 'lh');
  for (const tema of ['claro', 'oscuro']) {
    fijarApariencia('tema', tema);
    iniciarApariencia();
    assert.equal(raiz.dataset.tema, tema);
  }
});

test('el puente anuncia claro para LH al iniciar y al cambiar, sin alterar los temas anteriores', () => {
  const { raiz } = entorno();
  raiz.dataset.tema = 'lh';
  const mensajes = [];
  let cambio;
  class Observador {
    constructor(callback) { cambio = callback; }
    observe(elemento, opciones) {
      assert.equal(elemento, raiz);
      assert.deepEqual(opciones.attributeFilter, ['data-tema']);
    }
  }
  const ventana = { __solhVisor: (...args) => mensajes.push(args) };
  Function('window', 'document', 'location', 'MutationObserver', 'addEventListener', script)(
    ventana, document, { origin: 'http://localhost' }, Observador, () => {});
  assert.deepEqual(mensajes.at(-1), ['tema', 'claro']);
  for (const [tema, esperado] of [['oscuro', 'oscuro'], ['claro', 'claro'], ['lh', 'claro']]) {
    raiz.dataset.tema = tema;
    cambio();
    assert.deepEqual(mensajes.at(-1), ['tema', esperado]);
    assert.equal(raiz.dataset.tema, tema);
  }
});

test('el Centro de control recorre los tres modos y muestra el siguiente destino', () => {
  const fuente = readFileSync(new URL('../../profiles/kiosk/shell/centro-control.js', import.meta.url), 'utf8');
  const bloque = fuente.slice(fuente.indexOf("    const tema = h('button'"), fuente.indexOf('    apariencia.append(tema);'));
  for (const [actual, siguiente, etiqueta] of [['oscuro', 'claro', 'claro'], ['claro', 'lh', 'LH'], ['lh', 'oscuro', 'oscuro']]) {
    const { raiz } = entorno();
    raiz.dataset.tema = actual;
    let boton;
    const h = (_, atributos) => boton = { atributos, replaceChildren(...hijos) { this.hijos = hijos; } };
    Function('h', 'ico', 'document', 'fijarApariencia', bloque)(h, nombre => nombre, document, fijarApariencia);
    assert.equal(boton.hijos[1], `Cambiar a modo ${etiqueta}`);
    boton.atributos.onclick();
    assert.equal(raiz.dataset.tema, siguiente);
  }
});
