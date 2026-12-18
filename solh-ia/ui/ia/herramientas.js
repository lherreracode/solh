// Instalación compartida con la Tienda.
import { api } from '../../../api.js';
import { h } from '../../../dom.js';

const herramientas = [['openspec', 'OpenSpec'], ['gentle-ai', 'Gentle AI']];
const abrirHerramienta = (herramienta, carpeta) => document.dispatchEvent(
  new CustomEvent('solh:abrir-terminal', { detail: { herramienta, carpeta } }));
const espera = ms => new Promise(resolver => setTimeout(resolver, ms));

export function montarInstaladores(panel, signal) {
  const lista = h('div', { class: 'ia-lista' });
  const estado = h('p', { class: 'aj-sub', role: 'status' });
  let ocupado = false;
  panel.append(lista, estado);

  async function refrescar() {
    try {
      const [inventario, memoria] = await Promise.all([
        api('/api/agentes/herramientas', { signal }),
        api('/api/ia/herramientas/estado', { signal }),
      ]);
      lista.replaceChildren(...herramientas.map(([id, nombre]) => {
        const dato = inventario.herramientas.find(herramienta => herramienta.id === id);
        return h('div', { class: 'ia-otro' },
          h('strong', { texto: nombre }),
          dato?.instalado
            ? h('span', { texto: dato.version ? `Instalado · ${dato.version}` : 'Instalado' })
            : h('button', { type: 'button', class: 'aj-boton', texto: 'Instalar', disabled: ocupado, onclick: () => instalar(id, nombre) }),
          id === 'gentle-ai' && dato?.instalado
            ? h('button', { type: 'button', class: 'aj-boton', texto: 'Configurar', onclick: () => abrirHerramienta(id) })
            : null);
      }),
      h('div', { class: 'ia-otro' }, h('strong', { texto: 'Engram' }), h('span', {
        texto: memoria.engram ? 'Disponible para la memoria del proyecto' : 'Para usar la memoria, habilitá Engram desde la configuración de Gentle AI en la Terminal.',
      })));
    } catch (e) {
      if (!signal?.aborted) estado.textContent = e.message;
    }
  }

  async function instalar(id, nombre) {
    if (ocupado) return;
    ocupado = true;
    for (const boton of lista.querySelectorAll('button')) boton.disabled = true;
    estado.textContent = `Instalando ${nombre}…`;
    try {
      const { trabajo } = await api('/api/tienda/instalar', { metodo: 'POST', params: { id }, signal });
      let desde = 0;
      let ultima = '';
      while (!signal?.aborted) {
        const r = await api('/api/tienda/trabajo', { params: { id: trabajo, desde }, signal });
        desde = r.total;
        ultima = r.lineas.at(-1) || ultima;
        if (r.fin) {
          estado.textContent = r.ok ? `${nombre} instalado.` : ultima || `No se pudo instalar ${nombre}.`;
          break;
        }
        await espera(600);
      }
    } catch (e) {
      if (!signal?.aborted) estado.textContent = e.message;
    } finally {
      ocupado = false;
      if (!signal?.aborted) {
        for (const boton of lista.querySelectorAll('button')) boton.disabled = false;
        await refrescar();
      }
    }
  }
  return refrescar;
}
