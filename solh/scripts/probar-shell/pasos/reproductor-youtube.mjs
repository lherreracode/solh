import assert from 'node:assert/strict';

export default async function ({ evaluar, esperar }) {
  const hasta = async expr => {
    for (let i = 0; i < 60; i++) {
      if (await evaluar(expr)) return;
      await esperar(100);
    }
    assert.fail(expr);
  };
  const app = "document.querySelector('#app-reproductor.activa')";
  const abrir = `${app}.querySelector(':is([title="Abrir YouTube en el Reproductor"], [data-tooltip="Abrir YouTube en el Reproductor"])')`;
  const barra = `${app}.querySelector('.rp-web-barra:not([hidden])')`;
  // Intercept only YouTube messages so the test never navigates to an external page.
  await evaluar(`window.ordenesYoutube = [];
    window.webkit = { messageHandlers: { solh: { postMessage(json) {
      const orden = JSON.parse(json);
      if (orden.app === 'youtube') window.ordenesYoutube.push(orden);
      else window.__solhVisor('solh', json);
    } } } };
    document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'reproductor' } }));`);
  try {
    await hasta(`!!${app}?.querySelector(':is([title="Abrir YouTube en el Reproductor"], [data-tooltip="Abrir YouTube en el Reproductor"])')`);
    assert.equal(await evaluar(`!!${barra}`), false);
    await evaluar(`${abrir}.click()`);
    await hasta(`!!${barra}`);
    // CEF 158 serializa el valor computado `flex-end` como `flow-end`: se normaliza para comparar.
    assert.deepEqual(await evaluar(`(() => {
      const barra = ${barra}, botones = [...barra.querySelectorAll('button')];
      const r = barra.getBoundingClientRect(), web = barra.nextElementSibling.getBoundingClientRect();
      return [botones.map(b => b.getAttribute('aria-label')), botones.every(b => b.querySelector('svg') && !b.textContent.trim()),
        getComputedStyle(barra).justifyContent.replace('flow-end', 'flex-end'), r.bottom <= web.top, !${app}.querySelector('header .rp-descarga-boton'),
        botones.slice(1, 3).every(b => b.disabled)];
    })()`), [['Volver a la página anterior', 'Descargar vídeo', 'Descargar MP3', 'Cerrar YouTube'], true, 'flex-end', true, true, true]);
    await evaluar(`window.dispatchEvent(new CustomEvent('solh:webapp-uri', {
      detail: { app: 'youtube', url: 'https://www.youtube.com/watch?v=abcdefghijk' }
    }));`);
    assert.equal(await evaluar(`[...${barra}.querySelectorAll('.rp-descarga-boton')].every(b => !b.disabled)`), true);
    await evaluar(`${barra}.querySelector('button').click()`);
    assert.equal(await evaluar(`ordenesYoutube.some(o => o.orden === 'atras') && !!${barra}`), true);
    await evaluar(`${barra}.querySelector('[aria-label="Cerrar YouTube"]').click()`);
    assert.equal(await evaluar(`ordenesYoutube.some(o => o.orden === 'cerrar') && !!${app} && !${barra}`), true);
  } finally {
    await evaluar(`${app}?.querySelector('.ventana-cerrar')?.click(); delete window.webkit; delete window.ordenesYoutube;`);
  }
}
