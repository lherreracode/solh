import assert from 'node:assert/strict';

export default async function ({ evaluar }) {
  const resultado = await evaluar(`(async () => {
    const { pintarApariencia } = await import('/apariencia.js');
    const { colecciones } = await import('/fondos-en-linea.js');
    const fondoInicial = document.documentElement.dataset.fondo;
    const preferenciaInicial = localStorage.getItem('solh.fondo');
    const origen = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'src');
    Object.defineProperty(HTMLImageElement.prototype, 'src', {
      ...origen,
      set(url) {
        this.dataset.urlPrueba = url;
        if (!url.startsWith('https://')) origen.set.call(this, url);
      }
    });
    const cuerpo = document.createElement('section');
    document.body.append(cuerpo);
    let cerrar;
    Object.defineProperty(navigator, 'onLine', { value: false, configurable: true });
    try {
      pintarApariencia(cuerpo, fn => { cerrar = fn; });
      const ojos = cuerpo.querySelectorAll('.aj-ver-coleccion');
      if (!ojos.length) throw new Error('Falta el ojo para abrir las colecciones.');
      Object.defineProperty(navigator, 'onLine', { value: true, configurable: true });
      ojos[0].click();
      const selector = '#app-imagen.activa .fm-visor-imagen';
      for (let i = 0; i < 50 && !document.querySelector(selector + ' img'); i++) {
        await new Promise(resolve => setTimeout(resolve, 100));
      }
      const visor = document.querySelector(selector);
      if (!visor) throw new Error('No se abrió la ventana del visor.');
      const leer = () => [visor.querySelector('.fm-visor-posicion').textContent, visor.querySelector('img').dataset.urlPrueba];
      const pantallas = [leer()];
      for (let i = 1; i < colecciones.unsplash.fotos.length; i++) {
        visor.querySelector('.fm-visor-controles button:last-child').click();
        pantallas.push(leer());
      }
      visor.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true }));
      const anterior = leer();
      visor.closest('.app').querySelector('.ventana-cerrar').click();
      return {
        ojos: ojos.length, colecciones: Object.keys(colecciones).length, pantallas, anterior,
        urls: colecciones.unsplash.fotos.map(foto => foto.url),
        fondoIntacto: document.documentElement.dataset.fondo === fondoInicial,
        preferenciaIntacta: localStorage.getItem('solh.fondo') === preferenciaInicial,
      };
    } finally {
      cerrar?.();
      cuerpo.remove();
      delete navigator.onLine;
      Object.defineProperty(HTMLImageElement.prototype, 'src', origen);
    }
  })()`);
  assert.equal(resultado.ojos, resultado.colecciones);
  assert.deepEqual(resultado.pantallas, resultado.urls.map((url, i) => [`${i + 1} / ${resultado.urls.length}`, url]));
  assert.deepEqual(resultado.anterior, resultado.pantallas.at(-2));
  assert.equal(resultado.fondoIntacto, true);
  assert.equal(resultado.preferenciaIntacta, true);
}
