// Instalar SOLH: asistente para instalar el sistema del USB en vivo en un disco del equipo. Solo existe en el USB en vivo (main.js solo lo ofrece si
// solhd dice que lo es). Pasos: bienvenida → disco → datos → confirmar → progreso → listo. Todo lo que cambia el disco lo hace el ayudante con privilegios
// de solhd; aquí solo se pregunta y se muestra el avance. La contraseña viaja una vez, en la petición de inicio, y no se guarda en la página.
import { api } from './api.js';
import { h, ico, bytes } from './dom.js';
import { areaPrincipal } from './monitores.js';

const ETAPAS = { preparando: 'Preparando', particionando: 'Particionando', formateando: 'Formateando', copiando: 'Copiando el sistema', hardware: 'Detectando el hardware',
  configurando: 'Configurando', cargador: 'Instalando el arranque', terminando: 'Terminando' };

export async function montar(contenedor) {
  const E = { paso: 'inicio', discos: null, minimo: 0, disco: null, equipo: 'solh', usuario: 'solh', zona: 'America/Argentina/Buenos_Aires', layout: 'us', variante: '', clave: '', clave2: '', confirmado: false, error: '', teclado: null, zonas: [] };
  let sondeo = null;

  const raiz = h('div', { class: 'ins' });
  contenedor.replaceChildren(raiz);
  const mensaje = e => (e?.message || String(e));

  async function cargarBase() {
    try { const d = await api('/api/ajustes/hora'); if (d?.zona) E.zona = d.zona; } catch { /* se queda la de por omisión */ }
    try { const z = await api('/api/ajustes/hora/zonas'); if (z?.disponible) E.zonas = z.zonas; } catch { /* sin lista, el campo igual deja escribir */ }
    try { E.teclado = await api('/api/ajustes/teclado'); if (E.teclado?.layout) E.layout = E.teclado.layout; if (typeof E.teclado?.variante === 'string') E.variante = E.teclado.variante; } catch { E.teclado = null; }
  }

  async function cargarDiscos() {
    E.error = '';
    try { const r = await api('/api/instalador/discos'); E.discos = r.discos ?? []; E.minimo = r.minimo ?? 0; if (!E.discos.some(d => d.ruta === E.disco?.ruta)) E.disco = null; }
    catch (e) { E.discos = []; E.error = mensaje(e); }
    pintar();
  }

  const ir = paso => { E.paso = paso; E.error = ''; pintar(); };

  // Mismo lenguaje visual que el inicio del Editor: panel de cristal, marca arriba, título grande, botones redondeados y tarjetas.
  function marco(paso, titulo, descripcion, ...contenido) {
    return h('section', { class: 'ins-panel', 'aria-label': 'Instalar SOLH' },
      // Sin marco de ventana: la X de cerrar vive en la esquina del panel y usa el cierre normal de la ventana.
      h('button', { type: 'button', class: 'ins-cerrar', 'aria-label': 'Cerrar', title: 'Cerrar', onclick: () => contenedor.closest('.app')?.querySelector('.ventana-cerrar')?.click() }, ico('cerrar')),
      h('div', { class: 'ins-marca' }, h('span', { class: 'ins-simbolo' }, ico('instalar')), 'Instalar SOLH', paso ? h('span', { class: 'ins-paso', texto: `Paso ${paso} de 4` }) : null),
      h('h1', { texto: titulo }),
      descripcion ? h('p', { class: 'ins-desc', texto: descripcion }) : null,
      ...contenido);
  }
  const boton = (texto, onclick, { clase = 'ins-secundario', icono = null, desactivado = false } = {}) =>
    h('button', { type: 'button', class: clase, onclick, disabled: desactivado }, icono ? ico(icono) : null, texto);
  const acciones = (...botones) => h('div', { class: 'ins-acciones' }, ...botones);
  const tarjeta = (icono, titulo, detalle) => h('div', { class: 'ins-tarjeta' }, h('span', { class: 'ins-tarjeta-ico' }, ico(icono)), h('span', { class: 'ins-tarjeta-texto' }, h('strong', { texto: titulo }), h('small', { texto: detalle })));
  const seccion = (titulo, nota, ...cuerpo) => h('section', {}, h('div', { class: 'ins-titulo' }, h('h2', { texto: titulo }), nota ? h('span', { texto: nota }) : null), h('div', { class: 'ins-lista' }, ...cuerpo));
  const campo = (etiqueta, control, ayuda) => h('label', { class: 'ins-campo' }, h('span', { class: 'ins-etiqueta', texto: etiqueta }), control, ayuda ? h('small', { texto: ayuda }) : null);
  const errorCaja = () => (E.error ? h('p', { class: 'ins-error', role: 'alert', texto: E.error }) : null);
  const aviso = texto => h('p', { class: 'ins-aviso' }, ico('candado'), texto);

  // ---------------------------------------------------------------- pasos
  function pasoInicio() {
    return marco(null, 'Listo para instalar.', 'Instala SOLH en un disco de este equipo para que arranque solo, sin el USB.',
      acciones(boton('Empezar', async () => { ir('disco'); await cargarDiscos(); }, { clase: 'ins-principal', icono: 'instalar' })),
      h('div', { class: 'ins-secciones' },
        seccion('Qué va a pasar', '4 pasos',
          tarjeta('disk', '1 · Eliges el disco', 'Solo se ofrecen discos libres; nunca el del USB.'), tarjeta('settings', '2 · Tus datos', 'Nombre del equipo, usuario, zona horaria, teclado y contraseña.'),
          tarjeta('hecho', '3 · Confirmas', 'Escribes el nombre del disco para que no haya errores.'), tarjeta('reloj', '4 · Se instala', 'Unos minutos. No apagues el equipo.')),
        seccion('Cómo queda', 'Sin sorpresas',
          tarjeta('candado', 'Con tu contraseña', 'Al arrancar pide la contraseña que elijas; también sirve para administrar.'), tarjeta('cpu', 'Solo tu hardware', 'Se instala el firmware de tus dispositivos, no el de otras marcas.'),
          tarjeta('candado', 'El disco se borra', 'Todo lo que haya en el disco elegido se pierde.'))));
  }

  function pasoDisco() {
    const lista = E.discos === null ? [h('p', { class: 'ins-vacio', texto: 'Buscando discos…' })] : E.discos.length === 0
      ? [h('div', { class: 'ins-vacio' }, ico('disk'), h('p', { texto: `No hay ningún disco disponible. Hace falta uno sin nada montado y de al menos ${bytes(E.minimo)}; el del propio USB no se ofrece.` }))]
      : E.discos.map(d => h('button', { type: 'button', class: 'ins-disco' + (E.disco?.ruta === d.ruta ? ' elegido' : ''), role: 'radio', 'aria-checked': String(E.disco?.ruta === d.ruta), onclick: () => { E.disco = d; pintar(); } },
        h('span', { class: 'ins-tarjeta-ico' }, ico('disk')),
        h('span', { class: 'ins-tarjeta-texto' }, h('strong', { texto: d.modelo || 'Disco sin nombre' }), h('small', { texto: `${d.ruta} · ${bytes(d.tamano)} · ${(d.bus || 'desconocido').toUpperCase()}${d.serie ? ' · serie ' + d.serie : ''}` })),
        h('span', { class: 'ins-marca-elegido', 'aria-hidden': 'true' }, E.disco?.ruta === d.ruta ? ico('ok-marca') : null)));
    return marco(1, '¿En qué disco instalar?', 'Elige el disco donde va a quedar SOLH.', aviso('Se borrará todo el contenido del disco que elijas.'),
      h('div', { class: 'ins-lista ins-discos', role: 'radiogroup', 'aria-label': 'Discos disponibles' }, ...lista), errorCaja(),
      acciones(boton('Atrás', () => ir('inicio'), { icono: 'atras' }), boton('Volver a buscar', cargarDiscos, { icono: 'actualizar' }), boton('Siguiente', () => ir('datos'), { clase: 'ins-principal', desactivado: !E.disco })));
  }

  function pasoDatos() {
    const equipo = h('input', { class: 'ins-entrada', type: 'text', value: E.equipo, maxlength: 63, spellcheck: 'false', autocomplete: 'off', oninput: () => { E.equipo = equipo.value.trim().toLowerCase(); } });
    const lista = h('datalist', { id: 'ins-zonas' }, E.zonas.map(z => h('option', { value: z })));
    const zona = h('input', { class: 'ins-entrada', type: 'text', value: E.zona, list: 'ins-zonas', placeholder: 'Continente/Ciudad', spellcheck: 'false', autocomplete: 'off', name: 'zona-horaria', oninput: () => { E.zona = zona.value.trim(); } });
    const dist = E.teclado?.layouts ?? [{ id: E.layout, nombre: E.layout }];
    const layout = h('select', { class: 'ins-entrada', 'aria-label': 'Distribución de teclado' }, dist.map(l => h('option', { value: l.id, selected: l.id === E.layout, texto: `${l.nombre} (${l.id})` })));
    const variante = h('select', { class: 'ins-entrada', 'aria-label': 'Variante del teclado' });
    const llenarVariantes = vs => variante.replaceChildren(h('option', { value: '', selected: E.variante === '', texto: 'Estándar' }), ...(vs ?? []).map(v => h('option', { value: v.id, selected: v.id === E.variante, texto: v.nombre })));
    llenarVariantes(E.teclado?.variantes);
    layout.addEventListener('change', async () => {
      E.layout = layout.value; E.variante = '';
      try { llenarVariantes((await api('/api/ajustes/teclado', { params: { layout: E.layout } })).variantes); } catch { llenarVariantes([]); }
    });
    variante.addEventListener('change', () => { E.variante = variante.value; });
    const usuario = h('input', { class: 'ins-entrada', type: 'text', value: E.usuario, maxlength: 32, spellcheck: 'false', autocomplete: 'off', oninput: () => { E.usuario = usuario.value.trim().toLowerCase(); } });
    const clave = h('input', { class: 'ins-entrada', type: 'password', value: E.clave, autocomplete: 'new-password', oninput: () => { E.clave = clave.value; } });
    const clave2 = h('input', { class: 'ins-entrada', type: 'password', value: E.clave2, autocomplete: 'new-password', oninput: () => { E.clave2 = clave2.value; } });
    const siguiente = () => {
      if (!/^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/.test(E.equipo)) { E.error = 'El nombre del equipo solo admite letras minúsculas, números y guiones (sin empezar ni terminar con guion).'; return pintar(); }
      if (!E.zona) { E.error = 'Elige una zona horaria.'; return pintar(); }
      // The same rule solhd and the helper check (solh_comun::usuario); whether the name is already taken is answered by solhd when installing.
      if (!/^[a-z][a-z0-9_-]{0,31}$/.test(E.usuario)) { E.error = 'El nombre de usuario debe empezar con una letra minúscula y tener solo letras minúsculas, números, «-» o «_» (hasta 32 caracteres).'; return pintar(); }
      // Es también la de sudo: la misma regla que valida solhd (solh_comun::clave).
      if ([...E.clave].length < 4) { E.error = 'La contraseña debe tener al menos 4 caracteres.'; return pintar(); }
      if (E.clave !== E.clave2) { E.error = 'Las dos contraseñas no coinciden.'; return pintar(); }
      ir('confirmar');
    };
    return marco(2, 'Tus datos.', 'Así queda configurado el sistema instalado.',
      h('div', { class: 'ins-formulario' }, campo('Nombre del equipo', equipo), campo('Zona horaria', zona, 'Continente/Ciudad'), lista, campo('Distribución del teclado', layout), campo('Variante', variante),
        campo('Nombre de usuario', usuario, 'Tu cuenta en el sistema; tu carpeta personal queda en /home con este nombre.'),
        campo('Contraseña del usuario', clave, 'Al menos 4 caracteres. Se pide al arrancar y sirve para administrar (sudo).'), campo('Repite la contraseña', clave2)),
      errorCaja(), acciones(boton('Atrás', () => ir('disco'), { icono: 'atras' }), boton('Siguiente', siguiente, { clase: 'ins-principal' })));
  }

  function pasoConfirmar() {
    const d = E.disco;
    // Una sola casilla en lugar de escribir el nombre del disco. (La API sigue pidiendo el nombre: el asistente lo manda por ti al marcarla, así una petición
    // armada a mano no puede borrar un disco sin nombrarlo.)
    const casilla = h('input', { type: 'checkbox', checked: E.confirmado, onchange: () => { E.confirmado = casilla.checked; instalar.disabled = !E.confirmado; } });
    const instalar = boton('Instalar y borrar el disco', iniciar, { clase: 'ins-peligro', icono: 'instalar', desactivado: !E.confirmado });
    return marco(3, 'Confirma la instalación.', 'Revisa que todo esté bien. Después de esto no se puede deshacer.',
      h('div', { class: 'ins-lista ins-resumen' },
        tarjeta('disk', d.modelo || 'Disco sin nombre', `${d.ruta} · ${bytes(d.tamano)}`), tarjeta('red', E.equipo, 'Nombre del equipo'), tarjeta('contactos', E.usuario, 'Nombre de usuario'), tarjeta('reloj', E.zona, 'Zona horaria'),
        tarjeta('teclado', E.variante ? `${E.layout} (${E.variante})` : E.layout, 'Teclado'), tarjeta('candado', 'Pide contraseña', 'Al arrancar')),
      aviso(`Se borrará TODO lo que hay en ${d.ruta}. No se puede deshacer.`), h('label', { class: 'ins-casilla' }, casilla, h('span', { texto: `Entiendo que se borrará todo el contenido de ${d.ruta} (${d.modelo || 'disco sin nombre'}, ${bytes(d.tamano)}).` })), errorCaja(),
      acciones(boton('Atrás', () => ir('datos'), { icono: 'atras' }), instalar));
  }

  function pasoProgreso(p) {
    const pct = p?.pct ?? 0;
    return marco(4, 'Instalando…', ETAPAS[p?.etapa] ?? 'Trabajando',
      h('div', { class: 'ins-progreso' }, h('div', { class: 'ins-pct', texto: `${pct} %` }),
        h('div', { class: 'ins-barra', role: 'progressbar', 'aria-valuemin': 0, 'aria-valuemax': 100, 'aria-valuenow': pct }, h('div', { class: 'ins-relleno', style: `width:${pct}%` })),
        h('p', { class: 'ins-mensaje', texto: p?.mensaje ?? '' })),
      aviso('No apagues el equipo ni retires el USB hasta que termine. Puede tardar varios minutos.'));
  }

  function pasoFin(p) {
    if (p.ok) {
      return marco(null, 'SOLH quedó instalado.', 'Reinicia el equipo y retira el USB cuando se apague. La próxima vez arranca desde el disco, directo al escritorio.',
        acciones(boton('Reiniciar ahora', async () => { try { await api('/api/sesion/reboot', { metodo: 'POST' }); } catch (e) { E.error = mensaje(e); pintar(); } }, { clase: 'ins-principal', icono: 'restart' })), errorCaja());
    }
    return marco(null, 'La instalación no terminó.', 'El disco puede haber quedado a medias. Puedes volver a intentarlo: se vuelve a particionar desde cero.',
      h('p', { class: 'ins-error', role: 'alert', texto: p.error || 'Ocurrió un error.' }),
      acciones(boton('Volver al inicio', () => { E.clave = ''; E.clave2 = ''; E.confirmado = false; ir('inicio'); }, { clase: 'ins-principal' })));
  }

  // ---------------------------------------------------------------- acciones
  async function iniciar() {
    E.error = '';
    try {
      await api('/api/instalador/iniciar', { metodo: 'POST', texto: JSON.stringify({ disco: E.disco.ruta, confirmar: E.disco.nombre, tamano: E.disco.tamano, equipo: E.equipo, usuario: E.usuario, zona: E.zona, layout: E.layout, variante: E.variante, clave: E.clave }) });
    } catch (e) { E.error = mensaje(e); return pintar(); }
    E.clave = ''; E.clave2 = ''; // ya no hace falta en esta página
    E.paso = 'progreso';
    pintar();
    consultar();
  }

  async function consultar() {
    clearTimeout(sondeo);
    try {
      const p = await api('/api/instalador/progreso');
      if (p.fin) { E.paso = 'fin'; E.final = p; return pintar(); }
      raiz.replaceChildren(pasoProgreso(p));
    } catch { /* un fallo suelto de red local no corta la instalación: se vuelve a preguntar */ }
    sondeo = setTimeout(consultar, 1000);
  }

  function pintar() {
    const vista = { inicio: pasoInicio, disco: pasoDisco, datos: pasoDatos, confirmar: pasoConfirmar, progreso: () => pasoProgreso(null), fin: () => pasoFin(E.final ?? {}) }[E.paso];
    raiz.replaceChildren(vista());
  }

  // Si ya hay una instalación en curso (la ventana se cerró y se volvió a abrir), se sigue mostrando.
  await cargarBase();
  try { const p = await api('/api/instalador/progreso'); if (p.iniciada) { E.paso = p.fin ? 'fin' : 'progreso'; E.final = p; if (!p.fin) consultar(); } } catch { /* sin progreso previo */ }
  pintar();
  // Sin marco: la ventana ocupa toda la zona de trabajo, sea cual sea el momento en que se abra, y el panel de cristal queda centrado dentro.
  const dimensionar = nodo => {
    const zona = nodo.parentElement, a = areaPrincipal();   // con varios monitores, la zona es todo el escritorio: se usa el área de trabajo de la principal
    nodo.style.width = (a ? a.w : zona.clientWidth) + 'px';
    nodo.style.height = (a ? a.h : zona.clientHeight) + 'px';
  };
  return { mostrar() {}, cerrar() { clearTimeout(sondeo); }, dimensionar };
}
