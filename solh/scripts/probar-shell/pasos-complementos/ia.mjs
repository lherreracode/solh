// IA LH sin su servicio: /api/ia/* se simula en la página (solo la interfaz está a prueba). La app: sin modelo, Modelos (sugeridos,
// cargar), Rendimiento y Diagnóstico, y que no tenga chat. El chat, en el panel de agentes del Editor (pestaña IA LH): una respuesta
// con Markdown que llega en varios sondeos, regenerar y adjuntar texto.
export default async function ({ evaluar, esperar, errores }) {
  const hasta = async (expr, ms = 10000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return true; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  await hasta(`!!document.querySelector('#dock')`);
  const hay = await evaluar(`(document.documentElement.dataset.complementos ?? '').split(' ').includes('ia')`);
  if (!hay) { console.log('ia: no está instalado en esta prueba, se salta'); return; }
  await evaluar(`(() => {
    const sha = 'ea3f2471cf1b1f0db85067f1ef93848e38e88c25';
    const S = window.__ia = { pedidos: [], cargado: null, guardados: [], respuestas: 0 };
    const modelo = () => ({ repo: 'Qwen/Qwen2.5-Coder-0.5B-Instruct', revision: sha, completo: true, bytes: 988097824, cargado: !!S.cargado, descarga: null });
    const estado = () => ({ simulado: false, mensaje: 'Vulkan reconoce la RTX 3070.', backend: 'vulkan:nvidia', gpus: ['0000:01:00.0'],
      controladores_pci: [{ direccion: '0000:01:00.0', controlador: 'nvidia' }],
      vulkan: { disponible: true, error: null, dispositivos: [{ nombre: 'NVIDIA GeForce RTX 3070', tipo: 'discreta', controlador: 'NVIDIA 550', api: '1.3', rtx_3070: true, heaps: [{ bytes: 8 * 2 ** 30, local: true }] }] },
      modelo_cargado: S.cargado, trabajos: 0 });
    // Una respuesta en tres sondeos: dos tandas de tokens y el fin.
    const tandas = [
      [{ tipo: 'token', texto: 'Claro:\\n\\n\`\`\`rust\\nfn suma(a: i32, ' }],
      [{ tipo: 'token', texto: 'b: i32) -> i32 { a + b }\\n\`\`\`\\n' }, { tipo: 'token', texto: 'Listo, **eso es todo**.' }],
      [{ tipo: 'fin', motivo: 'parada', tokens: 30, tokens_prompt: 40, ttft_ms: 70, tokens_por_segundo: 18.5 }],
    ];
    const json = (v, status = 200) => Promise.resolve(new Response(JSON.stringify(v), { status, headers: { 'Content-Type': 'application/json' } }));
    const fetchReal = window.fetch;
    window.fetch = (url, op) => {
      const u = new URL(url, location.href);
      if (!u.pathname.startsWith('/api/ia/')) return fetchReal(url, op);
      const ruta = u.pathname.slice('/api/ia/'.length);
      S.pedidos.push(ruta);
      const cuerpo = op?.body ? JSON.parse(op.body) : null;
      switch (ruta) {
        case 'estado': return json(estado());
        case 'catalogo': return json([
          { repo: 'Qwen/Qwen2.5-Coder-0.5B-Instruct', nombre: 'Qwen2.5 Coder 0.5B', descripcion: 'Programación.', revision: sha, bytes: 988097824, licencia: 'Apache-2.0' },
          { repo: 'Qwen/Qwen2.5-Coder-7B-Instruct', nombre: 'Qwen2.5 Coder 7B', descripcion: 'Grande.', revision: null, bytes: 15231233024, licencia: 'Apache-2.0' }]);
        case 'modelos': return json([modelo()]);
        case 'modelos/cargar': S.cargado = { repo: cuerpo.repo, revision: cuerpo.revision }; return json({ vram: 1077575680, milisegundos: 1100 });
        case 'chats': return json(S.guardados.map(c => ({ id: c.id, titulo: c.titulo, actualizado: 1, mensajes: c.mensajes.length })));
        case 'chats/guardar': S.guardados = [...S.guardados.filter(c => c.id !== cuerpo.id), cuerpo]; return json({ id: cuerpo.id });
        case 'chat': S.respuestas++; S.enviado = cuerpo; return json({ trabajo: 't' + S.respuestas });
        case 'trabajos/eventos': {
          const desde = Number(u.searchParams.get('desde'));
          const i = Math.min(desde, tandas.length - 1);
          return json({ eventos: tandas[i], siguiente: desde + 1, terminado: i === tandas.length - 1 });
        }
        case 'metricas': return json({ ultima: tandas[2][0], modelo_cargado: S.cargado });
        default: return json({ error: 'no simulado: ' + ruta }, 404);
      }
    };
  })()`);
  const pasos = [];
  const paso = async (nombre, fn) => {
    const antes = errores.length;
    await fn();
    pasos.push(nombre);
    if (errores.length > antes) throw new Error(`${nombre}: ${errores.slice(antes).join(' | ')}`);
  };
  const en = s => `document.querySelector('#app-ia ${s}')`;
  const pestana = n => evaluar(`[...document.querySelectorAll('#app-ia .ia-pestana')].find(b => b.textContent === '${n}').click()`);
  const boton = (zona, texto) => evaluar(`[...document.querySelectorAll('#app-ia ${zona} button')].find(b => b.textContent === '${texto}' && !b.disabled).click()`);
  const ed = s => `document.querySelector('#app-editor .ed-ag-ia ${s}')`;

  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'ia' } }))`);
  await paso('app sin modelo y sin chat', async () => {
    await hasta(`${en('.ia-resumen')}?.textContent.includes('No hay un modelo cargado')`);
    await hasta(`[...document.querySelectorAll('#app-ia .ia-pestana')].map(b => b.textContent).join() === 'Modelos,Rendimiento,Diagnóstico'`);
    await hasta(`!${en('.ia-entrada')}`);
  });
  await paso('modelos', async () => {
    await hasta(`[...document.querySelectorAll('#app-ia .ia-estado')].some(e => e.textContent === 'Entra en tu GPU')`);
    await hasta(`[...document.querySelectorAll('#app-ia .ia-estado')].some(e => e.textContent === 'No entra en tu GPU')`);
    await hasta(`${en('[aria-label="Modelos"]')}.textContent.includes('Tu GPU tiene 8 GB de VRAM')`);
  });
  await paso('cargar', async () => {
    await boton('[aria-label="Modelos"]', 'Cargar');
    await hasta(`[...document.querySelectorAll('#app-ia .ia-estado')].some(e => e.textContent === 'Cargado en la GPU')`);
    await hasta(`${en('.ia-resumen')}.textContent.includes('Qwen2.5-Coder-0.5B')`);
  });
  await paso('rendimiento', async () => {
    await pestana('Rendimiento');
    await hasta(`${en('.ia-metricas')}?.textContent.includes('Primer token')`);
  });
  await paso('diagnóstico', async () => {
    await pestana('Diagnóstico');
    await hasta(`${en('[aria-label="Diagnóstico"]')}.textContent.includes('NVIDIA GeForce RTX 3070')`);
  });

  // El chat, en el Editor: Ctrl+I abre el panel de agentes y la pestaña IA LH monta el chat.
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'editor' } }))`);
  await paso('chat en el Editor', async () => {
    await hasta(`!!document.querySelector('#app-editor .ed')`);
    await evaluar(`document.querySelector('#app-editor .ed').dispatchEvent(new KeyboardEvent('keydown', { key: 'i', ctrlKey: true, bubbles: true }))`);
    await hasta(`[...document.querySelectorAll('#app-editor .ed-ag-tab')].some(b => b.textContent === 'IA LH')`);
    await evaluar(`[...document.querySelectorAll('#app-editor .ed-ag-tab')].find(b => b.textContent === 'IA LH').click()`);
    await hasta(`${ed('.ia-barra-modelo')}?.textContent.includes('Qwen2.5-Coder-0.5B')`);
  });
  await paso('respuesta con Markdown', async () => {
    await evaluar(`(() => { const t = ${ed('.ia-entrada')}; t.value = 'Sumá dos números en Rust'; t.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); })()`);
    await hasta(`${ed('.ia-msg.assistant .ia-codigo code')}?.textContent === 'fn suma(a: i32, b: i32) -> i32 { a + b }'`);
    await hasta(`${ed('.ia-msg.assistant strong')}?.textContent === 'eso es todo'`);
    await hasta(`${ed('.ia-msg-pie')}?.textContent.includes('18,5 tokens/s')`);
    await hasta(`window.__ia.guardados.length === 1 && window.__ia.guardados[0].mensajes.length === 2`);
    await hasta(`[...${ed('.ia-sel-chat')}.options].some(o => o.selected && o.textContent === 'Sumá dos números en Rust')`);
  });
  await paso('regenerar', async () => {
    await evaluar(`[...document.querySelectorAll('#app-editor .ed-ag-ia .ia-botones button')].find(b => b.textContent === 'Regenerar' && !b.disabled).click()`);
    await hasta(`window.__ia.respuestas === 2`);
    await hasta(`document.querySelectorAll('#app-editor .ed-ag-ia .ia-msg.assistant').length === 1 && !!${ed('.ia-msg.assistant .ia-codigo')}`);
    await hasta(`window.__ia.enviado.mensajes.length === 1`);
  });
  console.log('ia: ' + pasos.join(', '));
}
