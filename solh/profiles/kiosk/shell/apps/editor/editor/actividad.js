// Barra de actividad del Editor (como en codelh): arriba, las vistas del lateral y el mapa; abajo, agente, terminal, abrir carpeta y FTP.

import { esYoutube } from '../../../descargas_web.js';

const YOUTUBE = 'https://www.youtube.com/';
const TEAMS = 'https://teams.microsoft.com/';
/** Teams (también sus hosts nuevos y el personal): la solapa de Vista web ya está en Teams. */
const esTeams = url => { try { return ['teams.microsoft.com', 'teams.cloud.microsoft', 'teams.live.com'].includes(new URL(url).hostname); } catch { return false; } };
const OUTLOOK = 'https://outlook.office.com/mail/';
/** Outlook (work, new and personal hosts): the Vista web tab is already on Outlook. */
const esOutlook = url => { try { return ['outlook.office.com', 'outlook.office365.com', 'outlook.cloud.microsoft', 'outlook.live.com'].includes(new URL(url).hostname); } catch { return false; } };
const WHATSAPP = 'https://web.whatsapp.com/';
/** WhatsApp Web: la solapa de Vista web ya está en WhatsApp. */
const esWhatsapp = url => { try { return new URL(url).hostname === 'web.whatsapp.com'; } catch { return false; } };

/** These sites take the whole window while their Vista web tab is active (YouTube does too). */
export const esSitioEntero = url => [esYoutube, esTeams, esOutlook, esWhatsapp].some(es => es(url));

/** Unread messages that Teams and WhatsApp Web show at the start of the page title, as in «(3) WhatsApp»; 0 when there is none. Outlook does not:
 * the visor adds it to its title (`JS_NO_LEIDOS_OUTLOOK` in visor/src/webapps.rs). */
export const noLeidos = titulo => {
  const m = typeof titulo === 'string' ? /^\s*\((\d+)\)/.exec(titulo) : null;
  return m ? Number(m[1]) : 0;
};

export function crearBarraActividad({ E, raiz, lateral, pestanasLat, tabs, h, ico, cambiarLateral, pintarLateral, vista, mapa, decir, paneles, abrirCarpetaDialogo, abrirSitioWeb, abrirSolapaVacia, signal }) {
  // Arriba, las vistas del lateral y el mapa; abajo, agente, terminal, abrir carpeta y FTP. Los estados se leen de los paneles (atributo hidden), no se duplican.
  const panelTerm = raiz.querySelector('.ed-panel-term'), panelAg = raiz.querySelector('.ed-panel-agente');
  // Con YouTube, Teams, Outlook o WhatsApp a toda la ventana los paneles están tapados: el botón pasa a otra solapa y los muestra, nunca los cierra.
  const tapado = () => raiz.classList.contains('ed-solo-sitio');
  const fuera = accion => () => { const estaba = tapado(); if (estaba) abrirSolapaVacia(); accion(estaba); };
  const lateralVisible = id => !tapado() && !lateral.hidden && E.lateral === id;
  const botonesBarra = [];
  const botonBarra = (clave, icono, texto, accion, activo) => {
    const b = h('button', { type: 'button', class: 'ed-barra-btn', title: texto, 'aria-label': texto, onclick: accion }, ico(icono));
    botonesBarra.push([b, activo]);
    return b;
  };
  const verLateral = id => fuera(() => {
    if (lateralVisible(id)) E.panelLateral = false; else cambiarLateral(id);
    pintarLateral(); vista.requestMeasure();
  });
  const barra = h('nav', { class: 'ed-barra', 'aria-label': 'Vistas del Editor' },
    h('div', { class: 'ed-barra-grupo' },
      botonBarra('archivos', 'files', 'Explorador (Ctrl+B)', verLateral('archivos'), () => lateralVisible('archivos')),
      botonBarra('buscar', 'buscar', 'Buscar en el proyecto (Ctrl+Shift+F)', verLateral('buscar'), () => lateralVisible('buscar')),
      botonBarra('git', 'rama', 'Control de código (Ctrl+Shift+G)', verLateral('git'), () => lateralVisible('git')),
      botonBarra('mapa', 'enlace', 'Mapa del proyecto (Ctrl+Alt+M)', fuera(() => { if (E.proyecto) mapa.abrir(); else decir('Abre una carpeta para ver su mapa.'); }), () => mapa.visible()),
      botonBarra('youtube', 'youtube', 'YouTube (se abre en una solapa de Vista web)', () => abrirSitioWeb(YOUTUBE, esYoutube), () => E.activa?.tipo === 'web' && esYoutube(E.activa.url)),
      botonBarra('teams', 'teams', 'Microsoft Teams (se abre en una solapa de Vista web)', () => abrirSitioWeb(TEAMS, esTeams), () => E.activa?.tipo === 'web' && esTeams(E.activa.url)),
      botonBarra('outlook', 'outlook', 'Microsoft Outlook (se abre en una solapa de Vista web)', () => abrirSitioWeb(OUTLOOK, esOutlook), () => E.activa?.tipo === 'web' && esOutlook(E.activa.url)),
      botonBarra('whatsapp', 'whatsapp', 'WhatsApp (se abre en una solapa de Vista web)', () => abrirSitioWeb(WHATSAPP, esWhatsapp), () => E.activa?.tipo === 'web' && esWhatsapp(E.activa.url))),
    h('div', { class: 'ed-barra-grupo' },
      botonBarra('agente', 'agentes', 'Agentes de IA (Ctrl+I)', fuera(estaba => paneles.alternarAgente(estaba || undefined)), () => !tapado() && !panelAg.hidden),
      botonBarra('terminal', 'terminal', 'Terminal (Ctrl+J)', fuera(estaba => paneles.alternarTerminal(estaba || undefined)), () => !tapado() && !panelTerm.hidden),
      botonBarra('carpeta', 'carpeta', 'Abrir carpeta (Ctrl+O)', fuera(() => abrirCarpetaDialogo()), () => false),
      botonBarra('ftp', 'ftp', 'Explorador FTP o SFTP', verLateral('ftp'), () => lateralVisible('ftp'))));
  raiz.prepend(barra);
  const contadorGit = h('span', { class: 'ed-contador ed-barra-contador', hidden: true });
  botonesBarra[2][0].append(contadorGit);
  // Unread messages in Teams, Outlook and WhatsApp, read from the title of each Vista web tab (event `solh:webapp-titulo`), so they show even when that tab is not visible.
  const noLeidosPorSolapa = new Map();
  const contadoresSitio = [[esTeams, botonesBarra[5][0]], [esOutlook, botonesBarra[6][0]], [esWhatsapp, botonesBarra[7][0]]].map(([esSitio, boton]) => {
    const c = h('span', { class: 'ed-contador ed-barra-contador', hidden: true });
    boton.append(c);
    return [esSitio, c];
  });
  const pintarNoLeidos = () => {
    const vivas = E.pestanas.filter(t => t.tipo === 'web' && noLeidosPorSolapa.has(t.id));
    for (const id of noLeidosPorSolapa.keys()) if (!vivas.some(t => t.id === id)) noLeidosPorSolapa.delete(id);
    for (const [esSitio, c] of contadoresSitio) {
      const n = vivas.filter(t => esSitio(t.urlActual || t.url)).reduce((s, t) => s + noLeidosPorSolapa.get(t.id), 0);
      c.hidden = !n; c.textContent = n > 99 ? '99+' : String(n);
    }
  };
  window.addEventListener('solh:webapp-titulo', e => {
    if (e.detail?.app !== 'editor-web' || typeof e.detail.instancia !== 'string') return;
    noLeidosPorSolapa.set(e.detail.instancia, noLeidos(e.detail.titulo));
    pintarNoLeidos();
  }, { signal });
  const pintarBarra = () => {
    pintarNoLeidos();
    const n = E.git?.cambios?.length ?? 0; contadorGit.hidden = !n; contadorGit.textContent = n > 99 ? '99+' : String(n);
    for (const [b, activo] of botonesBarra) { const on = Boolean(activo()); b.classList.toggle('activo', on); b.setAttribute('aria-pressed', String(on)); } };
  const vigia = new MutationObserver(pintarBarra);
  for (const n of [lateral, panelTerm, panelAg]) vigia.observe(n, { attributes: true, attributeFilter: ['hidden'] });
  vigia.observe(pestanasLat, { childList: true, attributes: true, subtree: true, attributeFilter: ['aria-selected'] });
  // Los botones de YouTube, Teams, Outlook y WhatsApp se marcan mientras la solapa de Vista web activa muestra ese sitio: se repinta al cambiar o cerrar solapas.
  vigia.observe(tabs, { childList: true, attributes: true, subtree: true, attributeFilter: ['aria-selected'] });
  vigia.observe(raiz, { attributes: true, attributeFilter: ['class'] });
  signal.addEventListener('abort', () => vigia.disconnect());
  pintarBarra();
}
