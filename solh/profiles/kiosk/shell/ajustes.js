// Ajustes del sistema: hora, teclado, pantalla y red. Cada sección pide sus datos al servicio y dice con claridad
// cuando algo no está disponible; no se inventa ningún estado.
import { api } from './api.js';
import { pintarApariencia } from './apariencia.js';
import { montarWifi } from './wifi.js';
import { bloquearSesion } from './bloqueo.js';
import { h, ico, horaHs } from './dom.js';
import { crearDialogos } from './dialogos.js';
import { copiarTexto, montar as montarDiagnostico } from './diagnostico.js';

const SECCIONES = [
  { id: 'apariencia', nombre: 'Apariencia', icono: 'escritorio', pintar: cuerpo => pintarApariencia(cuerpo, alCerrarSeccion) },
  { id: 'red', nombre: 'Red', icono: 'red', pintar: pintarRed },
  { id: 'bluetooth', nombre: 'Bluetooth', icono: 'bluetooth', pintar: pintarBluetooth },
  { id: 'sonido', nombre: 'Sonido', icono: 'sonido', pintar: pintarSonido },
  { id: 'pantalla', nombre: 'Pantalla', icono: 'escritorio', pintar: pintarPantalla },
  { id: 'teclado', nombre: 'Teclado', icono: 'teclado', pintar: pintarTeclado },
  { id: 'hora', nombre: 'Fecha y hora', icono: 'reloj', pintar: pintarHora },
  { id: 'drivers', nombre: 'Drivers', icono: 'cpu', pintar: pintarDrivers },
  { id: 'diagnostico', nombre: 'Diagnóstico', icono: 'diagnostico', pintar: pintarDiagnostico },
  { id: 'impresoras', nombre: 'Impresoras', icono: 'impresora', pintar: pintarImpresoras },
  { id: 'energia', nombre: 'Energía', icono: 'bat', pintar: pintarEnergia },
  { id: 'seguridad', nombre: 'Bloqueo', icono: 'candado', pintar: pintarBloqueo },
  { id: 'equipos', nombre: 'Equipos enlazados', icono: 'equipos', pintar: pintarEquipos },
];

let limpiar = []; // temporizadores de la sección abierta
let irA = () => {}; // abre otra sección (la fija `montar`)
const alCerrarSeccion = f => limpiar.push(f);
function soltar() { limpiar.forEach(f => f()); limpiar = []; }

const msg = () => h('p', { class: 'aj-msg', role: 'status' });
function decir(nodo, texto, tipo = '') { nodo.className = 'aj-msg' + (tipo ? ' ' + tipo : ''); nodo.textContent = texto; }
const fila = (titulo, descripcion, ...controles) => h('div', { class: 'aj-fila' }, h('span', {}, titulo, descripcion ? h('small', { texto: descripcion }) : null), h('div', { class: 'aj-control' }, ...controles));
const grupo = (titulo, ...filas) => h('section', { class: 'aj-grupo' }, titulo ? h('h3', { texto: titulo }) : null, ...filas);
const boton = (texto, onclick, principal = false) => h('button', { type: 'button', class: 'aj-boton' + (principal ? ' principal' : ''), onclick, texto });
const opcion = (valor, texto, elegido) => h('option', { value: valor, selected: elegido, texto });
const aviso = texto => h('p', { class: 'aj-aviso', texto });

/** Ejecuta una acción que cambia el sistema, mostrando el resultado o el error. */
async function aplicar(destino, accion, exito = 'Cambios aplicados.') {
  decir(destino, 'Aplicando…');
  try {
    const r = await accion();
    decir(destino, r?.simulado ? 'Modo de prueba: no se cambió nada en el sistema.' : exito, 'ok');
    return true;
  } catch (e) {
    decir(destino, e.message, 'error');
    return false;
  }
}
const post = (ruta, params) => api(ruta, { metodo: 'POST', params });

// ---------------- Equipos enlazados ----------------
// Unir dos equipos SOLH de la misma red: uno genera un código de 5 cifras y el otro escanea la red, elige ese equipo y lo escribe (3 errores y el
// código se cierra). Ningún puerto se abre hasta generar un código, y el de mouse y
// teclado solo para la IP del otro equipo (ver solhd/src/enlace/).
const LADOS = [['derecha', 'A la derecha'], ['izquierda', 'A la izquierda'], ['arriba', 'Arriba'], ['abajo', 'Abajo']];

async function pintarEquipos(cuerpo) {
  const caja = h('div');
  cuerpo.append(caja);
  let espera = null; // consulta periódica mientras el código está a la vista
  const parar = () => { clearInterval(espera); espera = null; };
  alCerrarSeccion(parar);
  const campoClave = etiqueta => h('input', { class: 'aj-campo', type: 'password', autocomplete: 'current-password', spellcheck: 'false', 'aria-label': etiqueta });
  const enviar = (ruta, datos) => api(ruta, { metodo: 'POST', texto: JSON.stringify(datos ?? {}) });

  async function repintar(aviso_ = '') {
    parar();
    let d;
    try { d = await api('/api/enlace'); } catch (e) { caja.replaceChildren(aviso('No se pudo leer el estado: ' + e.message)); return; }
    const mensaje = msg();
    caja.replaceChildren();
    if (!d.huella) caja.append(aviso('Este equipo todavía no tiene su certificado de mouse y teclado (Lan Mouse no arrancó). Sin él no se puede unir.'));
    if (d.equipo) pintarEnlazado(d.equipo, mensaje);
    else if (d.esperando) pintarEsperando(d.esperando, mensaje);
    else pintarSinEnlace(mensaje);
    caja.append(mensaje);
    const problema = aviso_ || d.aviso;
    if (problema) decir(mensaje, problema, 'error');
  }

  function pintarEnlazado(e, mensaje) {
    const lado = LADOS.find(([v]) => v === e.lado)?.[1] ?? e.lado;
    const quitar = boton('Desenlazar', async () => {
      quitar.disabled = true;
      decir(mensaje, 'Cerrando los puertos…');
      try { await enviar('/api/enlace/olvidar'); await repintar(); decir(caja.querySelector('.aj-msg'), 'Equipo desenlazado. Desenlázalo también desde el otro equipo.', 'ok'); }
      catch (err) { decir(mensaje, err.message, 'error'); quitar.disabled = false; }
    });
    caja.append(grupo('Equipo enlazado',
      fila(e.nombre, `IP ${e.ip}`, h('span', { class: 'aj-dato', texto: lado })),
      fila('Desenlazar', 'Cierra los puertos que se abrieron para este equipo y lo olvida.', quitar)));
    caja.append(grupo('Mouse y teclado', filaMouse(e, mensaje)));
    caja.append(grupo('Carpeta compartida', filaCarpeta(e, mensaje), filaUsar(e, mensaje)));
  }

  // Mouse y teclado compartidos (Lan Mouse): se llevan al otro equipo con el puntero en el borde del lado elegido. Apagarlo cierra el puerto.
  function filaMouse(e, mensaje) {
    const titulo = 'Compartir mouse y teclado';
    if (e.mouse) {
      const apagar = boton('Apagar', async () => {
        apagar.disabled = true;
        decir(mensaje, 'Cerrando el puerto…');
        try { await enviar('/api/enlace/mouse', { activar: false }); await repintar(); decir(caja.querySelector('.aj-msg'), 'Mouse y teclado dejaron de compartirse.', 'ok'); }
        catch (err) { decir(mensaje, err.message, 'error'); apagar.disabled = false; }
      });
      return fila(titulo, `Lleva el puntero al borde de la pantalla (${LADOS.find(([v]) => v === e.lado)?.[1] ?? e.lado}) y el mouse y el teclado pasan a «${e.nombre}».`, apagar);
    }
    const clave = campoClave('Contraseña para encender el mouse y teclado');
    const encender = boton('Encender', async () => {
      if (!clave.value) { decir(mensaje, 'Escribe tu contraseña.', 'error'); return clave.focus(); }
      encender.disabled = true;
      decir(mensaje, 'Abriendo el puerto…');
      try {
        const r = await enviar('/api/enlace/mouse', { activar: true, clave: clave.value });
        await repintar();
        decir(caja.querySelector('.aj-msg'), r.simulado ? 'Modo de prueba: no se abrió ningún puerto.' : 'Mouse y teclado compartidos con «' + e.nombre + '».', 'ok');
      } catch (err) { decir(mensaje, err.message, 'error'); encender.disabled = false; }
    }, true);
    return fila(titulo, `Apagado: el puerto está cerrado. Al encenderlo, el puntero pasa a «${e.nombre}» por el borde de la pantalla.`, clave, encender);
  }

  // Ofrecer ~/Compartido al equipo enlazado: entra como «solh-compartido», solo por SFTP, solo desde su IP y sin ver nada fuera de esa carpeta.
  function filaCarpeta(e, mensaje) {
    const titulo = 'Ofrecer mi carpeta';
    if (!e.carpeta_disponible) {
      return fila(titulo, 'Este enlace es anterior a la carpeta compartida: desenlaza los equipos y vuelve a enlazarlos.', h('span', { class: 'aj-dato', texto: 'No disponible' }));
    }
    if (e.ofrece) {
      const dejar = boton('Dejar de ofrecer', async () => {
        dejar.disabled = true;
        decir(mensaje, 'Cerrando la carpeta…');
        try { await enviar('/api/enlace/carpeta', { ofrecer: false }); await repintar(); decir(caja.querySelector('.aj-msg'), 'La carpeta ya no se ofrece.', 'ok'); }
        catch (err) { decir(mensaje, err.message, 'error'); dejar.disabled = false; }
      });
      return fila(titulo, `«${e.nombre}» puede abrir y cambiar lo que hay en Compartido (en tu carpeta personal).`, dejar);
    }
    const clave = campoClave('Contraseña para ofrecer la carpeta');
    const ofrecer = boton('Ofrecer', async () => {
      if (!clave.value) { decir(mensaje, 'Escribe tu contraseña.', 'error'); return clave.focus(); }
      ofrecer.disabled = true;
      decir(mensaje, 'Abriendo la carpeta…');
      try {
        const r = await enviar('/api/enlace/carpeta', { ofrecer: true, clave: clave.value });
        await repintar();
        decir(caja.querySelector('.aj-msg'), r.simulado ? 'Modo de prueba: no se abrió ningún puerto.' : `«${e.nombre}» ya puede abrir tu carpeta Compartido.`, 'ok');
      } catch (err) { decir(mensaje, err.message, 'error'); ofrecer.disabled = false; }
    }, true);
    return fila(titulo, `Deja que «${e.nombre}» abra y cambie lo que hay en Compartido, y nada más. Abre SSH solo para su IP.`, clave, ofrecer);
  }

  // Usar la carpeta del otro equipo: `solh-sesion carpeta-otro` la monta en ~/Equipos/<nombre> y Archivos la lista en Lugares. No pide contraseña.
  function filaUsar(e, mensaje) {
    const titulo = 'Usar su carpeta';
    if (!e.carpeta_del_otro) {
      return fila(titulo, 'Este enlace no trae lo necesario para usar la carpeta del otro equipo: desenlaza los equipos y vuelve a enlazarlos.', h('span', { class: 'aj-dato', texto: 'No disponible' }));
    }
    if (e.usa) {
      const dejar = boton('Dejar de usar', async () => {
        dejar.disabled = true;
        decir(mensaje, 'Soltando la carpeta…');
        try { await enviar('/api/enlace/usar', { usar: false }); await repintar(); decir(caja.querySelector('.aj-msg'), 'La carpeta del otro equipo ya no se usa.', 'ok'); }
        catch (err) { decir(mensaje, err.message, 'error'); dejar.disabled = false; }
      });
      return fila(titulo, `La carpeta de «${e.nombre}» aparece en Archivos → Lugares (Equipos/${e.nombre}).`, dejar);
    }
    const usar = boton('Usar', async () => {
      usar.disabled = true;
      decir(mensaje, 'Activando…');
      try { await enviar('/api/enlace/usar', { usar: true }); await repintar(); decir(caja.querySelector('.aj-msg'), `La carpeta de «${e.nombre}» aparecerá en Archivos → Lugares en unos segundos.`, 'ok'); }
      catch (err) { decir(mensaje, err.message, 'error'); usar.disabled = false; }
    }, true);
    return fila(titulo, `La carpeta de «${e.nombre}» aparece en Archivos → Lugares (Equipos/${e.nombre}), si el otro equipo la ofrece.`, usar);
  }

  function pintarEsperando(esp, mensaje) {
    const texto = h('pre', { class: 'aj-token', tabindex: '0', 'aria-label': 'Código de unión', texto: esp.codigo });
    const resta = h('span', { class: 'aj-dato' });
    let segundos = esp.vence_en;
    const mostrar = () => { resta.textContent = `Vence en ${Math.floor(segundos / 60)}:${String(segundos % 60).padStart(2, '0')}`; };
    mostrar();
    const copiar = boton('Copiar', async () => decir(mensaje, await copiarTexto(esp.codigo) ? 'Código copiado.' : 'No se pudo copiar: selecciónalo y cópialo a mano.', 'ok'));
    const cancelar = boton('Cancelar', async () => {
      cancelar.disabled = true;
      try { await enviar('/api/enlace/cancelar'); await repintar(); } catch (err) { decir(mensaje, err.message, 'error'); cancelar.disabled = false; }
    });
    const filaToken = fila('Código', 'Escríbelo en Ajustes → Equipos enlazados del otro equipo, después de escanear. Sirve una sola vez y se cierra tras 3 errores.', texto, copiar);
    filaToken.classList.add('aj-fila-token');
    caja.append(grupo('Esperando al otro equipo',
      filaToken,
      fila('Tiempo', 'Mientras tanto, el puerto de unión queda abierto solo para tu red local.', resta, cancelar)));
    let vueltas = 0;
    espera = setInterval(async () => {
      segundos = Math.max(0, segundos - 1);
      mostrar();
      // Cada 3 s se pregunta si el otro equipo ya se unió (o si venció).
      if (++vueltas % 3) return;
      try {
        const d = await api('/api/enlace');
        if (d.equipo || !d.esperando) await repintar(d.equipo ? '' : (d.aviso || ''));
        if (d.equipo) decir(caja.querySelector('.aj-msg'), `Enlazado con «${d.equipo.nombre}».`, 'ok');
      } catch { /* se reintenta en la próxima vuelta */ }
    }, 1000);
  }

  function pintarSinEnlace(mensaje) {
    const claveA = campoClave('Contraseña para generar el código');
    const generar = boton('Generar código', async () => {
      if (!claveA.value) { decir(mensaje, 'Escribe tu contraseña.', 'error'); return claveA.focus(); }
      generar.disabled = true;
      decir(mensaje, 'Abriendo el puerto de unión…');
      try { await enviar('/api/enlace/token', { clave: claveA.value }); await repintar(); }
      catch (err) { decir(mensaje, err.message, 'error'); generar.disabled = false; }
    }, true);

    // El otro equipo se busca en la red: solo aparecen los que están esperando una unión (tienen un código generado).
    const equipo = h('select', { class: 'aj-select', 'aria-label': 'Equipo encontrado' }, opcion('', 'Escanea para buscar', true));
    const escanear = boton('Escanear', async () => {
      escanear.disabled = true;
      decir(mensaje, 'Buscando equipos en tu red…');
      try {
        const r = await enviar('/api/enlace/buscar');
        equipo.replaceChildren(...(r.equipos.length
          ? r.equipos.map((e, i) => opcion(e.ip, `${e.nombre} (${e.ip})`, i === 0))
          : [opcion('', 'No se encontró ninguno', true)]));
        decir(mensaje, r.equipos.length ? `Se encontró ${r.equipos.length === 1 ? '1 equipo' : r.equipos.length + ' equipos'}.` : 'No hay equipos esperando una unión. En el otro equipo, genera el código primero.', r.equipos.length ? 'ok' : 'error');
      } catch (err) { decir(mensaje, err.message, 'error'); }
      escanear.disabled = false;
    });
    const codigo = h('input', { class: 'aj-campo', type: 'text', inputmode: 'numeric', maxlength: '5', spellcheck: 'false', autocomplete: 'off', placeholder: '00000', 'aria-label': 'Código de 5 cifras del otro equipo' });
    codigo.addEventListener('input', () => { codigo.value = codigo.value.replace(/\D/g, '').slice(0, 5); });
    const lado = h('select', { class: 'aj-select', 'aria-label': 'Dónde está el otro equipo' }, ...LADOS.map(([v, t]) => opcion(v, t, v === 'derecha')));
    const claveB = campoClave('Contraseña para unir');
    const unir = boton('Unir', async () => {
      if (!equipo.value) { decir(mensaje, 'Escanea y elige el equipo al que te quieres unir.', 'error'); return escanear.focus(); }
      if (!/^\d{5}$/.test(codigo.value)) { decir(mensaje, 'Escribe el código de 5 cifras que muestra el otro equipo.', 'error'); return codigo.focus(); }
      if (!claveB.value) { decir(mensaje, 'Escribe tu contraseña.', 'error'); return claveB.focus(); }
      unir.disabled = true;
      decir(mensaje, 'Uniendo…');
      try {
        const r = await enviar('/api/enlace/unir', { ip: equipo.value, codigo: codigo.value, lado: lado.value, clave: claveB.value });
        await repintar();
        decir(caja.querySelector('.aj-msg'), r.simulado ? 'Modo de prueba: no se abrió ningún puerto.' : `Enlazado con «${r.equipo.nombre}».`, 'ok');
      } catch (err) { codigo.value = ''; decir(mensaje, err.message, 'error'); unir.disabled = false; codigo.focus(); }
    }, true);

    const campo = (id, etiqueta, control, ...acciones) => {
      control.id = `aj-enlace-${id}`;
      control.removeAttribute('aria-label');
      return h('div', { class: 'aj-enlace-campo' },
        h('label', { for: control.id, texto: etiqueta }),
        h('div', { class: 'aj-enlace-controles' }, control, ...acciones));
    };
    const tarjeta = (rotulo, titulo, descripcion, ...campos) => h('section', { class: 'aj-enlace-tarjeta' },
      h('header', {},
        h('span', { class: 'aj-enlace-rol', texto: rotulo }),
        h('h3', { texto: titulo }),
        h('p', { texto: descripcion })),
      ...campos);
    codigo.classList.add('aj-enlace-codigo');

    caja.append(h('div', { class: 'aj-enlace-panel' },
      h('h2', { texto: 'Equipos enlazados' }),
      h('p', { class: 'aj-sub', texto: 'Elige qué hacer en esta PC. Ambos equipos deben estar en la misma red local.' }),
      h('div', { class: 'aj-enlace-tarjetas' },
        tarjeta('En esta PC', 'Generar un código',
          'Comparte el código con la otra PC. Dura 10 minutos, sirve una sola vez y solo abre el puerto de unión en tu red local.',
          campo('clave-generar', 'Tu contraseña', claveA, generar)),
        tarjeta('Con un código existente', 'Usar el código de otra PC',
          'Escanea la red y selecciona el equipo que generó el código.',
          campo('equipo', 'Equipo encontrado', equipo, escanear),
          campo('codigo', 'Código de 5 cifras', codigo),
          campo('lado', 'Ubicación del otro equipo', lado),
          h('p', { class: 'aj-enlace-ayuda', texto: 'Elige por qué borde de tu pantalla pasará el puntero al otro equipo.' }),
          campo('clave-unir', 'Tu contraseña', claveB, unir),
          h('p', { class: 'aj-enlace-ayuda', texto: 'El puerto de mouse y teclado se abre solo para el otro equipo.' })))));
  }

  await repintar();
}

// ---------------- Fecha y hora ----------------
async function pintarHora(cuerpo) {
  const d = await api('/api/ajustes/hora');
  if (!d.disponible) return cuerpo.append(aviso('Fecha y hora no disponible: ' + d.motivo));
  const mensaje = msg();
  const reloj = h('div', { class: 'aj-reloj' });
  const fechaLarga = new Intl.DateTimeFormat('es', { dateStyle: 'full' });
  const tick = () => { const n = new Date(); reloj.textContent = `${fechaLarga.format(n)}, ${horaHs(n, true)}`; };
  tick();
  const t = setInterval(tick, 1000);
  alCerrarSeccion(() => clearInterval(t));

  const zona = h('input', { class: 'aj-campo', list: 'aj-zonas', value: d.zona, 'aria-label': 'Zona horaria', placeholder: 'Continente/Ciudad', spellcheck: 'false' });
  const lista = h('datalist', { id: 'aj-zonas' });
  api('/api/ajustes/hora/zonas').then(z => { if (z.disponible) lista.append(...z.zonas.map(x => h('option', { value: x }))); }).catch(() => {});
  const bZona = boton('Aplicar', () => aplicar(mensaje, () => post('/api/ajustes/hora/zona', { zona: zona.value.trim() }), 'Zona horaria cambiada.'));

  const ntp = h('button', { type: 'button', class: 'aj-interruptor', role: 'switch', 'aria-checked': String(d.ntp), 'aria-label': 'Hora automática', disabled: !d.puede_ntp });
  const fecha = h('input', { class: 'aj-campo', type: 'date', 'aria-label': 'Fecha', disabled: d.ntp });
  // Texto en vez de type=time: el control nativo muestra 12 h (a. m./p. m.) según el idioma del navegador.
  const horaMan = h('input', { class: 'aj-campo aj-hora', type: 'text', inputmode: 'numeric', maxlength: '8', placeholder: 'HH:MM:SS', pattern: '[0-9]{2}:[0-9]{2}(:[0-9]{2})?', 'aria-label': 'Hora (24 h)', autocomplete: 'off', disabled: d.ntp });
  const ahora = new Date();
  fecha.value = `${ahora.getFullYear()}-${String(ahora.getMonth() + 1).padStart(2, '0')}-${String(ahora.getDate()).padStart(2, '0')}`;
  horaMan.value = horaHs(ahora, true).replace(' hs', '');
  const bFecha = boton('Aplicar', () => aplicar(mensaje, () => post('/api/ajustes/hora/fecha', { fecha: fecha.value, hora: horaMan.value }), 'Fecha y hora cambiadas.'));
  bFecha.disabled = d.ntp;
  ntp.addEventListener('click', async () => {
    const nuevo = ntp.getAttribute('aria-checked') !== 'true';
    if (await aplicar(mensaje, () => post('/api/ajustes/hora/ntp', { activo: nuevo ? '1' : '0' }), nuevo ? 'Hora automática activada.' : 'Hora automática desactivada.')) {
      ntp.setAttribute('aria-checked', String(nuevo));
      fecha.disabled = horaMan.disabled = bFecha.disabled = nuevo;
    }
  });
  const estadoNtp = !d.puede_ntp ? 'No disponible: falta el servicio de sincronización.' : d.ntp ? (d.sincronizado ? 'Sincronizada con internet.' : 'Activada, aún sin sincronizar.') : 'Desactivada: la fecha y la hora se fijan a mano.';
  cuerpo.append(
    h('h2', { texto: 'Fecha y hora' }), h('p', { class: 'aj-sub', texto: 'Del sistema, no del navegador.' }), reloj,
    h('div', { style: null }, mensaje),
    grupo('Zona horaria', fila('Zona', 'Escribe para buscar, por ejemplo America/Argentina/Buenos_Aires.', zona, bZona), lista),
    grupo('Ajuste', fila('Hora automática', estadoNtp, ntp),
      fila('Fecha', d.ntp ? 'Desactiva la hora automática para fijarla a mano.' : null, fecha),
      fila('Hora', 'Formato de 24 horas, por ejemplo 14:30 o 14:30:00.', horaMan, h('span', { class: 'aj-hs', texto: 'hs' }), bFecha)));
}

// ---------------- Teclado ----------------
async function pintarTeclado(cuerpo) {
  let d = await api('/api/ajustes/teclado');
  if (!d.disponible) return cuerpo.append(aviso('Teclado no disponible: ' + d.motivo));
  const mensaje = msg();
  const layout = h('select', { class: 'aj-select', 'aria-label': 'Distribución' }, d.layouts.map(l => opcion(l.id, `${l.nombre} (${l.id})`, l.id === d.layout)));
  const variante = h('select', { class: 'aj-select', 'aria-label': 'Variante' });
  const llenar = datos => { variante.replaceChildren(opcion('', 'Estándar', datos.variante === ''), ...datos.variantes.map(v => opcion(v.id, v.nombre, v.id === datos.variante))); };
  llenar(d);
  layout.addEventListener('change', async () => {
    try { llenar({ ...(await api('/api/ajustes/teclado', { params: { layout: layout.value } })), variante: '' }); decir(mensaje, ''); }
    catch (e) { decir(mensaje, e.message, 'error'); }
  });
  const b = boton('Guardar', () => aplicar(mensaje, () => post('/api/ajustes/teclado', { layout: layout.value, variante: variante.value }), 'Teclado guardado: se aplica al volver a iniciar la sesión.'), true);
  cuerpo.append(
    h('h2', { texto: 'Teclado' }), h('p', { class: 'aj-sub', texto: `Distribución actual: ${d.layout}${d.variante ? ' (' + d.variante + ')' : ''}.` }),
    grupo('Distribución', fila('Idioma del teclado', null, layout), fila('Variante', null, variante), fila('Guardar', 'El cambio se aplica al volver a iniciar la sesión.', b)),
    mensaje);
}

// ---------------- Bloqueo de sesión ----------------
async function pintarBloqueo(cuerpo) {
  const d = await api('/api/ajustes/bloqueo');
  const mensaje = msg();
  cuerpo.append(h('h2', { texto: 'Bloqueo de sesión' }),
    h('p', { class: 'aj-sub', texto: 'El bloqueo es real: cubre la pantalla, toma el teclado y el ratón y pide la contraseña de tu usuario. No es una ventana del shell.' }));
  if (!d.disponible) { cuerpo.append(aviso('Bloqueo no disponible: ' + d.motivo)); await pintarSsh(cuerpo); return pintarClave(cuerpo, d.clave_cambiada); }
  const etiqueta = m => (m === 0 ? 'Nunca' : m === 1 ? '1 minuto' : m === 60 ? '1 hora' : `${m} minutos`);
  const tiempo = h('select', { class: 'aj-select', 'aria-label': 'Bloquear tras inactividad' }, d.opciones.map(m => opcion(String(m), etiqueta(m), m === d.minutos)));
  cuerpo.append(
    grupo('Cuándo', fila('Bloquear tras inactividad', 'También se bloquea al suspender y con Super+L o Ctrl+Alt+L.', tiempo,
      boton('Aplicar', () => aplicar(mensaje, () => post('/api/ajustes/bloqueo', { minutos: tiempo.value }), 'Guardado. Se aplica ahora y al abrir la sesión.'), true))),
    grupo('Ahora', fila('Bloquear la sesión', null, boton('Bloquear ahora', () => bloquearSesion()))),
    mensaje);
  await pintarSsh(cuerpo);
  pintarClave(cuerpo, d.clave_cambiada);
}

async function pintarSsh(cuerpo) {
  // `null`: no se pudo comprobar. Un fallo acá no debe impedir que se dibuje el resto de la sección.
  const leer = () => api('/api/ajustes/ssh').then(r => r.activo, () => null);
  let activo = await leer();
  const mensaje = msg();
  const clave = h('input', { class: 'aj-campo', type: 'password', autocomplete: 'current-password', spellcheck: 'false', 'aria-label': 'Contraseña para cambiar SSH' });
  const estado = h('span', { class: 'aj-dato' });
  const cambiar = boton('', async () => {
    if (!clave.value) { decir(mensaje, 'Escribe tu contraseña.', 'error'); return clave.focus(); }
    cambiar.disabled = true;
    decir(mensaje, 'Aplicando…');
    try {
      activo = (await api('/api/ajustes/ssh', { metodo: 'POST', texto: JSON.stringify({ activar: activo === false, clave: clave.value }) })).activo;
      clave.value = '';
      mostrar();
      decir(mensaje, activo ? 'SSH activado.' : 'SSH desactivado.', 'ok');
    } catch (e) {
      // El cambio pudo quedar a medias: se muestra el estado real.
      activo = await leer();
      mostrar();
      decir(mensaje, e.message, 'error');
    }
    cambiar.disabled = false;
  }, true);
  function mostrar() {
    estado.textContent = activo === null ? 'No se pudo comprobar' : activo ? 'Activado' : 'Desactivado';
    // Si no se sabe, solo se ofrece la acción segura.
    cambiar.textContent = activo === false ? 'Activar SSH' : 'Desactivar SSH';
  }
  mostrar();
  cuerpo.append(grupo('Acceso remoto (SSH)',
    fila('Estado', 'Permite entrar a este equipo desde otro por la red. Déjalo desactivado si no lo usas.', estado),
    fila('Contraseña', 'Se pide para cada cambio.', clave, cambiar)), mensaje);
}

/** Foto cuadrada de `lado` px (recortada del centro) como PNG en base64, para el avatar de la pantalla de contraseña. */
async function avatarDesdeArchivo(archivo, lado = 512) {
  if (!archivo.type.startsWith('image/')) throw new Error('Elige una imagen (PNG, JPG, WebP…).');
  const bmp = await createImageBitmap(archivo).catch(() => { throw new Error('No se pudo leer la imagen.'); });
  const lc = Math.min(bmp.width, bmp.height);
  const lienzo = Object.assign(document.createElement('canvas'), { width: lado, height: lado });
  lienzo.getContext('2d').drawImage(bmp, (bmp.width - lc) / 2, (bmp.height - lc) / 2, lc, lc, 0, 0, lado, lado);
  bmp.close?.();
  const blob = await new Promise(r => lienzo.toBlob(r, 'image/png'));
  if (!blob) throw new Error('No se pudo preparar la imagen.');
  const bytes = new Uint8Array(await blob.arrayBuffer());
  let bin = ''; for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(bin);
}

async function pintarAvatar(cuerpo) {
  const mensaje = msg();
  const vista = h('img', { class: 'aj-avatar-vista', alt: 'Avatar actual', width: 72, height: 72 });
  const entrada = h('input', { type: 'file', accept: 'image/*', hidden: true });
  const cambiar = boton('Cambiar avatar…', () => entrada.click(), true);
  const quitar = boton('Usar el de SOLH', async () => {
    try { await post('/api/ajustes/avatar/quitar'); decir(mensaje, 'Se usará el avatar de SOLH.', 'ok'); await refrescar(); }
    catch (e) { decir(mensaje, e.message, 'error'); }
  });
  async function refrescar() {
    const [est, img] = await Promise.all([api('/api/ajustes/avatar/estado').catch(() => ({})), api('/api/ajustes/avatar').catch(() => null)]);
    quitar.hidden = !est.personalizado;
    vista.hidden = !img;
    if (img) vista.src = 'data:image/png;base64,' + img.png;
  }
  entrada.addEventListener('change', async () => {
    const archivo = entrada.files?.[0]; entrada.value = '';
    if (!archivo) return;
    cambiar.disabled = true; decir(mensaje, 'Guardando…');
    try {
      await api('/api/ajustes/avatar', { metodo: 'POST', json: { png: await avatarDesdeArchivo(archivo) } });
      decir(mensaje, 'Avatar cambiado. Se verá la próxima vez que se bloquee la sesión.', 'ok');
      await refrescar();
    } catch (e) { decir(mensaje, e.message, 'error'); }
    cambiar.disabled = false;
  });
  cuerpo.append(h('section', { class: 'aj-clave' }, h('div', { class: 'aj-clave-form aj-avatar' },
    h('header', {}, h('h3', { texto: 'Avatar de inicio' }), h('p', { texto: 'La imagen que se ve sobre el campo de contraseña al iniciar y al bloquear la sesión.' })),
    h('div', { class: 'aj-avatar-fila' }, vista, h('div', { class: 'aj-avatar-botones' }, cambiar, quitar, entrada)),
    mensaje)));
  await refrescar();
}

function pintarClave(cuerpo, cambiada) {
  pintarAvatar(cuerpo);
  const campo = auto => h('input', { class: 'aj-campo', type: 'password', autocomplete: auto, spellcheck: 'false' });
  const actual = campo('current-password');
  const nueva = campo('new-password');
  const repetir = campo('new-password');
  const mensaje = msg();
  const cambiar = h('button', { type: 'submit', class: 'aj-boton principal', texto: 'Cambiar contraseña' });
  function error(campo, texto) {
    campo.setAttribute('aria-invalid', 'true');
    decir(mensaje, texto, 'error');
    campo.focus();
  }
  async function guardar(e) {
    e.preventDefault();
    if (cambiar.disabled) return;
    if (!actual.value) return error(actual, 'Escribe la contraseña actual.');
    if ([...nueva.value].length < 4) return error(nueva, 'La contraseña nueva debe tener al menos 4 caracteres.');
    if (nueva.value !== repetir.value) return error(repetir, 'Las contraseñas nuevas no coinciden.');
    if (nueva.value === actual.value) return error(nueva, 'Elige una contraseña distinta de la actual.');
    cambiar.disabled = true;
    decir(mensaje, 'Cambiando…');
    try {
      // La contraseña viaja en el cuerpo de la petición (nunca en la URL) y solhd la pasa a sudo por la entrada estándar.
      await api('/api/ajustes/clave', { metodo: 'POST', texto: JSON.stringify({ actual: actual.value, nueva: nueva.value }) });
      actual.value = nueva.value = repetir.value = '';
      decir(mensaje, 'Contraseña cambiada. Es la que piden el bloqueo y sudo.', 'ok');
    } catch (e) { decir(mensaje, e.message, 'error'); }
    cambiar.disabled = false;
  }
  // Sin aviso de «contraseña de fábrica»: el USB en vivo no pide contraseña y el sistema instalado ya usa la que se eligió al instalar.
  const etiqueta = (texto, entrada) => h('label', { class: 'aj-clave-campo' }, texto, entrada);
  nueva.setAttribute('aria-describedby', 'aj-clave-minimo');
  const formulario = h('form', { class: 'aj-clave-form', onsubmit: guardar, oninput: () => {
    for (const entrada of [actual, nueva, repetir]) entrada.removeAttribute('aria-invalid');
    if (!cambiar.disabled) decir(mensaje, '');
  } }, h('header', {}, h('h3', { texto: 'Contraseña de tu usuario' }),
    h('p', { texto: 'Se usa para desbloquear la sesión y autorizar acciones con sudo.' })),
    etiqueta('Contraseña actual', actual),
    h('div', { class: 'aj-clave-par' },
      h('div', {}, etiqueta('Nueva contraseña', nueva), h('small', { id: 'aj-clave-minimo', texto: 'Al menos 4 caracteres.' })),
      etiqueta('Confirmar nueva contraseña', repetir)),
    h('footer', {}, mensaje, cambiar));
  cuerpo.append(h('section', { class: 'aj-clave' }, formulario));
}

// ---------------- Drivers ----------------
// Detecta lo que el hardware de este equipo necesita (según el kernel) y marca lo que falta; «Instalar» lo hace el ayudante con privilegios y se sigue su avance.
const reinicioPendiente = new Set(); // drivers ya instalados que esperan un reinicio (mientras Ajustes siga abierto)
async function pintarDrivers(cuerpo) {
  let d = await api('/api/ajustes/drivers');
  if (!d.disponible) return cuerpo.append(aviso('Drivers no disponible: ' + d.motivo));
  const lista = h('div', { class: 'aj-drivers' });
  const mensaje = msg();
  const registro = h('pre', { class: 'aj-registro', hidden: true });
  let instalando = null, fallido = null;
  const reiniciar = async () => {
    const { confirmar } = crearDialogos(lista);
    const r = await confirmar('Reiniciar el equipo', 'Se cerrarán las aplicaciones abiertas. Guardá tu trabajo antes de reiniciar.',
      [{ texto: 'Más tarde', valor: null }, { texto: 'Reiniciar ahora', valor: 'ok', principal: true }]);
    if (r !== 'ok') return;
    try { await post('/api/sesion/reboot'); }
    catch (e) { decir(mensaje, 'No se pudo reiniciar: ' + e.message, 'error'); }
  };

  function pintarLista() {
    const faltan = d.items.filter(i => !i.instalado).length;
    const resumen = !d.items.length ? 'Este equipo no necesita drivers adicionales.'
      : faltan ? `Faltan ${faltan} de ${d.items.length}.` : 'Todos los drivers necesarios están instalados.';
    const filas = d.items.map(i => {
      if (instalando === i.id) {
        return fila(i.nombre, i.motivo, h('span', { class: 'aj-estado aj-driver-en-curso' },
          h('span', { class: 'aj-driver-giro', 'aria-hidden': 'true' }), 'Instalando…'));
      }
      if (i.instalado) return fila(i.nombre, i.motivo, h('span', { class: 'aj-estado ok', texto: 'Instalado' }));
      const b = boton(fallido === i.id ? 'Reintentar' : 'Instalar', () => instalar(i), true);
      b.disabled = Boolean(instalando || d.ocupado);
      return fila(i.nombre, `${i.motivo}. ${i.detalle}`, h('span', { class: 'aj-estado mal', texto: 'Falta' }), b);
    });
    const pendientes = reinicioPendiente.size ? fila('Falta reiniciar',
      `Para usar: ${[...reinicioPendiente].join(', ')}. Podés seguir instalando otros antes de reiniciar.`,
      boton('Reiniciar ahora', reiniciar, true)) : null;
    lista.replaceChildren(h('p', { class: 'aj-sub', role: 'status', texto: resumen }));
    if (pendientes) { pendientes.classList.add('aj-pendiente'); lista.append(pendientes); pendientes.querySelector('button').disabled = Boolean(instalando || d.ocupado); }
    if (filas.length) lista.append(grupo('Necesarios', ...filas));
    if (d.sin_controlador?.length) lista.append(grupo('Sin controlador', ...d.sin_controlador.map(n =>
      fila(n, 'El kernel no cargó ningún controlador para este dispositivo.', h('span', { class: 'aj-dato', texto: 'Sin driver' })))));
    // Chipset parts Linux does not use (shared memory, BIOS flash, AI accelerator…): listed apart, without the warning tone.
    if (d.no_necesitan?.length) lista.append(grupo('No necesitan controlador', ...d.no_necesitan.map(n =>
      fila(n, 'Componente interno que Linux no usa: es normal que no tenga controlador.', h('span', { class: 'aj-dato', texto: 'Normal' })))));
  }

  async function instalar(i) {
    if (instalando) return;
    instalando = i.id;
    fallido = null;
    pintarLista();
    registro.hidden = false;
    registro.textContent = '';
    decir(mensaje, `Instalando ${i.nombre}…`);
    try {
      const { trabajo } = await post('/api/ajustes/drivers/instalar', { id: i.id });
      let desde = 0;
      for (;;) {
        await new Promise(r => setTimeout(r, 800));
        const r = await api('/api/tienda/trabajo', { params: { id: trabajo, desde } });
        if (r.lineas.length) { registro.textContent += r.lineas.join('\n') + '\n'; registro.scrollTop = registro.scrollHeight; }
        desde = r.total;
        if (!r.fin) continue;
        if (!r.ok) throw new Error(`No se pudo instalar ${i.nombre}. Mirá el registro.`);
        break;
      }
      if (!d.simulado) {
        i.instalado = true;
        if (i.reinicio) reinicioPendiente.add(i.nombre);
      }
      const impresion = i.id === 'impresion' || i.id.startsWith('impresora-');
      const bluetooth = i.id === 'bluetooth' ? ' Después de reiniciar, emparejá tus dispositivos en Ajustes → Bluetooth.' : '';
      decir(mensaje, d.simulado ? 'Instalación simulada.' : `${i.nombre} instalado.${impresion ? ' Agregá la impresora en Ajustes → Impresoras.' : ''}${bluetooth}`, 'ok');
    } catch (e) {
      fallido = i.id;
      decir(mensaje, e.message, 'error');
    } finally {
      instalando = null;
      pintarLista();
    }
  }

  pintarLista();
  cuerpo.append(h('h2', { texto: 'Drivers' }),
    h('p', { class: 'aj-sub', texto: 'Controladores y firmware que necesita el hardware de este equipo. Instalar necesita internet y, en algunos, reiniciar.' }),
    lista, mensaje, registro);
}

// ---------------- Diagnóstico ----------------
// El informe del equipo (lo lee solhd) y la prueba de persistencia entre reinicios; el módulo dibuja el contenido y pide los datos.
async function pintarDiagnostico(cuerpo) {
  cuerpo.append(h('h2', { texto: 'Diagnóstico' }),
    h('p', { class: 'aj-sub', texto: 'Comprueba el equipo, el arranque desde USB, los discos, gráficos, red, sonido, entrada y el firmware que falta, y deja un informe para copiar.' }));
  const destino = h('div', { class: 'aj-diagnostico' });
  cuerpo.append(destino);
  await montarDiagnostico(destino);
}

// ---------------- Impresoras ----------------
// Las colas de CUPS y los dispositivos que encuentra. Si falta CUPS se manda a Drivers, que lo ofrece al detectar una impresora USB.
const ESTADO_IMPRESORA = { inactiva: ['Lista', 'ok'], imprimiendo: ['Imprimiendo', 'ok'], pausada: ['Pausada', 'mal'] };
function conexionImpresora(uri) {
  if (uri.startsWith('usb:')) return 'USB';
  if (uri.startsWith('dnssd:') || uri.startsWith('ipp')) return uri.includes('localhost') || uri.includes('USB') ? 'USB (sin driver)' : 'Sin driver (IPP)';
  return 'Red';
}
async function pintarImpresoras(cuerpo) {
  const d = await api('/api/ajustes/impresoras');
  cuerpo.append(h('h2', { texto: 'Impresoras' }));
  if (!d.disponible) {
    cuerpo.append(aviso('Impresoras no disponible: ' + d.motivo));
    if (d.falta_cups) cuerpo.append(boton('Ir a Drivers', () => irA('drivers'), true));
    return;
  }
  const mensaje = msg();
  const instaladas = h('div');
  const encontradas = h('div');
  let colas = d.colas;
  let ocupado = false;

  async function hacer(texto, accion, exito) {
    if (ocupado) return;
    ocupado = true;
    pintarColas();
    decir(mensaje, texto);
    try {
      const r = await accion();
      decir(mensaje, r?.simulado ? 'Modo de prueba: no se cambió nada en el sistema.' : exito, 'ok');
    } catch (e) { decir(mensaje, e.message, 'error'); }
    ocupado = false;
    await recargar();
  }
  const accion = (c, nombre, exito) => hacer('Aplicando…', () => post('/api/ajustes/impresoras/accion', { accion: nombre, nombre: c.nombre }), exito);
  async function quitar(c) {
    const { confirmar } = crearDialogos(instaladas);
    const r = await confirmar('Quitar impresora', `Se quitará «${c.descripcion}» y se cancelarán sus trabajos pendientes. Podés volver a agregarla después.`,
      [{ texto: 'Cancelar', valor: null }, { texto: 'Quitar', valor: 'ok', principal: true }]);
    if (r === 'ok') accion(c, 'quitar', 'Impresora quitada.');
  }
  async function recargar() {
    try { const n = await api('/api/ajustes/impresoras'); if (n.disponible) colas = n.colas; } catch { /* se queda la lista anterior */ }
    pintarColas();
  }

  function pintarColas() {
    if (!colas.length) return instaladas.replaceChildren(grupo('Instaladas', fila('Todavía no hay impresoras', 'Buscá las que están conectadas y agregalas.')));
    instaladas.replaceChildren(grupo('Instaladas', ...colas.map(c => {
      const [texto, tipo] = c.conectada === false ? ['Desconectada', 'mal'] : ESTADO_IMPRESORA[c.estado] ?? [c.estado, ''];
      const detalle = [conexionImpresora(c.uri), c.predeterminada ? 'Predeterminada' : null, c.trabajos ? `${c.trabajos} en cola` : null, c.mensaje || null].filter(Boolean).join(' · ');
      const botones = [
        boton('Imprimir prueba', () => accion(c, 'prueba', 'Página de prueba enviada.')),
        c.predeterminada ? null : boton('Predeterminada', () => accion(c, 'predeterminada', `«${c.descripcion}» es la predeterminada.`)),
        c.estado === 'pausada' ? boton('Reanudar', () => accion(c, 'reanudar', 'Impresora reanudada.'), true) : null,
        c.trabajos ? boton('Cancelar trabajos', () => accion(c, 'cancelar', 'Trabajos cancelados.')) : null,
        boton('Quitar', () => quitar(c)),
      ].filter(Boolean);
      botones.forEach(b => { b.disabled = ocupado || (c.conectada === false && b.textContent === 'Imprimir prueba'); });
      return fila(c.descripcion, detalle, h('span', { class: 'aj-estado ' + tipo, texto }), ...botones);
    })));
  }

  async function buscar() {
    const b = encontradas.querySelector('button');
    if (b) b.disabled = true;
    encontradas.replaceChildren(grupo('Conectadas', fila('Buscando impresoras…', 'Puede tardar unos segundos.')));
    let r;
    try { r = await api('/api/ajustes/impresoras/dispositivos'); }
    catch (e) { encontradas.replaceChildren(grupo('Conectadas', fila('No se pudo buscar', e.message, boton('Reintentar', buscar)))); return; }
    if (!r.dispositivos.length) {
      encontradas.replaceChildren(grupo('Conectadas', fila('No se encontró ninguna impresora', 'Comprobá que esté enchufada y encendida.', boton('Buscar de nuevo', buscar))));
      return;
    }
    encontradas.replaceChildren(grupo('Conectadas', ...r.dispositivos.map(x => {
      const nombre = x.modelo && x.modelo !== 'Unknown' ? x.modelo : x.info;
      if (x.configurada) return fila(nombre, conexionImpresora(x.uri), h('span', { class: 'aj-estado ok', texto: 'Agregada' }));
      if (!x.driver) return fila(nombre, `${conexionImpresora(x.uri)} · No hay driver instalado para este modelo.`, boton('Ir a Drivers', () => irA('drivers')));
      const agregar = boton('Agregar', () => hacer(`Agregando ${nombre}…`, async () => {
        agregar.disabled = true;
        try {
          const res = await post('/api/ajustes/impresoras/agregar', { uri: x.uri, driver: x.driver, descripcion: nombre });
          if (!res.simulado) agregar.replaceWith(h('span', { class: 'aj-estado ok', texto: 'Agregada' }));
          return res;
        } finally { agregar.disabled = false; }
      }, `«${nombre}» agregada.`), true);
      return fila(nombre, `${conexionImpresora(x.uri)} · ${x.driver_nombre || x.driver}`, agregar);
    }), fila('', null, boton('Buscar de nuevo', buscar))));
  }

  pintarColas();
  encontradas.replaceChildren(grupo('Conectadas', fila('Impresoras conectadas', 'USB o en la red. La búsqueda tarda unos segundos.', boton('Buscar impresoras', buscar, true))));
  cuerpo.append(h('p', { class: 'aj-sub', texto: 'Impresoras que se pueden usar desde el navegador y las aplicaciones. Al imprimir se usa la predeterminada.' }),
    instaladas, encontradas, mensaje);
}

// ---------------- Bluetooth ----------------
const TIPO_BT = { 'audio-headset': 'Auriculares', 'audio-headphones': 'Auriculares', 'audio-card': 'Audio', 'input-keyboard': 'Teclado', 'input-mouse': 'Mouse',
  'input-gaming': 'Control de juegos', phone: 'Teléfono', computer: 'Computadora' };

async function pintarBluetooth(cuerpo) {
  let d = await api('/api/ajustes/bluetooth');
  cuerpo.append(h('h2', { texto: 'Bluetooth' }));
  if (!d.disponible) {
    cuerpo.append(aviso('Bluetooth no disponible: ' + d.motivo));
    if (d.falta_bluez) cuerpo.append(boton('Ir a Drivers', () => irA('drivers'), true));
    return;
  }
  const mensaje = msg();
  const lista = h('div');
  let ocupado = null; // lo que se está haciendo, o null
  let abierta = true;
  alCerrarSeccion(() => { abierta = false; });

  async function recargar() {
    try {
      const n = await api('/api/ajustes/bluetooth');
      // Los que se acaban de ver y no están emparejados desaparecen de BlueZ a los 30 s: se conservan en pantalla hasta la próxima búsqueda.
      if (n.disponible) d = { ...n, dispositivos: [...n.dispositivos, ...(n.encendido ? d.dispositivos.filter(v => !v.emparejado && !n.dispositivos.some(x => x.direccion === v.direccion)) : [])] };
    } catch { /* se queda la lista anterior */ }
    pintar();
  }
  async function hacer(texto, accion, exito) {
    if (ocupado) return;
    ocupado = texto;
    pintar();
    decir(mensaje, texto);
    try {
      const r = await accion();
      decir(mensaje, r?.simulado ? 'Modo de prueba: no se cambió nada en el sistema.' : exito, 'ok');
    } catch (e) { decir(mensaje, e.message, 'error'); }
    ocupado = null;
    await recargar();
  }
  const accion = (x, nombre, texto, exito) => hacer(texto, () => post('/api/ajustes/bluetooth/accion', { accion: nombre, direccion: x.direccion }), exito);
  const emparejar = x => hacer(`Emparejando ${x.nombre}…`, async () => {
    const { trabajo, simulado } = await post('/api/ajustes/bluetooth/emparejar', { direccion: x.direccion });
    let desde = 0, ultima = '';
    while (abierta) {
      await new Promise(r => setTimeout(r, 700));
      const r = await api('/api/tienda/trabajo', { params: { id: trabajo, desde } });
      desde = r.total;
      for (const l of r.lineas) {
        const codigo = /(?:Passkey|PIN code):\s*(\w+)/.exec(l)?.[1];
        if (codigo) decir(mensaje, `Escribí ${codigo} en ${x.nombre} y apretá Intro.`);
        ultima = l;
      }
      if (!r.fin) continue;
      if (!r.ok) throw new Error(ultima || `No se pudo emparejar ${x.nombre}.`);
      x.emparejado = true;
      break;
    }
    return { simulado };
  }, `«${x.nombre}» emparejado y conectado.`);
  const buscar = () => hacer('Buscando dispositivos… (unos 10 segundos)', async () => {
    const r = await post('/api/ajustes/bluetooth/buscar');
    d = { ...d, dispositivos: r.dispositivos };
    return r;
  }, 'Búsqueda terminada.');
  async function olvidar(x) {
    const { confirmar } = crearDialogos(lista);
    const r = await confirmar('Olvidar dispositivo', `Para volver a usar «${x.nombre}» habrá que emparejarlo de nuevo.`,
      [{ texto: 'Cancelar', valor: null }, { texto: 'Olvidar', valor: 'ok', principal: true }]);
    if (r === 'ok') {
      d.dispositivos = d.dispositivos.filter(v => v !== x);
      accion(x, 'olvidar', 'Olvidando…', 'Dispositivo olvidado.');
    }
  }

  function pintar() {
    const interruptor = h('input', { type: 'checkbox', role: 'switch', 'aria-label': 'Bluetooth', checked: d.encendido, disabled: Boolean(ocupado),
      onchange: e => {
        const activo = e.target.checked;
        hacer(activo ? 'Encendiendo…' : 'Apagando…', () => post('/api/ajustes/bluetooth/radio', { activo: activo ? '1' : '0' }), activo ? 'Bluetooth encendido.' : 'Bluetooth apagado.');
      } });
    const partes = [grupo(null, fila('Bluetooth', d.encendido ? 'Encendido' : 'Apagado', interruptor))];
    if (d.encendido) {
      const filaDe = x => {
        const botones = !x.emparejado ? [boton('Emparejar', () => emparejar(x), true)] : [
          x.conectado ? boton('Desconectar', () => accion(x, 'desconectar', 'Desconectando…', 'Desconectado.'))
            : boton('Conectar', () => accion(x, 'conectar', `Conectando ${x.nombre}…`, 'Conectado.'), true),
          boton('Olvidar', () => olvidar(x)),
        ];
        botones.forEach(b => { b.disabled = Boolean(ocupado); });
        return fila(x.nombre, [TIPO_BT[x.tipo], x.direccion].filter(Boolean).join(' · '),
          x.conectado ? h('span', { class: 'aj-estado ok', texto: 'Conectado' }) : null, ...botones);
      };
      const mios = d.dispositivos.filter(x => x.emparejado);
      const otros = d.dispositivos.filter(x => !x.emparejado);
      const bBuscar = boton('Buscar dispositivos', buscar, true);
      bBuscar.disabled = Boolean(ocupado);
      partes.push(grupo('Mis dispositivos', ...(mios.length ? mios.map(filaDe) : [fila('Todavía no hay ninguno', 'Buscá un dispositivo y emparejalo.')])),
        grupo('Disponibles', ...otros.map(filaDe), fila('', 'Poné el dispositivo en modo de emparejamiento antes de buscar.', bBuscar)));
    }
    lista.replaceChildren(...partes);
  }

  pintar();
  cuerpo.append(lista, mensaje);
}

// ---------------- Pantalla ----------------
async function pintarPantalla(cuerpo) {
  const d = await api('/api/ajustes/pantalla');
  if (!d.disponible) return cuerpo.append(aviso('Pantalla no disponible: ' + d.motivo));
  cuerpo.append(h('h2', { texto: 'Pantalla' }), h('p', { class: 'aj-sub', texto: 'Los cambios piden confirmación y se deshacen solos en 10 segundos si no se confirman.' }));
  const zonaConfirma = h('div');
  cuerpo.append(zonaConfirma);
  if (!d.salidas.length) cuerpo.append(aviso('No se detectó ninguna pantalla conectada.'));
  else cuerpo.append(h('p', { class: 'aj-sub', texto: d.salidas.length === 1
    ? 'Hay 1 monitor conectado.' + (d.desconectadas?.length ? ` Salidas libres: ${d.desconectadas.join(', ')}.` : '')
    : `Hay ${d.salidas.length} monitores conectados.` }));
  const m = await api('/api/ajustes/monitores').catch(() => null);
  if (m?.disponible && m.monitores.length) cuerpo.append(distribucionPantallas(m, d.salidas, zonaConfirma));
  else for (const o of d.salidas) cuerpo.append(tarjetaPantalla(o, zonaConfirma));
  cuerpo.append(grupoBrillo(d.brillo));
}

function distribucionPantallas(m, salidas, zonaConfirma) {
  const panel = h('div', { class: 'aj-mapa-pantallas' });
  const detalle = h('div');
  const mensaje = msg();
  const ruta = '/api/ajustes/monitores/distribucion';
  let anterior = m.monitores.map(x => ({ ...x }));
  let posiciones = anterior.map(x => ({ ...x }));
  let seleccion = m.principal ?? posiciones[0].nombre;
  const serializar = lista => lista.map(x => `${x.nombre} ${x.x} ${x.y}`).join('\n');
  const aplicarDistribucion = boton('Aplicar distribución', async () => {
    const previo = serializar(anterior);
    const nuevo = serializar(posiciones);
    panel.inert = true;
    aplicarDistribucion.disabled = true;
    if (!await aplicar(mensaje, () => post(ruta, { posiciones: nuevo }), '')) {
      panel.inert = false;
      aplicarDistribucion.disabled = false;
      return;
    }
    pedirConfirmacion(zonaConfirma, mensaje, async () => {
      try { await post(ruta, { posiciones: previo }); posiciones = anterior.map(x => ({ ...x })); }
      finally { panel.inert = false; dibujar(); }
    }, async () => {
      try { await post(ruta, { posiciones: nuevo, guardar: '1' }); anterior = posiciones.map(x => ({ ...x })); }
      finally { panel.inert = false; dibujar(); }
    });
  }, true);
  function elegir(nombre) {
    seleccion = nombre;
    for (const b of panel.children) b.setAttribute('aria-pressed', String(b.dataset.salida === nombre));
    const salida = salidas.find(x => x.nombre === nombre);
    detalle.replaceChildren(...(salida ? [tarjetaPantalla(salida, zonaConfirma)] : []));
  }
  function dibujar() {
    const ancho = Math.max(...posiciones.map(x => x.x + x.ancho));
    const alto = Math.max(...posiciones.map(x => x.y + x.alto));
    const escala = Math.min(((panel.clientWidth || 480) - 48) / ancho, 174 / alto);
    panel.replaceChildren(...posiciones.map(x => {
      const monitor = salidas.find(o => o.nombre === x.nombre)?.monitor;
      const nombre = monitor?.modelo || x.nombre;
      const b = h('button', { type: 'button', class: 'aj-mapa-monitor', 'data-salida': x.nombre,
        'aria-pressed': String(seleccion === x.nombre), title: x.nombre, onclick: () => elegir(x.nombre) },
        h('strong', { texto: nombre }), h('small', { texto: `${x.ancho} × ${x.alto}${x.primario ? ' · Principal' : ''}` }));
      const ubicar = () => {
        b.style.left = `calc(50% + ${(x.x - ancho / 2) * escala}px)`;
        b.style.top = `calc(50% + ${(x.y - alto / 2) * escala}px)`;
      };
      b.style.width = `${x.ancho * escala}px`;
      b.style.height = `${x.alto * escala}px`;
      ubicar();
      if (posiciones.length < 2) return b;
      let inicio;
      b.onpointerdown = e => {
        if (e.button !== 0) return;
        elegir(x.nombre);
        inicio = { px: e.clientX, py: e.clientY, x: x.x, y: x.y };
        b.setPointerCapture(e.pointerId);
      };
      b.onpointermove = e => {
        if (!inicio) return;
        x.x = Math.round(inicio.x + (e.clientX - inicio.px) / escala);
        x.y = Math.round(inicio.y + (e.clientY - inicio.py) / escala);
        ubicar();
      };
      b.onpointercancel = () => {
        if (!inicio) return;
        ({ x: x.x, y: x.y } = inicio);
        inicio = null;
        ubicar();
      };
      b.onpointerup = () => {
        if (!inicio) return;
        const movido = x.x !== inicio.x || x.y !== inicio.y;
        const original = [inicio.x, inicio.y];
        inicio = null;
        if (!movido) return;
        // Une la pantalla al borde más cercano de otro monitor.
        const limitar = (v, min, max) => Math.max(min, Math.min(max, v));
        const candidatos = posiciones.filter(y => y !== x).flatMap(y => {
          const px = limitar(x.x, y.x - x.ancho + 1, y.x + y.ancho - 1);
          const py = limitar(x.y, y.y - x.alto + 1, y.y + y.alto - 1);
          return [[y.x - x.ancho, py], [y.x + y.ancho, py], [px, y.y - x.alto], [px, y.y + y.alto]];
        }).filter(([px, py]) => posiciones.every(y => y === x || px + x.ancho <= y.x || px >= y.x + y.ancho || py + x.alto <= y.y || py >= y.y + y.alto));
        const distancia = ([px, py]) => Math.hypot(px - x.x, py - x.y);
        candidatos.sort((a, b) => distancia(a) - distancia(b));
        [x.x, x.y] = candidatos[0] ?? original;
        const minX = Math.min(...posiciones.map(y => y.x));
        const minY = Math.min(...posiciones.map(y => y.y));
        for (const y of posiciones) { y.x -= minX; y.y -= minY; }
        dibujar();
        panel.querySelector('[aria-pressed="true"]')?.focus({ preventScroll: true });
      };
      return b;
    }));
    aplicarDistribucion.disabled = panel.inert || serializar(posiciones) === serializar(anterior);
  }
  const observador = new ResizeObserver(dibujar);
  observador.observe(panel);
  alCerrarSeccion(() => observador.disconnect());
  elegir(seleccion);
  return h('div', {}, grupo('Distribución de pantallas',
    posiciones.length > 1 ? h('p', { class: 'aj-sub', texto: 'Arrastra las pantallas para cambiar su ubicación.' }) : null,
    panel, posiciones.length > 1 ? fila('', null, aplicarDistribucion) : null, mensaje),
    posiciones.length > 1 ? grupoPrincipal(m) : null, detalle);
}

// Con varios monitores: cuál es la principal. Ahí quedan el panel, el dock y los menús; las demás muestran el fondo y las ventanas. Se aplica ya y se recuerda.
function grupoPrincipal(m) {
  const mensaje = msg();
  let principal = m.principal;
  const etiqueta = x => x ? `${x.nombre} (${x.ancho}×${x.alto})` : 'Elegir pantalla';
  const texto = h('span', { texto: etiqueta(m.monitores.find(x => x.nombre === principal)) });
  const lista = h('div', { class: 'aj-lista-pantallas', popover: 'auto', role: 'group', 'aria-label': 'Pantalla principal' });
  const elegir = h('button', { type: 'button', class: 'aj-select aj-elegir-pantalla',
    'aria-label': 'Pantalla principal: ' + texto.textContent, 'aria-expanded': 'false',
    onclick: () => {
      const rect = elegir.getBoundingClientRect();
      lista.style.width = `${rect.width}px`;
      lista.style.left = `${rect.left}px`;
      lista.style.top = `${rect.bottom + 5}px`;
      lista.togglePopover();
      if (lista.matches(':popover-open')) {
        if (lista.getBoundingClientRect().bottom > window.innerHeight - 8) {
          lista.style.top = `${Math.max(8, rect.top - lista.offsetHeight - 5)}px`;
        }
        (lista.querySelector('[aria-pressed="true"]') ?? lista.firstElementChild)?.focus();
      }
    } }, texto, ico('chevron'));
  lista.addEventListener('toggle', () => elegir.setAttribute('aria-expanded', String(lista.matches(':popover-open'))));
  lista.append(...m.monitores.map(x => h('button', {
    type: 'button', texto: etiqueta(x), 'aria-pressed': String(x.nombre === principal),
    onclick: async e => {
      const opcion = e.currentTarget;
      lista.hidePopover();
      if (x.nombre === principal) { elegir.focus(); return; }
      elegir.disabled = true;
      const ok = await aplicar(mensaje, () => post('/api/ajustes/monitores/principal', { salida: x.nombre }), 'Pantalla principal cambiada.');
      elegir.disabled = false;
      if (document.activeElement === document.body) elegir.focus();
      if (!ok) return;
      principal = x.nombre;
      texto.textContent = etiqueta(x);
      elegir.setAttribute('aria-label', 'Pantalla principal: ' + etiqueta(x));
      for (const b of lista.children) b.setAttribute('aria-pressed', String(b === opcion));
    },
  })));
  return grupo('Varias pantallas', fila('Pantalla principal', 'Ahí quedan el panel de arriba, el dock y los menús. Las otras muestran el fondo y las ventanas, y puedes llevar ventanas de una a otra con el mouse.', elegir, lista), mensaje);
}

function grupoBrillo(b) {
  if (!b) return grupo('Brillo', fila('Brillo', 'Esta pantalla no tiene brillo ajustable.', h('span', { class: 'aj-dato', texto: '—' })));
  const mensaje = msg();
  const rango = h('input', { type: 'range', class: 'aj-rango', min: '5', max: '100', value: String(b.porcentaje), 'aria-label': 'Brillo', disabled: !b.modificable });
  const valor = h('span', { class: 'aj-dato', texto: b.porcentaje + ' %' });
  let espera = null;
  rango.addEventListener('input', () => {
    valor.textContent = rango.value + ' %';
    clearTimeout(espera);
    espera = setTimeout(() => aplicar(mensaje, () => post('/api/ajustes/pantalla/brillo', { valor: rango.value }), 'Brillo cambiado.'), 250);
  });
  return h('div', {}, grupo('Brillo', fila('Brillo', b.modificable ? null : 'Se puede ver pero no cambiar: falta permiso sobre la pantalla.', rango, valor)), mensaje);
}

function tarjetaPantalla(o, zonaConfirma) {
  const mensaje = msg();
  const tamanos = [...new Map(o.modos.map(m => [`${m.ancho}x${m.alto}`, m])).values()].sort((a, b) => b.ancho * b.alto - a.ancho * a.alto);
  const actual = o.actual ?? { ancho: tamanos[0]?.ancho, alto: tamanos[0]?.alto, frecuencia: '' };
  const resolucion = h('select', { class: 'aj-select', 'aria-label': `Resolución de ${o.nombre}` },
    tamanos.map(m => opcion(`${m.ancho}x${m.alto}`, `${m.ancho} × ${m.alto}`, m.ancho === actual.ancho && m.alto === actual.alto)));
  const frecuencia = h('select', { class: 'aj-select', 'aria-label': `Frecuencia de ${o.nombre}` });
  const llenarFrecuencias = preferida => {
    const m = o.modos.find(x => `${x.ancho}x${x.alto}` === resolucion.value);
    frecuencia.replaceChildren(...(m?.frecuencias ?? []).map(f => opcion(f, `${f} Hz`, f === preferida)));
  };
  llenarFrecuencias(actual.frecuencia);
  resolucion.addEventListener('change', () => llenarFrecuencias(''));
  const rotacion = h('select', { class: 'aj-select', 'aria-label': `Orientación de ${o.nombre}` },
    [['normal', 'Normal'], ['left', 'Girada a la izquierda'], ['right', 'Girada a la derecha'], ['inverted', 'Invertida']].map(([v, t]) => opcion(v, t, v === o.rotacion)));

  const parametros = (res, fr, rot) => { const [ancho, alto] = res.split('x'); return { salida: o.nombre, ancho, alto, frecuencia: fr, rotacion: rot }; };
  const previo = { res: `${actual.ancho}x${actual.alto}`, fr: actual.frecuencia, rot: o.rotacion };
  const b = boton('Aplicar', async () => {
    const nuevo = { res: resolucion.value, fr: frecuencia.value, rot: rotacion.value };
    if (nuevo.res === previo.res && nuevo.fr === previo.fr && nuevo.rot === previo.rot) { decir(mensaje, 'Ya está así.'); return; }
    if (!(await aplicar(mensaje, () => post('/api/ajustes/pantalla', parametros(nuevo.res, nuevo.fr, nuevo.rot)), ''))) return;
    pedirConfirmacion(zonaConfirma, mensaje, () => post('/api/ajustes/pantalla', parametros(previo.res, previo.fr, previo.rot)), () => { Object.assign(previo, nuevo); });
  }, true);
  const mon = o.monitor;
  const modelo = mon ? [mon.fabricante, mon.modelo].filter(Boolean).join(' ') : '';
  const datos = [
    fila('Salida', 'Conector de la placa de video', h('span', { class: 'aj-dato', texto: o.nombre })),
    o.tarjeta ? fila('Placa de video', null, h('span', { class: 'aj-dato', texto: o.tarjeta })) : null,
    fila('Monitor', mon ? null : 'No informa su modelo (pantalla virtual o sin datos EDID).', h('span', { class: 'aj-dato', texto: modelo || '—' })),
    mon?.pulgadas ? fila('Tamaño', o.mm?.[0] ? `${o.mm[0]} × ${o.mm[1]} mm` : null, h('span', { class: 'aj-dato', texto: `${mon.pulgadas}″` })) : null,
    mon?.serie ? fila('Número de serie', mon.anio ? `Fabricado en ${mon.anio}` : null, h('span', { class: 'aj-dato', texto: mon.serie })) : null,
  ].filter(Boolean);
  return grupo(`${o.nombre}`, ...datos, fila('Resolución', null, resolucion), fila('Frecuencia', null, frecuencia), fila('Orientación', null, rotacion), h('div', { class: 'aj-fila' }, h('span', {}, mensaje), h('div', { class: 'aj-control' }, b)));
}

/** Cuenta atrás de 10 s: si no se confirma, se vuelve a la configuración anterior. */
function pedirConfirmacion(zona, mensaje, revertir, conservar) {
  let restante = 10;
  const texto = h('span', { role: 'alert' });
  const pintar = () => { texto.textContent = `¿Conservar este cambio? Se deshace solo en ${restante} s.`; };
  pintar();
  const terminar = () => { restante = 0; clearInterval(t); zona.replaceChildren(); };
  const t = setInterval(async () => {
    restante--;
    if (restante > 0) { pintar(); return; }
    terminar();
    try { await revertir(); decir(mensaje, 'No se confirmó: se volvió a la configuración anterior.', 'error'); }
    catch (e) { decir(mensaje, 'No se pudo volver atrás: ' + e.message, 'error'); }
  }, 1000);
  alCerrarSeccion(() => { if (restante > 0) { terminar(); revertir().catch(() => {}); } }); // al salir sin confirmar, también se deshace
  const si = boton('Conservar', async () => {
    terminar();
    try { await conservar(); decir(mensaje, 'Cambio conservado.', 'ok'); }
    catch (e) { decir(mensaje, e.message, 'error'); }
  }, true);
  const no = boton('Deshacer', async () => { terminar(); try { await revertir(); decir(mensaje, 'Cambio deshecho.', 'ok'); } catch (e) { decir(mensaje, e.message, 'error'); } });
  zona.replaceChildren(h('div', { class: 'aj-confirma' }, texto, si, no));
  si.focus();
}

// ---------------- Red ----------------
const TIPO = { ethernet: 'Cable (Ethernet)', wifi: 'Wi-Fi', otra: 'Otra interfaz' };
async function pintarRed(cuerpo) {
  const wifi = montarWifi();
  cuerpo.append(h('h2', { texto: 'Red' }), wifi);
  const resumen = h('div');
  cuerpo.insertBefore(resumen, wifi);
  const d = await api('/api/ajustes/red').catch(error => ({ disponible: false, motivo: error.message }));
  if (!d.disponible) return resumen.append(aviso('Estado de red no disponible. ' + d.motivo));
  const estado = h('span', { class: 'aj-estado', texto: 'Sin comprobar' });
  const comprobar = async () => {
    estado.className = 'aj-estado'; estado.textContent = 'Comprobando…';
    try {
      const r = await api('/api/ajustes/red/internet');
      const [clase, texto] = { ok: ['ok', `Con acceso a internet (${r.ms} ms)`], 'sin-dns': ['mal', 'Se llega a internet, pero no se resuelven nombres (DNS)'], 'sin-salida': ['mal', 'Sin acceso a internet'] }[r.estado] ?? ['mal', 'Estado desconocido'];
      estado.className = 'aj-estado ' + clase; estado.textContent = texto;
    } catch (e) { estado.className = 'aj-estado mal'; estado.textContent = e.message; }
  };
  const tarjetas = d.interfaces.length ? d.interfaces.map(i => grupo(`${i.nombre} · ${TIPO[i.tipo] ?? i.tipo}`,
    fila('Estado', null, h('span', { class: 'aj-dato', texto: i.estado === 'up' ? 'Conectada' : i.estado === 'down' ? 'Desconectada' : i.estado || 'Desconocido' })),
    fila('Dirección IPv4', null, h('span', { class: 'aj-dato', texto: i.ipv4.join(', ') || '—' })),
    fila('Puerta de enlace', null, h('span', { class: 'aj-dato', texto: i.puerta_enlace ?? '—' })),
    fila('Dirección MAC', null, h('span', { class: 'aj-dato', texto: i.mac || '—' })))) : [aviso('No se encontró ninguna interfaz de red.')];
  resumen.append(
    grupo('Internet', fila('Acceso', 'Distingue "sin salida" de "sin DNS". Solo abre conexiones a servidores públicos, sin enviar datos.', estado, boton('Comprobar', comprobar))),
    ...tarjetas,
    grupo('Servidores DNS', fila('DNS', null, h('span', { class: 'aj-dato', texto: d.dns.join(', ') || '—' }))));
  comprobar();
}

// ---------------- Sonido y energía ----------------
function reproducirPrueba() {
  const contexto = new AudioContext();
  const tono = contexto.createOscillator();
  const ganancia = contexto.createGain();
  tono.frequency.value = 440;
  const inicio = contexto.currentTime;
  ganancia.gain.setValueAtTime(0, inicio);
  ganancia.gain.linearRampToValueAtTime(.12, inicio + .04);
  ganancia.gain.linearRampToValueAtTime(0, inicio + .45);
  tono.connect(ganancia).connect(contexto.destination);
  tono.onended = () => contexto.close();
  tono.start();
  tono.stop(inicio + .46);
}

async function pintarSonido(cuerpo) {
  const espacio = h('div');
  const mensaje = msg();
  function pintar(d) {
    if (!d.disponible) {
      espacio.replaceChildren(aviso(d.motivo || 'El servicio de sonido no está disponible.'));
      return;
    }
    espacio.replaceChildren(tarjeta('salida', d.salidas), tarjeta('entrada', d.entradas));
  }
  async function cambiar(direccion, accion, valor) {
    try {
      const estado = await post('/api/ajustes/sonido', { direccion, accion, valor });
      if (estado.simulado) decir(mensaje, 'Modo de prueba.', 'ok');
      else {
        pintar(estado);
        decir(mensaje, estado.disponible ? 'Cambio aplicado.' : estado.motivo, estado.disponible ? 'ok' : 'error');
        espacio.querySelector(`[data-sonido="${direccion}-${accion}"]`)?.focus();
      }
    } catch (e) {
      decir(mensaje, e.message, 'error');
    }
  }
  function tarjeta(direccion, dispositivos) {
    const entrada = direccion === 'entrada';
    const nombre = entrada ? 'Entrada' : 'Salida';
    const d = dispositivos.find(x => x.predeterminado) ?? dispositivos[0];
    if (!d) return grupo(nombre, fila('Dispositivos', entrada ? 'No se detectó ningún micrófono.' : 'No se detectó una salida de audio.'));
    const selector = h('select', { class: 'aj-select', 'aria-label': `Dispositivo de ${nombre.toLowerCase()}`, 'data-sonido': `${direccion}-dispositivo`,
      onchange: e => cambiar(direccion, 'dispositivo', e.target.value) },
      dispositivos.map(x => opcion(x.nombre, x.descripcion, x.nombre === d.nombre)));
    const porcentaje = Math.min(100, d.volumen ?? 0);
    const etiqueta = h('output', { class: 'aj-dato', texto: `${porcentaje} %` });
    const volumen = h('input', { type: 'range', class: 'aj-rango', min: 0, max: 100, value: porcentaje, disabled: d.volumen == null,
      'aria-label': `Volumen de ${nombre.toLowerCase()}`, 'data-sonido': `${direccion}-volumen`,
      oninput: e => { etiqueta.textContent = `${e.target.value} %`; }, onchange: e => cambiar(direccion, 'volumen', e.target.value) });
    const silencio = boton(d.silencio ? 'Activar sonido' : 'Silenciar', () => cambiar(direccion, 'silencio', d.silencio ? '0' : '1'));
    silencio.dataset.sonido = `${direccion}-silencio`;
    return grupo(nombre, fila('Dispositivo', null, selector), fila('Volumen', null, volumen, etiqueta, silencio),
      !entrada ? fila('Comprobar salida', null, boton('Reproducir sonido', () => {
        try { reproducirPrueba(); } catch (e) { decir(mensaje, e.message, 'error'); }
      })) : null);
  }
  async function cargar() { pintar(await api('/api/ajustes/sonido')); }
  cuerpo.append(h('h2', { texto: 'Sonido' }), espacio, mensaje,
    boton('Actualizar dispositivos', () => cargar().catch(e => decir(mensaje, e.message, 'error'))));
  await cargar();
}

const PERFILES = { balanced: 'Equilibrado', 'power-saver': 'Ahorro de energía', performance: 'Rendimiento' };
async function pintarEnergia(cuerpo) {
  const d = await api('/api/ajustes/energia');
  const mensaje = msg();
  const perfil = h('select', { class: 'aj-select', 'aria-label': 'Perfil de energía',
    onchange: e => aplicar(mensaje, () => post('/api/ajustes/energia/perfil', { perfil: e.target.value })) },
    d.perfiles.map(p => opcion(p, PERFILES[p] ?? p, p === d.perfil)));
  const bateria = d.bateria ? `${d.bateria.porcentaje} % · ${d.bateria.cargando ? 'Cargando' : 'En uso'}` : 'Sin batería detectada';
  cuerpo.append(h('h2', { texto: 'Energía' }),
    grupo('Estado', fila('Batería', null, h('span', { class: 'aj-dato', texto: bateria })),
      fila('Perfil', d.perfiles.length ? null : 'Este equipo no ofrece perfiles de energía.', d.perfiles.length ? perfil : null)), mensaje);
}

// ---------------- Ventana ----------------
export async function montar(contenedor) {
  let seccion = null;
  let secuencia = 0;
  const cuerpo = h('div', { class: 'aj-cuerpo', role: 'region', 'aria-live': 'polite', tabindex: '-1' });
  const botones = new Map();
  const lateral = h('nav', { class: 'aj-lateral', 'aria-label': 'Secciones de ajustes' }, h('h2', { texto: 'Ajustes' }),
    SECCIONES.map(s => {
      const b = h('button', { type: 'button', class: 'aj-item', disabled: !!s.pronto, title: s.pronto ? `${s.nombre}: próximamente` : null, onclick: () => abrir(s.id) },
        ico(s.icono), h('span', { texto: s.nombre }), s.pronto ? h('small', { texto: 'Pronto' }) : null);
      botones.set(s.id, b);
      return b;
    }));
  contenedor.replaceChildren(h('div', { class: 'aj' }, lateral, cuerpo));
  irA = id => abrir(id);

  async function abrir(id) {
    const def = SECCIONES.find(s => s.id === id);
    if (!def || def.pronto) return;
    soltar();
    seccion = id;
    const mia = ++secuencia;
    for (const [k, b] of botones) { if (k === id) b.setAttribute('aria-current', 'true'); else b.removeAttribute('aria-current'); }
    cuerpo.replaceChildren(h('p', { class: 'aj-sub', texto: 'Cargando…' }));
    const destino = h('div');
    try {
      await def.pintar(destino);
      if (mia !== secuencia) return;
      cuerpo.replaceChildren(...destino.childNodes);
    } catch (e) {
      if (mia !== secuencia) return;
      cuerpo.replaceChildren(h('h2', { texto: def.nombre }), aviso(e.message), boton('Reintentar', () => abrir(id)));
    }
  }
  await abrir('apariencia');
  return {
    dimensionar(nodo) {
      const { width, height } = nodo.getBoundingClientRect();
      nodo.style.width = width * 0.6 + 'px';
      nodo.style.height = height * 0.6 + 'px';
    },
    mostrar() {
      // Apariencia se actualiza con eventos. Recrearla al recibir el foco interrumpe el clic que trajo la ventana al frente.
      // Diagnóstico es un informe del momento: rehacerlo al enfocar reiniciaría la comprobación y perdería el scroll.
      if (seccion && seccion !== 'apariencia' && seccion !== 'diagnostico') abrir(seccion);
    },
    ocultar() { soltar(); },
    abrirSeccion(id) { abrir(id); }, // lo usa el aviso de contraseña de fábrica para venir derecho a Bloqueo
  };
}
