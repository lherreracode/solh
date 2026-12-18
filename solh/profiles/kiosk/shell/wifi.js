import { api } from './api.js';
import { crearDialogos } from './dialogos.js';
import { h, ico } from './dom.js';

const TIPOS = {
  abierta: 'Abierta', owe: 'Abierta cifrada (OWE)', psk: 'WPA/WPA2 personal',
  sae: 'WPA3 personal', empresa: 'WPA empresarial (PEAP)', wep: 'WEP',
};

export function montarWifi({ rapida = false } = {}) {
  const tarjetas = h('div', { class: 'wifi-tarjetas' });
  const mensaje = h('p', { class: 'aj-msg', role: 'status' });
  const seccion = h('section', { class: 'aj-grupo', 'aria-label': 'Wi-Fi' },
    h('h3', { texto: rapida ? 'Redes' : 'Wi-Fi' }), tarjetas, mensaje);
  const dialogos = crearDialogos(seccion);
  let ocupado = false;
  let estado = null;
  let interfaces = [];
  const boton = (texto, onclick, disabled = false) => h('button', { type: 'button', class: 'aj-boton', texto, onclick, disabled });
  const cambiar = (accion, datos) => api('/api/ajustes/wifi', { metodo: 'POST', params: { accion }, texto: JSON.stringify(datos) });

  async function consultar() {
    const [wifi, red] = await Promise.all([
      api('/api/ajustes/wifi').catch(error => ({ disponible: false, motivo: error.message })),
      rapida ? api('/api/ajustes/red').catch(() => null) : null,
    ]);
    estado = wifi;
    interfaces = red?.interfaces ?? [];
    pintar();
  }

  async function ejecutar(accion, datos, espera = 0) {
    if (ocupado) return;
    ocupado = true;
    mensaje.textContent = 'Aplicando…';
    try {
      const respuesta = await cambiar(accion, datos);
      // En modo de prueba la red es de ejemplo, pero cambia igual: se vuelve a consultar como en real.
      const prueba = respuesta.simulado ? 'Modo de prueba. ' : '';
      if (espera && !prueba) await new Promise(r => setTimeout(r, espera));
      await consultar();
      if (accion === 'conectar' || accion === 'perfil') {
        for (let i = 0; i < 16 && seccion.isConnected; i++) {
          const d = estado.adaptadores.find(a => a.id === datos.adaptador);
          if (!d || d.estado === 100) break;
          if (d.estado === 120) throw new Error('No se pudo conectar. Revisa la contraseña y la cobertura.');
          mensaje.textContent = 'Conectando…';
          await new Promise(r => setTimeout(r, 1000));
          await consultar();
        }
        const d = estado.adaptadores.find(a => a.id === datos.adaptador);
        mensaje.textContent = prueba + (d?.estado === 100 ? 'Conectado.' : 'La conexión todavía no está activa.');
      } else mensaje.textContent = prueba.trim();
    } catch (error) {
      mensaje.textContent = error.message;
    } finally { ocupado = false; }
  }

  async function conectar(adaptador, red) {
    if (red?.guardada) return ejecutar('perfil', { adaptador, perfil: red.guardada }, 750);
    if (red && ['abierta', 'owe'].includes(red.seguridad)) return ejecutar('conectar', { adaptador, ap: red.ap }, 750);
    const nombre = h('input', { type: 'text', class: 'aj-campo', maxlength: 32, 'aria-label': 'Nombre de la red', autocomplete: 'off' });
    const tipo = h('select', { class: 'aj-select', 'aria-label': 'Seguridad' },
      Object.entries(TIPOS).map(([valor, titulo]) => h('option', { value: valor, texto: titulo, selected: valor === (red?.seguridad || 'psk') })));
    const clave = h('input', { type: 'password', class: 'aj-campo', maxlength: 256, autocomplete: 'new-password', 'aria-label': 'Contraseña' });
    const usuario = h('input', { type: 'text', class: 'aj-campo', autocomplete: 'off', 'aria-label': 'Usuario' });
    const dominio = h('input', { type: 'text', class: 'aj-campo', autocomplete: 'off', 'aria-label': 'Dominio del certificado' });
    const etiqueta = (texto, campo) => h('label', { class: 'wifi-campo' }, texto, campo);
    const filaClave = etiqueta('Contraseña', clave);
    const datosEmpresa = h('div', {}, etiqueta('Usuario', usuario), etiqueta('Dominio del certificado', dominio));
    function cambiarTipo() {
      filaClave.hidden = ['abierta', 'owe'].includes(tipo.value);
      datosEmpresa.hidden = tipo.value !== 'empresa';
    }
    tipo.addEventListener('change', cambiarTipo);
    cambiarTipo();
    const aceptar = await dialogos.modal({
      titulo: red?.nombre || 'Conectar a una red oculta',
      icono: 'wifi', ancho: 400, pantalla: true,
      cuerpoNodo: h('div', { class: 'wifi-formulario' },
        red ? null : etiqueta('Nombre de la red', nombre),
        red ? h('p', { class: 'aj-sub', texto: TIPOS[red.seguridad] }) : etiqueta('Seguridad', tipo),
        filaClave, datosEmpresa),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Conectar', valor: true, principal: true }],
      enfocar: () => red ? clave : nombre,
    });
    if (aceptar) await ejecutar('conectar', { adaptador, ap: red?.ap, ssid: nombre.value,
      seguridad: tipo.value, clave: clave.value, identidad: usuario.value, dominio: dominio.value }, 750);
  }

  async function olvidar(adaptador, perfil) {
    const aceptar = await dialogos.confirmar('Olvidar red', `Se eliminará la configuración guardada de «${perfil.nombre}».`, [
      { texto: 'Cancelar', valor: null }, { texto: 'Olvidar', valor: true, peligro: true },
    ]);
    if (aceptar) ejecutar('olvidar', { adaptador, perfil: perfil.id });
  }

  function adaptador(d) {
    const estadoActual = d.estado === 100 ? 'Conectado' : d.estado >= 40 && d.estado <= 90 ? 'Conectando…' : 'Desconectado';
    const titulo = h('div', { class: 'wifi-fila' }, h('strong', { texto: d.nombre }), h('span', { texto: estadoActual }),
      boton('Buscar redes', () => ejecutar('scan', { adaptador: d.id }, 1400), !estado.activado || !estado.hardware),
      boton('Red oculta…', () => conectar(d.id, null), !estado.activado || !estado.hardware),
      d.estado === 100 ? boton('Desconectar', () => ejecutar('desconectar', { adaptador: d.id })) : null);
    const redes = d.redes.map(r => h('li', { class: 'wifi-fila' }, ico('wifi'),
      h('div', { class: 'wifi-nombre' }, h('strong', { texto: r.nombre }),
        h('small', { texto: `${TIPOS[r.seguridad] || r.seguridad} · ${r.senal} %${r.guardada ? ' · Guardada' : ''}` })),
      r.actual ? h('span', { class: 'aj-estado ok', texto: 'Conectada' }) : boton('Conectar', () => conectar(d.id, r)),
      !rapida && r.guardada ? boton('Olvidar…', () => olvidar(d.id, { id: r.guardada, nombre: r.nombre })) : null));
    if (rapida) {
      return h('div', { class: 'wifi-adaptador' },
        h('div', { class: 'wifi-fila' }, h('strong', { class: 'wifi-nombre', texto: 'Redes disponibles' }),
          boton('Buscar redes', () => ejecutar('scan', { adaptador: d.id }, 1400))),
        redes.length ? h('ul', { class: 'wifi-lista' }, redes) : h('p', { texto: 'No se detectaron redes.' }));
    }
    const perfiles = d.perfiles.map(p => h('li', { class: 'wifi-fila' },
      h('span', { class: 'wifi-nombre', texto: p.nombre }),
      boton('Conectar', () => ejecutar('perfil', { adaptador: d.id, perfil: p.id }, 750), !p.disponible || !estado.activado),
      boton('Olvidar…', () => olvidar(d.id, p))));
    return h('div', { class: 'wifi-adaptador' }, titulo,
      redes.length ? h('ul', { class: 'wifi-lista' }, redes) : h('p', { class: 'aj-sub', texto: estado.activado ? 'No se ven redes. Prueba buscar de nuevo.' : 'El Wi-Fi está apagado.' }),
      perfiles.length ? h('details', {}, h('summary', { texto: 'Redes guardadas' }), h('ul', { class: 'wifi-lista' }, perfiles)) : null);
  }

  function detalles(interfaz, red) {
    const filas = [
      ['Interfaz', interfaz.nombre], ['Dirección IPv4', interfaz.ipv4?.join(', ')],
      ['Puerta de enlace', interfaz.puerta_enlace], ['Dirección MAC', interfaz.mac],
      ['Seguridad', red && (TIPOS[red.seguridad] || red.seguridad)],
      ['Señal', red && red.senal != null && red.senal + ' %'],
      ['Frecuencia', red?.frecuencia && red.frecuencia + ' MHz'],
    ];
    return h('div', { class: 'cc-conexion' },
      h('strong', { texto: red?.nombre || (interfaz.tipo === 'ethernet' ? 'Ethernet' : 'Wi-Fi conectado') }),
      h('dl', {}, filas.filter(([, valor]) => valor).flatMap(([nombre, valor]) =>
        [h('dt', { texto: nombre }), h('dd', { texto: valor })])));
  }

  function pintar() {
    if (rapida) {
      const activos = estado.adaptadores?.filter(d => d.estado === 100) ?? [];
      const conexiones = activos.map(d => detalles(interfaces.find(i => i.nombre === d.nombre) ?? d,
        d.redes.find(r => r.actual)));
      conexiones.push(...interfaces.filter(i => i.tipo === 'ethernet' && i.estado === 'up').map(i => detalles(i)));
      tarjetas.replaceChildren(...conexiones);
      if (activos.length) return;
      if (estado.disponible && estado.adaptadores.length && estado.activado && estado.hardware) {
        tarjetas.append(...estado.adaptadores.map(adaptador));
        return;
      }
      if (estado.adaptadores?.length && (!estado.activado || !estado.hardware)) {
        tarjetas.append(estado.hardware ? boton('Activar Wi-Fi', () => ejecutar('radio', { activo: true }, 450)) :
          h('p', { texto: 'El adaptador está bloqueado por hardware.' }));
        return;
      }
      if (conexiones.length && !estado.adaptadores?.length) return;
    }
    if (!estado.disponible) {
      tarjetas.replaceChildren(h('p', { class: 'aj-aviso', texto: 'Wi-Fi no disponible. ' + estado.motivo }),
        boton('Reintentar', () => consultar().catch(error => { mensaje.textContent = error.message; })));
      return;
    }
    if (!estado.adaptadores.length) {
      tarjetas.replaceChildren(h('p', { class: 'aj-sub', texto: 'No se detectó un adaptador Wi-Fi. La red virtual de QEMU aparece como Ethernet.' }),
        boton('Buscar adaptadores', () => consultar().catch(error => { mensaje.textContent = error.message; })));
      return;
    }
    tarjetas.replaceChildren(h('div', { class: 'wifi-fila' }, h('span', { class: 'wifi-nombre', texto:
      !estado.hardware ? 'El adaptador está bloqueado por hardware.' : estado.activado ? 'Wi-Fi activado' : 'Wi-Fi desactivado' }),
      boton(estado.activado ? 'Desactivar' : 'Activar', () => ejecutar('radio', { activo: !estado.activado }, 450), !estado.hardware)),
      ...estado.adaptadores.map(adaptador));
  }
  tarjetas.append(h('p', { class: 'aj-sub', texto: 'Buscando adaptadores…' }));
  consultar().catch(error => { estado = { disponible: false, motivo: error.message }; pintar(); });
  return seccion;
}
