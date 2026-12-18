// Ajustes rápidos del panel. Cada sección consulta su dispositivo al abrir el centro.
import { $, h, ico } from './dom.js';
import { iniciarApariencia, fijarApariencia } from './apariencia.js';
import { montarWifi } from './wifi.js';
import { api } from './api.js';

const consultar = (seccion, opciones) => api('/api/ajustes/' + seccion, opciones);
const post = (seccion, params) => consultar(seccion, { metodo: 'POST', params });

export function iniciarCentroControl() {
  const panel = $('#centro-control');
  const boton = $('#btn-ajustes');
  const indicador = $('#indicador-red');
  async function actualizarIndicador() {
    const red = await consultar('red').catch(() => null);
    const activas = red?.interfaces?.filter(i => i.estado === 'up') ?? [];
    let icono = 'wifi-desconectado';
    let estado = red?.disponible ? 'Wi-Fi desconectado' : 'Estado de red desconocido';
    if (activas.some(i => i.tipo === 'wifi')) {
      icono = 'red';
      estado = 'Wi-Fi conectado';
    } else if (activas.some(i => i.tipo === 'ethernet')) {
      icono = 'ethernet';
      estado = 'Conexión por cable';
    }
    // Cada 5 s casi siempre es lo mismo: se escribe solo si cambió (cada escritura repinta el panel y despierta a los observadores de mutaciones).
    const titulo = 'Centro de control · ' + estado;
    if (indicador.getAttribute('href') !== '#i-' + icono) indicador.setAttribute('href', '#i-' + icono);
    if (boton.title !== titulo) { boton.title = titulo; boton.setAttribute('aria-label', titulo); }
    setTimeout(actualizarIndicador, 5000);
  }
  actualizarIndicador();
  iniciarApariencia();
  panel.addEventListener('beforetoggle', e => {
    if (e.newState !== 'open') return;
    const borde = boton.getBoundingClientRect();
    panel.style.right = Math.max(6, Math.min(innerWidth - borde.right, innerWidth - 362)) + 'px';
    panel.replaceChildren();

    function seccion(titulo, enlace, destino) {
      const cuerpo = h('div');
      panel.append(h('section', {}, h('header', {}, h('strong', { texto: titulo }), enlace ? h('button', {
        type: 'button', texto: enlace, onclick: () => {
          const abrirAjustes = () => {
            panel.hidePopover();
            document.dispatchEvent(new CustomEvent('solh:abrir', { detail: { id: 'ajustes', seccion: destino } }));
          };
          if (destino === 'red') {
            const editar = h('button', { type: 'button', class: 'cc-editar-red', texto: 'Editar', onclick: abrirAjustes });
            const vista = montarWifi({ rapida: true });
            panel.replaceChildren(vista, editar);
            vista.tabIndex = -1;
            vista.focus();
          } else abrirAjustes();
        },
      }) : null), cuerpo));
      return cuerpo;
    }
    const sonido = seccion('Sonido', 'Más ajustes…', 'sonido');
    const red = seccion('Red', 'Redes…', 'red');
    const pantalla = seccion('Pantalla', 'Pantalla…', 'pantalla');
    const apariencia = seccion('Apariencia', 'Ajustes…', 'apariencia');
    const aviso = h('p', { role: 'status', class: 'cc-aviso' });
    panel.append(aviso);

    function cargar(zona, leer) {
      zona.textContent = 'Consultando…';
      async function refrescar() {
        try { zona.replaceChildren(...await leer()); }
        catch (error) { zona.textContent = error.message; }
      }
      // Impide que dos cambios del mismo dispositivo se apliquen fuera de orden.
      async function aplicar(accion) {
        zona.inert = true;
        aviso.textContent = '';
        const etiqueta = document.activeElement?.getAttribute('aria-label');
        try { const r = await accion(); if (r?.simulado) aviso.textContent = 'Cambio simulado.'; }
        catch (error) { aviso.textContent = error.message; }
        await refrescar();
        zona.inert = false;
        if (etiqueta && panel.matches(':popover-open') && document.activeElement === document.body)
          [...zona.querySelectorAll('[aria-label]')].find(n => n.getAttribute('aria-label') === etiqueta)?.focus();
      }
      refrescar();
      return aplicar;
    }

    function rango(nombre, valor, minimo, bloqueado, cambiar) {
      const salida = h('output', { texto: valor + ' %' });
      return [h('input', { type: 'range', min: minimo, max: 100, value: valor, disabled: bloqueado,
        'aria-label': nombre, oninput: e => { salida.textContent = e.target.value + ' %'; },
        onchange: e => cambiar(e.target.value) }), salida];
    }
    const aplicarSonido = cargar(sonido, async () => {
      const s = await consultar('sonido');
      if (!s.disponible) return [s.motivo || 'Sonido no disponible.'];
      const filas = [];
      for (const [direccion, dispositivos] of [['salida', s.salidas], ['entrada', s.entradas]]) {
        const d = dispositivos.find(x => x.predeterminado) ?? dispositivos[0];
        if (!d) continue;
        const cambiar = (accion, valor) => aplicarSonido(() => post('sonido', { direccion, accion, valor }));
        const silencio = (d.silencio ? 'Activar' : 'Silenciar') + ' ' + direccion;
        filas.push(h('div', { class: 'cc-nivel' }, h('button', { type: 'button', title: silencio, 'aria-label': silencio,
          'aria-pressed': String(d.silencio), onclick: () => cambiar('silencio', d.silencio ? '0' : '1') }, ico(direccion === 'salida' ? 'sonido' : 'microfono')),
          ...rango('Volumen de ' + direccion, Math.min(100, d.volumen ?? 0), 0, d.volumen == null, v => cambiar('volumen', v))),
        h('div', { class: 'cc-dispositivo' }, h('select', { class: 'aj-select', 'aria-label': 'Dispositivo de ' + direccion, onchange: e => cambiar('dispositivo', e.target.value) },
          dispositivos.map(x => h('option', { value: x.nombre, selected: x.nombre === d.nombre, texto: x.descripcion || x.nombre }))), ico('chevron')));
      }
      return filas.length ? filas : ['No se detectaron dispositivos de sonido.'];
    });
    const aplicarRed = cargar(red, async () => {
      const [wifi, interfaces] = await Promise.all([consultar('wifi'), consultar('red').catch(() => ({}))]);
      const adaptadores = wifi.adaptadores ?? [];
      const actual = adaptadores.flatMap(d => d.redes).find(r => r.actual);
      const cable = interfaces.interfaces?.find(i => i.tipo === 'ethernet' && i.estado === 'up');
      const conexion = actual ? 'Wi-Fi: ' + actual.nombre : cable ? 'Ethernet · ' + cable.nombre :
        wifi.motivo || (!adaptadores.length ? 'Sin adaptador Wi-Fi' : !wifi.hardware ? 'Bloqueado por hardware' : wifi.activado ? 'Sin conexión' : 'Desactivado');
      return [h('label', { class: 'cc-red' }, ico(actual ? 'wifi' : cable ? 'ethernet' : 'wifi-desconectado'),
        h('span', {}, 'Wi-Fi', h('small', { texto: conexion })),
        h('input', { type: 'checkbox', role: 'switch', 'aria-label': 'Wi-Fi', checked: wifi.activado,
          disabled: !wifi.disponible || !wifi.hardware || !adaptadores.length, onchange: e => {
            const activo = e.target.checked;
            aplicarRed(() => consultar('wifi', { metodo: 'POST', params: { accion: 'radio' }, json: { activo } }));
          } }))];
    });
    // Aparte de `red`: `bluetoothctl` puede tardar y no debe demorar el Wi-Fi. Sin adaptador o sin BlueZ no se muestra.
    const bluetooth = h('div');
    red.after(bluetooth);
    const aplicarBluetooth = cargar(bluetooth, async () => {
      const b = await consultar('bluetooth').catch(() => ({}));
      bluetooth.hidden = !b.disponible;
      if (!b.disponible) return [];
      const conectados = b.dispositivos.filter(x => x.conectado).map(x => x.nombre).join(', ');
      return [h('label', { class: 'cc-red' }, ico('bluetooth'),
        h('span', {}, 'Bluetooth', h('small', { texto: !b.encendido ? 'Desactivado' : conectados || 'Sin dispositivos conectados' })),
        h('input', { type: 'checkbox', role: 'switch', 'aria-label': 'Bluetooth', checked: b.encendido,
          onchange: e => {
            const activo = e.target.checked ? '1' : '0';
            aplicarBluetooth(() => post('bluetooth/radio', { activo }));
          } })),
      h('button', { type: 'button', class: 'cc-bluetooth', texto: 'Dispositivos…', onclick: () => {
        panel.hidePopover();
        document.dispatchEvent(new CustomEvent('solh:abrir', { detail: { id: 'ajustes', seccion: 'bluetooth' } }));
      } })];
    });
    const aplicarBrillo = cargar(pantalla, async () => {
      const { brillo } = await consultar('pantalla');
      if (!brillo) { pantalla.parentElement.hidden = true; return []; }
      return [h('div', { class: 'cc-nivel' }, ico('ca-w-sol'),
        ...rango('Brillo', brillo.porcentaje, 5, !brillo.modificable, valor => aplicarBrillo(() => post('pantalla/brillo', { valor }))))];
    });
    const tema = h('button', { type: 'button', class: 'cc-tema', onclick: () => {
      const nuevo = { oscuro: 'claro', claro: 'lh', lh: 'oscuro' }[document.documentElement.dataset.tema] ?? 'claro';
      fijarApariencia('tema', nuevo);
      pintarTema();
    } });
    function pintarTema() {
      const actual = document.documentElement.dataset.tema;
      const nombre = { oscuro: 'claro', claro: 'LH', lh: 'oscuro' }[actual] ?? 'claro';
      tema.replaceChildren(ico(actual === 'oscuro' ? 'ca-w-sol' : 'ca-w-luna'), `Cambiar a modo ${nombre}`);
    }
    pintarTema();
    apariencia.append(tema);
  });
}
