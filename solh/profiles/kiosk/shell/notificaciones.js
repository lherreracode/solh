// Notificaciones: campana con contador en el panel, centro de notificaciones, avisos emergentes y «No molestar».
// Las envía el servicio de la sesión (dentro de solhd, org.freedesktop.Notifications) a través de solhd.
// El texto viene de otros programas: se muestra siempre como texto (textContent), nunca como HTML.
import { api } from './api.js';
import { $, h, ico, cambiarIco, hace } from './dom.js';

const MAX_EMERGENTES = 4;
const DURACION = 7000;
const pausa = ms => new Promise(r => setTimeout(r, ms));

export function iniciarNotificaciones() {
  const S = { lista: [], dnd: false, seq: 0, leido: 0, disponible: true, abierto: false };

  const contador = h('span', { class: 'notif-contador', 'aria-hidden': 'true', hidden: true });
  const campana = h('button', { id: 'btn-notif', class: 'chip icono', type: 'button', 'aria-haspopup': 'dialog', 'aria-expanded': 'false', 'aria-controls': 'centro-notif', title: 'Notificaciones', 'aria-label': 'Notificaciones' }, ico('campana'), contador);
  const botonNoMolestar = h('button', { type: 'button', class: 'notif-btn', 'aria-pressed': 'false', onclick: () => fijarNoMolestar(!S.dnd) }, ico('w-luna'), h('span', { texto: 'No molestar' }));
  const botonLimpiar = h('button', { type: 'button', class: 'notif-btn', onclick: () => limpiar() }, h('span', { texto: 'Limpiar todo' }));
  const cuerpo = h('div', { class: 'notif-lista' });
  const centro = h('div', { id: 'centro-notif', class: 'centro-notif', role: 'dialog', 'aria-label': 'Centro de notificaciones', hidden: true },
    h('header', { class: 'notif-cab' }, h('strong', { texto: 'Notificaciones' }), h('div', { class: 'notif-acciones' }, botonNoMolestar, botonLimpiar)), cuerpo);
  const emergentes = h('div', { id: 'toasts', class: 'toasts', 'aria-live': 'polite', 'aria-atomic': 'false' });
  const contenedor = h('div', { class: 'notif' }, campana, centro);
  $('#btn-bloquear').before(contenedor);
  document.body.append(emergentes);

  const sinLeer = () => S.lista.filter(i => i.seq > S.leido).length;

  // El aviso de contraseña de fábrica era texto: ahora es accionable y abre Ajustes en Bloqueo.
  const avisoClave = i => i.app === 'Seguridad' && /contrase/i.test((i.titulo || '') + ' ' + (i.cuerpo || ''));
  function abrirAjustesClave() {
    cerrar(false);
    limpiarEmergentes();
    document.dispatchEvent(new CustomEvent('solh:abrir', { detail: { id: 'ajustes', seccion: 'seguridad' } }));
  }
  function textoNotificacion(i, alAbrir) {
    const captura = i.app === 'Capturas' && i.titulo === 'Captura guardada';
    const carpetaDescarga = i.carpeta_descarga;
    const abrible = captura || carpetaDescarga || avisoClave(i);
    function abrirCarpeta(carpeta) {
      alAbrir?.();
      cerrar(false);
      document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: carpeta }));
    }
    async function abrir() {
      if (carpetaDescarga) { abrirCarpeta(carpetaDescarga); return; }
      if (!captura) { alAbrir?.(); abrirAjustesClave(); return; }
      try {
        const { carpeta } = await api('/api/capturas/carpeta');
        abrirCarpeta(carpeta);
      } catch (error) {
        console.error('No se pudo abrir la carpeta de capturas:', error);
      }
    }
    return h('div', {
      class: 'notif-texto' + (abrible ? ' notif-abrir' : ''),
      role: abrible ? 'button' : null,
      tabindex: abrible ? '0' : null,
      title: carpetaDescarga ? 'Abrir carpeta de descarga en Archivos' : captura ? 'Abrir Capturas de pantalla en Archivos' : abrible ? 'Cambiar contraseña: abre Ajustes → Bloqueo' : null,
      onclick: abrible ? abrir : null,
      onkeydown: abrible ? e => {
        if (e.key !== 'Enter' && e.key !== ' ') return;
        e.preventDefault();
        abrir();
      } : null,
    },
      h('div', { class: 'notif-meta' }, h('span', { texto: i.app }), h('time', { texto: hace(Date.now() - i.t) })),
      h('div', { class: 'notif-titulo', texto: i.titulo }),
      i.cuerpo ? h('div', { class: 'notif-cuerpo', texto: i.cuerpo }) : null);
  }

  function pintar() {
    const n = S.abierto ? 0 : sinLeer();
    contador.hidden = n === 0;
    contador.textContent = n > 9 ? '9+' : String(n);
    cambiarIco(campana.querySelector('svg'), S.dnd ? 'campana-no' : 'campana');
    campana.title = !S.disponible ? 'Notificaciones: servicio no disponible' : S.dnd ? 'Notificaciones (No molestar activado)' : 'Notificaciones';
    campana.setAttribute('aria-label', `${campana.title}${n ? `, ${n} sin leer` : ''}`);
    campana.classList.toggle('apagada', !S.disponible);
    botonNoMolestar.setAttribute('aria-pressed', String(S.dnd));
    botonNoMolestar.classList.toggle('activo', S.dnd);
    botonLimpiar.disabled = !S.lista.length;
    if (S.abierto) pintarLista();
  }

  function pintarLista() {
    if (!S.lista.length) {
      cuerpo.replaceChildren(h('p', { class: 'notif-vacia', texto: S.disponible ? 'No hay notificaciones.' : 'El servicio de notificaciones no está activo.' }));
      return;
    }
    cuerpo.replaceChildren(...S.lista.map(i => h('article', { class: 'notif-item' + (i.urgencia === 2 ? ' critica' : '') },
      textoNotificacion(i),
      h('button', { type: 'button', class: 'notif-x', title: 'Descartar', 'aria-label': `Descartar: ${i.titulo}`, onclick: () => descartar(i.id) }, ico('cerrar')))));
  }

  const temporizadores = new WeakMap();
  function quitarEmergente(nodo) {
    clearTimeout(temporizadores.get(nodo));
    temporizadores.delete(nodo);
    nodo.remove();
  }
  function limpiarEmergentes() {
    for (const nodo of [...emergentes.children]) quitarEmergente(nodo);
  }
  function emergente(i) {
    if (S.abierto) return; // con el centro abierto ya se ve en la lista
    // Una notificación que reemplaza a otra no deja avisos repetidos. El id viene de fuera: se compara como texto, sin meterlo en un selector.
    const id = String(i.id);
    for (const viejo of emergentes.querySelectorAll('[data-id]')) {
      if (viejo.dataset.id === id) quitarEmergente(viejo);
    }
    const quitar = () => quitarEmergente(nodo);
    const nodo = h('div', { class: 'toast' + (i.urgencia === 2 ? ' critica' : ''), 'data-id': id, role: i.urgencia === 2 ? 'alert' : 'status' },
      textoNotificacion(i, quitar),
      h('button', { type: 'button', class: 'notif-x', title: 'Cerrar el aviso', 'aria-label': 'Cerrar el aviso', onclick: quitar }, ico('cerrar')));
    temporizadores.set(nodo, i.urgencia === 2 ? 0 : setTimeout(quitar, DURACION)); // las críticas esperan a que las cierres
    emergentes.append(nodo);
    while (emergentes.children.length > MAX_EMERGENTES) quitarEmergente(emergentes.firstElementChild);
  }

  const aplicar = r => { S.lista = r.lista ?? S.lista; if (typeof r.dnd === 'boolean') S.dnd = r.dnd; if (r.seq) S.seq = r.seq; pintar(); };
  async function accion(ruta, params) {
    try { await api('/api/notificaciones/' + ruta, { metodo: 'POST', params }); const r = await api('/api/notificaciones', { params: { desde: 0 } }); aplicar(r); }
    catch { S.disponible = false; pintar(); }
  }
  const descartar = id => accion('cerrar', { id });
  const limpiar = () => { emergentes.replaceChildren(); return accion('limpiar'); };
  const fijarNoMolestar = valor => accion('no-molestar', { valor: valor ? '1' : '0' });

  function abrir() {
    S.abierto = true; S.leido = S.seq;
    limpiarEmergentes();
    centro.hidden = false; campana.setAttribute('aria-expanded', 'true');
    pintar();
  }
  function cerrar(devolverFoco = true) {
    if (!S.abierto) return;
    S.abierto = false; centro.hidden = true; campana.setAttribute('aria-expanded', 'false');
    pintar();
    if (devolverFoco) campana.focus();
  }
  campana.addEventListener('click', () => (S.abierto ? cerrar() : abrir()));
  centro.addEventListener('keydown', e => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); cerrar(); } });
  document.addEventListener('pointerdown', e => { if (S.abierto && !e.target.closest('.notif')) cerrar(false); }, true);
  setInterval(() => { if (S.abierto) pintarLista(); }, 30000); // refresca los «hace X min»

  // Una sola petición larga: el servicio responde cuando algo cambia o a los 25 s.
  async function bucle() {
    let desde = 0, fallos = 0, primera = true;
    for (;;) {
      try {
        const r = await api('/api/notificaciones', { params: { desde, espera: 25 } });
        fallos = 0; S.disponible = true; desde = r.seq;
        aplicar(r);
        r.emergentes.forEach(emergente);
        primera = false;
      } catch {
        S.disponible = false; pintar(); desde = 0;
        await pausa(Math.min(30000, 2000 * ++fallos));
      }
    }
  }

  pintar();
  bucle();
}
