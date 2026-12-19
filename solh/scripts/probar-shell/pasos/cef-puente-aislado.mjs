// CEF (6.2): `__solhVisor` (el puente) existe en el marco principal del shell y en ningún otro lado: ni en una pestaña del Navegador SOLH ni en un iframe del shell. Se evalúa dentro de cada objetivo con CDP.

export default async function ({ evaluar, evaluarEn, objetivos, esperar }) {
  const hasta = async (expr, ms = 8000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  const ajenos = async () => { const ts = await objetivos(); return ts.filter(t => !t.url.startsWith(location_shell)); };
  await hasta(`!!document.querySelector('#dock')`);
  const location_shell = new URL(await evaluar('location.href')).origin;
  const sinPuente = async (t, que) => {
    const r = await evaluarEn(t, `({ puente: typeof __solhVisor, global: typeof window.__solhVisor, webkit: typeof window.webkit })`);
    if (r.puente !== 'undefined' || r.global !== 'undefined') throw new Error(`${que} (${t.url.replace(/[#?].*/, '')}) tiene el puente: ${JSON.stringify(r)}`);
    console.log(`${que}: sin puente (${t.url.replace(/[#?].*/, '').slice(0, 60)})`);
  };

  // El shell sí lo tiene, solo como función y de solo lectura.
  const shell = (await objetivos()).find(t => t.url.startsWith(location_shell));
  const enShell = await evaluar(`({ tipo: typeof __solhVisor, soloLectura: !Object.getOwnPropertyDescriptor(window, '__solhVisor').writable })`);
  if (enShell.tipo !== 'function' || !enShell.soloLectura) throw new Error('el shell debería tener __solhVisor como función de solo lectura: ' + JSON.stringify(enShell));
  console.log('shell: __solhVisor es una función de solo lectura');
  // Un iframe del shell (el Visor de PDF abre uno) tampoco: el puente es solo del marco principal.
  await evaluar(`(() => { const f = document.createElement('iframe'); f.id = 'prueba-marco'; f.srcdoc = '<p>marco</p>'; document.body.append(f); })()`);
  await hasta(`document.getElementById('prueba-marco').contentDocument?.readyState === 'complete'`);
  if (await evaluar(`typeof document.getElementById('prueba-marco').contentWindow.__solhVisor`) !== 'undefined') throw new Error('un iframe del shell tiene el puente');
  await evaluar(`document.getElementById('prueba-marco').remove()`);
  console.log('iframe del shell: sin puente');

  // Una pestaña del Navegador SOLH.
  await evaluar(`document.querySelector('#dock [data-id="navegador"]').click()`);
  await hasta(`!!document.querySelector('#app-navegador .nv-hueco')`);
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-url', { detail: { url: 'https://example.com/' } }))`);
  let pestana = null;
  for (let t = 0; t < 20000 && !pestana; t += 250) { pestana = (await ajenos()).find(x => x.url.startsWith('https://example.com')) ?? null; if (!pestana) await esperar(250); }
  if (!pestana) throw new Error('la pestaña del Navegador no creó su vista');
  await esperar(1000);
  await sinPuente(pestana, 'pestaña del Navegador');
  await evaluar(`document.querySelector('#app-navegador .ventana-cerrar').click()`);
  await hasta(`!document.querySelector('#app-navegador')`);
}
