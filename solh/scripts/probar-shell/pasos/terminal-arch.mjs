import { fileURLToPath } from 'node:url';

// Full PTY -> OSC -> application routing -> loaded project regression.
export default async function ({ evaluar, esperar, captura }) {
  const until = async expression => {
    for (let i = 0; i < 100; i++) {
      if (await evaluar(expression)) return;
      await esperar(100);
    }
    throw new Error('arch folder did not load: ' + expression);
  };
  await evaluar(`(() => {
    const original = window.fetch;
    window.__archTerminalId = null;
    window.fetch = async (...args) => {
      const response = await original(...args);
      if (String(args[0]).includes('/api/terminal/abrir') && response.ok) {
        const result = await response.clone().json();
        window.__archTerminalId = result.id;
      }
      return response;
    };
    document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'terminal' } }));
  })()`);
  await until('!!window.__archTerminalId');
  const quote = text => "'" + text.replaceAll("'", "'\\''") + "'";
  const profile = fileURLToPath(new URL('../../../profiles/kiosk/solh-agentes.sh', import.meta.url));
  const project = process.env.CASA + '/prueba';
  const command = '. ' + quote(profile) + '; cd ' + quote(project) + ' && arch .\n';
  const ok = await evaluar(`fetch('/api/terminal/escribir?id=' + encodeURIComponent(window.__archTerminalId), {
    method: 'POST', headers: { 'X-Solh-Token': sessionStorage.getItem('solh.token') },
    body: ${JSON.stringify(command)}
  }).then(r => r.ok)`);
  if (!ok) throw new Error('Could not send arch command to PTY');
  await until(`document.querySelector('#app-archivos')?.classList.contains('ventana-en-foco') &&
    document.querySelector('#app-archivos .fm-ruta')?.value === ${JSON.stringify(project)}`);
  await captura('terminal-arch-folder');
}
