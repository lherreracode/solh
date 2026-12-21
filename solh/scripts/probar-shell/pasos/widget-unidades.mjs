// Widget del sistema: un clic en una unidad abre Archivos en ella, montándola antes si hace falta. Las demás filas siguen abriendo el detalle.
import assert from 'node:assert/strict';

export default async function ({ evaluar, esperar, errores }) {
  const hasta = async (expr, ms = 8000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  await evaluar(`(() => {
    const original = window.fetch;
    const muestra = { cpu: 1, discos: [{ montaje: '/', libre: 50, total: 100 }, { montaje: '/usr', libre: 5, total: 10, usb: true }],
      discos_sin_montar: [{ nombre: 'sdz', usb: true }, { nombre: 'sdy', usb: true }] };
    const parte = (path, fstype, size, mountpoint = null) => ({ path, fstype, size, mountpoint, type: 'part', label: null });
    let unidades = [parte('/dev/sdz1', 'vfat', 1), parte('/dev/sdz2', 'ext4', 100), parte('/dev/sdzz1', 'ext4', 999), parte('/dev/sdy1', 'swap', 5)];
    window.__montajes = []; window.__rutas = [];
    window.fetch = (u, o) => {
      const url = new URL(u, location.href);
      if (url.pathname === '/api/sistema') return Promise.resolve(Response.json(muestra));
      if (url.pathname === '/api/archivos/unidades') {
        if (o?.method === 'POST') {
          const ruta = url.searchParams.get('ruta');
          window.__montajes.push(ruta);
          unidades = unidades.map(x => x.path === ruta ? { ...x, mountpoint: '/tmp' } : x);
        }
        return Promise.resolve(Response.json({ blockdevices: unidades }));
      }
      if (url.pathname.startsWith('/api/archivos') && url.searchParams.has('ruta')) window.__rutas.push(url.searchParams.get('ruta'));
      return original(u, o);
    };
  })()`);
  const fila = nombre => `[...document.querySelectorAll('#metricas .metrica:not([hidden])')].find(f => f.querySelector('.metrica-etiqueta').textContent === ${JSON.stringify(nombre)})`;
  const pulsar = async nombre => { await hasta(`!!(${fila(nombre)})`); await evaluar(`window.__rutas = []; (${fila(nombre)}).click()`); };
  const abre = ruta => hasta(`window.__rutas.includes(${JSON.stringify(ruta)})`);

  await pulsar('USB · sdz');
  await abre('/tmp');
  assert.deepEqual(await evaluar('window.__montajes'), ['/dev/sdz2'], 'monta la partición de datos de ese disco');
  await pulsar('USB · usr');
  await abre('/usr');
  await pulsar('Disco del sistema');
  await abre('/');
  assert.equal((await evaluar('window.__montajes')).length, 1, 'lo ya montado no se vuelve a montar');
  assert.equal(await evaluar(`document.querySelector('#detalle').hidden`), true);

  await pulsar('USB · sdy');
  await hasta(`document.querySelector('.ed-modal')?.textContent.includes('No tiene ningún sistema de archivos')`);
  await evaluar(`[...document.querySelectorAll('.ed-modal button')].at(-1).click()`);
  if (errores.length) throw new Error(errores.join('\n'));
  console.log('OK: las unidades se montan y se abren en Archivos');
}
