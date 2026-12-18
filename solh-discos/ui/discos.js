// Discos: formatear dispositivos (pendrives, tarjetas SD, discos USB e internos). Se ofrecen todos menos el disco del sistema: el servicio lo
// decide y lo vuelve a comprobar al formatear (`solh-discos/src/discos.rs`). Aquí está la lista, el menú contextual, el asistente de formateo y el de USB
// arrancable (`src/discos/grabar.rs`), con su progreso, y el de recuperar archivos de una imagen (`src/discos/recuperacion.rs`).
import { api } from '../../api.js';
import { bytes, h, ico } from '../../dom.js';
import { crearDialogos } from '../../dialogos.js';
import { elegirRutas } from '../../dialogo-archivos.js';

/** Imágenes de disco que se pueden grabar o revisar (como `es_imagen` en src/discos/imagen.rs; lo que se graba lo decide el contenido). */
const FILTRO_IMAGENES = [{ descripcion: 'Imágenes de disco', extensiones: ['.iso', '.img', '.raw', '.dmg', '.iso.xz', '.img.xz', '.raw.xz', '.img.gz', '.iso.gz', '.img.zst', '.iso.zst'] }];

/** Campo de ruta con «Elegir…»: abre el selector de SOLH (`elegirRutas`) en la carpeta del valor actual y pone ahí lo elegido. */
function conElegir(campo, opciones) {
  return h('div', { class: 'ds-ruta' }, campo, h('button', { type: 'button', class: 'aj-boton', texto: 'Elegir…', onclick: async () => {
    const actual = campo.value.trim();
    const carpeta = opciones.modo === 'carpeta' ? actual : actual.slice(0, actual.lastIndexOf('/')) || '/';
    const [ruta] = await elegirRutas({ ...opciones, inicial: actual.startsWith('/') ? carpeta : '' }) ?? [];
    if (ruta) { campo.value = ruta; campo.dispatchEvent(new Event('input', { bubbles: true })); }
    campo.focus();
  } }));
}

const SISTEMAS = [
  { id: 'fat32', nombre: 'FAT', ayuda: 'FAT32: compatible con casi todo (Windows, Mac, Linux, televisores, cámaras); archivos de hasta 4 GiB. En medios de menos de 512 MiB queda como FAT16.' },
  { id: 'exfat', nombre: 'exFAT', ayuda: 'Windows, Mac y Linux, sin el límite de 4 GiB por archivo. Para pendrives y tarjetas grandes.' },
  { id: 'ntfs', nombre: 'NTFS', ayuda: 'Para Windows. En Linux funciona, pero sin permisos de usuario.' },
  { id: 'ext4', nombre: 'ext4', ayuda: 'Para Linux: permisos y archivos grandes. Windows y Mac no lo leen sin ayuda.' },
];
/** Sistemas de archivos con dueños por archivo, donde «Tomar posesión» tiene sentido (igual que `CON_DUENOS` en `src/discos.rs`). */
const CON_DUENOS = ['ext2', 'ext3', 'ext4', 'xfs'];
const TABLAS = [
  { id: 'gpt', nombre: 'GPT', ayuda: 'Moderna; recomendada para casi todo.' },
  { id: 'mbr', nombre: 'MBR', ayuda: 'Clásica; la piden equipos y aparatos antiguos.' },
  { id: 'ninguna', nombre: 'Sin tabla', ayuda: 'El sistema de archivos ocupa todo el dispositivo (como las tarjetas de cámara).' },
];

/** `senal` se dispara al cerrar la ventana (contrato de montar del shell de SOLH). */
export async function montar(contenedor, _opciones, senal) {
  const D = { dispositivos: [], ocultos: 0, disponibles: {}, elegido: null, trabajo: null, eliminando: false, error: null };
  const { aviso: avisar, modal } = crearDialogos(contenedor, () => lista);

  // ---------------------------------------------------------------- estructura
  const lista = h('div', { class: 'ds-lista', role: 'listbox', 'aria-label': 'Dispositivos', tabindex: '0' });
  const detalle = h('section', { class: 'ds-detalle', 'aria-label': 'Detalle del dispositivo' });
  const nota = h('p', { class: 'ds-nota', role: 'status', 'aria-live': 'polite' });
  const bActualizar = h('button', { type: 'button', class: 'fm-btn', 'aria-label': 'Actualizar (F5)', title: 'Actualizar (F5)', onclick: () => refrescar(true) }, ico('actualizar'));
  const barra = h('header', { class: 'ds-barra' }, h('strong', { texto: 'Dispositivos' }), bActualizar);
  const menu = h('div', { class: 'fm-menu', role: 'menu', hidden: true });
  const bRecuperar = h('button', { type: 'button', class: 'aj-boton ds-recuperar', texto: 'Recuperar archivos…', title: 'Busca archivos borrados en una imagen de un disco', onclick: () => recuperar() });
  contenedor.replaceChildren(h('div', { class: 'ds' }, h('aside', { class: 'ds-lateral' }, barra, lista, bRecuperar, nota), detalle), menu);

  const dispositivo = nombre => D.dispositivos.find(d => d.nombre === nombre);
  const etiquetaDe = d => `${[d.fabricante, d.modelo].filter(Boolean).join(' ') || 'Dispositivo'} · ${bytes(d.tamano)}`;
  const montado = d => d.montajes.length > 0 || d.particiones.some(p => p.montajes.length > 0);

  // ---------------------------------------------------------------- lista y detalle
  function pintarLista() {
    lista.replaceChildren(...D.dispositivos.map(d => {
      const f = h('div', { class: 'ds-item' + (d.nombre === D.elegido ? ' activa' : ''), role: 'option', 'aria-selected': String(d.nombre === D.elegido), tabindex: '-1', 'data-nombre': d.nombre,
        onclick: () => elegir(d.nombre) },
      ico('disk'), h('div', { class: 'ds-item-texto' }, h('strong', { texto: etiquetaDe(d) }),
        h('small', { texto: `${d.nombre} · ${(d.bus ?? 'disco').toUpperCase()}${montado(d) ? ' · montado' : ''}` })));
      f.addEventListener('contextmenu', e => { e.preventDefault(); elegir(d.nombre); abrirMenu(e.clientX, e.clientY, d, null); });
      return f;
    }));
    pintarNota();
  }

  function pintarNota() {
    nota.classList.toggle('ds-error', !!D.error);
    nota.textContent = D.error
      ? `No se pudieron consultar las unidades: ${D.error}`
      : D.dispositivos.length
        ? `Se muestran todos los discos menos el del sistema${D.ocultos ? ` (${D.ocultos} más, del sistema, protegidos o sin medio, no se ofrecen)` : ''}.`
        : `No hay dispositivos disponibles.${D.ocultos ? ` Los ${D.ocultos} disco(s) del sistema, protegidos o sin medio no se ofrecen.` : ''} Conecta un disco, un pendrive o una tarjeta y se mostrará aquí.`;
  }

  function pintarDetalle() {
    const d = dispositivo(D.elegido);
    if (!d) { detalle.replaceChildren(h('div', { class: 'ds-vacio' }, ico('disk'), h('p', { texto: D.dispositivos.length ? 'Elige un dispositivo de la lista.' : 'Conecta un dispositivo.' }))); return; }
    const accion = (texto, onclick, clase = '') => h('button', { type: 'button', class: 'aj-boton ' + clase, texto, onclick });
    const filas = d.particiones.length ? d.particiones.map(p => {
      const fila = h('tr', { 'data-ruta': p.ruta }, h('td', { texto: p.nombre }), h('td', { texto: p.etiqueta ?? '—' }), h('td', { texto: p.fs ?? 'sin formato' }), h('td', { texto: bytes(p.tamano) }),
        h('td', { texto: p.libre != null ? `${bytes(p.libre)} libres` : '—' }), h('td', { texto: p.montajes.join(', ') || 'sin montar', title: p.montajes.join('\n') }),
        h('td', { class: 'ds-acciones' },
          p.montajes.length ? accion('Desmontar', () => operar('desmontar', p.ruta)) : (p.fs ? accion('Montar', () => operar('montar', p.ruta)) : null),
          accion('Formatear…', () => formatear(p.ruta)),
          CON_DUENOS.includes(p.fs) ? accion('Tomar posesión…', () => tomarPosesion(d, p)) : null,
          accion('Eliminar…', () => eliminarParticion(d, p), 'peligro')));
      fila.addEventListener('contextmenu', e => { e.preventDefault(); abrirMenu(e.clientX, e.clientY, d, p); });
      return fila;
    }) : [h('tr', {}, h('td', { colspan: '7', class: 'ds-sin', texto: !d.tabla && d.fs ? `Sin tabla de particiones: ${d.fs}${d.etiqueta ? ` «${d.etiqueta}»` : ''}${d.montajes.length ? ` · ${d.montajes.join(', ')}` : ''}` : 'Sin particiones. Usa «Formatear disco…» para crear un volumen que ocupe toda la unidad.' }))];
    detalle.replaceChildren(
      h('header', { class: 'ds-cabecera' }, ico('disk'), h('div', {}, h('h2', { texto: etiquetaDe(d) }),
        h('p', { texto: `${d.ruta} · ${(d.bus ?? 'disco').toUpperCase()} · tabla: ${d.tabla ? d.tabla.toUpperCase() : 'ninguna'}${d.serie ? ` · serie ${d.serie}` : ''}` }))),
      h('div', { class: 'ds-botones' }, accion('Crear USB arrancable…', () => crearArrancable(d.ruta), 'peligro'), accion('Formatear disco…', () => formatear(d.ruta), 'peligro'), accion('Recuperar archivos…', () => recuperar(d)), accion('Revisar superficie…', () => revisarSuperficie(d)), montado(d) ? accion('Desmontar todo', () => operar('desmontar', d.ruta)) : null, accion('Expulsar', () => operar('expulsar', d.ruta))),
      h('table', { class: 'ds-tabla' }, h('thead', {}, h('tr', {}, ['Partición', 'Etiqueta', 'Formato', 'Tamaño', 'Libre', 'Montaje', ''].map(t => h('th', { texto: t })))), h('tbody', {}, filas)));
  }

  function elegir(nombre) { D.elegido = nombre; pintarLista(); pintarDetalle(); }

  // ---------------------------------------------------------------- menú contextual (clic derecho)
  function abrirMenu(x, y, d, p) {
    const destino = p ?? d;
    const montadoAhora = p ? p.montajes.length > 0 : montado(d);
    const items = [
      p && !p.montajes.length && p.fs ? ['Montar', () => operar('montar', p.ruta)] : null,
      montadoAhora ? ['Desmontar', () => operar('desmontar', destino.ruta)] : null,
      ['Formatear…', () => formatear(destino.ruta), 'peligro'],
      p && CON_DUENOS.includes(p.fs) ? ['Tomar posesión…', () => tomarPosesion(d, p)] : null,
      p ? ['Eliminar…', () => eliminarParticion(d, p), 'peligro'] : null,
      p ? ['Formatear todo el disco…', () => formatear(d.ruta), 'peligro'] : null,
      ['Crear USB arrancable…', () => crearArrancable(d.ruta), 'peligro'],
      ['Revisar superficie…', () => revisarSuperficie(d)],
      ['Expulsar', () => operar('expulsar', d.ruta)],
      ['Copiar el nombre del dispositivo', () => navigator.clipboard?.writeText(destino.ruta).catch(() => {})],
    ].filter(Boolean);
    menu.replaceChildren(...items.map(([texto, accion, clase]) => h('button', { type: 'button', role: 'menuitem', class: clase ?? '', texto, onclick: () => { menu.hidden = true; accion(); } })));
    menu.hidden = false;
    menu.style.left = Math.max(5, Math.min(x, window.innerWidth - menu.offsetWidth - 5)) + 'px';
    menu.style.top = Math.max(5, Math.min(y, window.innerHeight - menu.offsetHeight - 5)) + 'px';
    menu.firstElementChild?.focus();
  }
  menu.addEventListener('keydown', e => {
    if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); e.stopPropagation(); menu.hidden = true; lista.focus(); }
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const b = [...menu.children]; const i = b.indexOf(document.activeElement) + (e.key === 'ArrowUp' ? -1 : 1);
      e.preventDefault(); b[(i + b.length) % b.length]?.focus();
    }
  });
  document.addEventListener('pointerdown', e => { if (!menu.hidden && !menu.contains(e.target)) menu.hidden = true; }, { signal: senal });

  // ---------------------------------------------------------------- acciones simples
  async function operar(accion, ruta) {
    if (D.eliminando) return;
    try { await api('/api/discos/accion', { metodo: 'POST', params: { ruta, accion } }); }
    catch (e) { await avisar('No se pudo completar', e.message); }
    await refrescar(true);
  }

  async function tomarPosesion(disco, particion) {
    if (D.eliminando) return;
    if (D.trabajo) { await avisar('Formateo en curso', 'Espera a que termine el formateo.'); return; }
    const confirmado = await modal({
      titulo: 'Tomar posesión', clase: 'ds-modal', icono: 'disk',
      cuerpoNodo: h('p', { class: 'ed-modal-texto', texto: `Todos los archivos y carpetas de ${particion.nombre} en ${etiquetaDe(disco)} pasarán a ser tuyos, para que puedas borrarlos o cambiarlos. No se borra nada, pero sus dueños anteriores se pierden: si es el disco de otro sistema Linux, ese sistema puede dejar de funcionar bien. En un disco grande puede tardar varios minutos.` }),
      botones: [
        { texto: 'Cancelar', valor: null },
        { texto: 'Tomar posesión', valor: 'tomar' },
      ],
    });
    if (!confirmado || D.eliminando) return;
    D.eliminando = true;
    try {
      await api('/api/discos/tomar-posesion', { metodo: 'POST', json: { ruta: particion.ruta } });
      await avisar('Listo', `Los archivos de ${particion.nombre} ahora son tuyos. Móntala para abrirlos o borrarlos.`);
    } catch (e) {
      await avisar('No se pudo tomar posesión', e.message);
    } finally {
      D.eliminando = false;
      await refrescar(true);
    }
  }

  async function eliminarParticion(disco, particion) {
    if (D.eliminando) return;
    if (D.trabajo) { await avisar('Formateo en curso', 'Espera a que termine el formateo antes de eliminar una partición.'); return; }
    const { nombre, ruta, tamano, partuuid } = particion;
    if (particion.montajes.length) {
      await avisar('Partición montada', `Desmonta ${nombre} antes de eliminarla.`);
      return;
    }
    const campo = h('input', { class: 'aj-campo', type: 'text',
      autocomplete: 'off', spellcheck: 'false', placeholder: nombre });
    const coincide = () => campo.value.trim() === nombre;
    const confirmado = await modal({
      titulo: 'Eliminar partición', clase: 'ds-modal', icono: 'disk',
      cuerpoNodo: h('div', { class: 'ds-confirma' },
        h('p', { class: 'ed-modal-texto', texto: `Se perderán los datos de ${nombre} (${bytes(tamano)}) en ${etiquetaDe(disco)}. Su espacio quedará sin asignar.` }),
        h('label', { class: 'ds-campo' }, h('span', { texto: `Escribe ${nombre} para confirmar.` }), campo)),
      botones: [
        { texto: 'Cancelar', valor: null },
        { texto: 'Eliminar', valor: 'eliminar', peligro: true, validar: coincide },
      ],
      enfocar: caja => {
        const boton = caja.querySelector('[data-valor="eliminar"]');
        boton.disabled = true;
        campo.addEventListener('input', () => { boton.disabled = !coincide(); });
        return campo;
      },
    });
    if (!confirmado || D.eliminando) return;
    D.eliminando = true;
    try {
      await api('/api/discos/eliminar-particion', { metodo: 'POST', json: { ruta, tamano, partuuid, serie: disco.serie, confirmar: campo.value.trim() } });
    } catch (e) {
      await avisar('No se pudo eliminar la partición', e.message);
    } finally {
      D.eliminando = false;
      await refrescar(true);
    }
  }

  // ---------------------------------------------------------------- asistente de formateo
  /** Abre el asistente para un dispositivo (disco entero o partición) por su ruta, p. ej. `/dev/sda1`. */
  async function formatear(ruta) {
    if (D.eliminando) return;
    if (D.trabajo) { await avisar('Formateo en curso', 'Espera a que termine el formateo que ya está en marcha.'); return; }
    await refrescar(true);
    const disco = D.dispositivos.find(x => x.ruta === ruta || x.particiones.some(p => p.ruta === ruta));
    if (!disco) { await avisar('No se puede formatear', 'Ese dispositivo no se ofrece: no se puede formatear el disco del sistema ni uno protegido contra escritura.'); return; }
    const particion = disco.particiones.find(p => p.ruta === ruta) ?? null;
    const destino = particion ?? disco;
    const nombre = destino.nombre, tamano = destino.tamano;
    if (disco.nombre !== D.elegido) elegir(disco.nombre);

    const sistema = h('select', { class: 'aj-campo', 'aria-label': 'Sistema de archivos' }, SISTEMAS.map(s => h('option', { value: s.id, disabled: D.disponibles[s.id] === false, texto: s.nombre + (D.disponibles[s.id] === false ? ' (no instalado)' : '') })));
    sistema.value = SISTEMAS.find(s => D.disponibles[s.id] !== false && s.id === 'exfat')?.id ?? SISTEMAS.find(s => D.disponibles[s.id] !== false)?.id ?? 'fat32';
    const ayudaSistema = h('p', { class: 'ds-ayuda' });
    const etiqueta = h('input', { class: 'aj-campo', type: 'text', 'aria-label': 'Etiqueta del volumen', maxlength: '32', autocomplete: 'off', spellcheck: 'false', placeholder: 'Opcional' });
    const tabla = particion ? null : h('select', { class: 'aj-campo', 'aria-label': 'Tabla de particiones' }, TABLAS.map(t => h('option', { value: t.id, texto: t.nombre })));
    const ayudaTabla = h('p', { class: 'ds-ayuda' });
    const borrado = h('select', { class: 'aj-campo', 'aria-label': 'Borrado' },
      h('option', { value: 'rapido', texto: 'Rápido (solo prepara el formato)' }), h('option', { value: 'seguro', texto: 'Seguro (sobrescribe todo con ceros; tarda)' }));
    const textoCifrado = h('span');
    const cifrar = h('input', { type: 'checkbox', 'aria-label': 'Cifrar con contraseña', disabled: D.disponibles.cifrado === false });
    const clave = h('input', { class: 'aj-campo', type: 'password', 'aria-label': 'Contraseña de cifrado', autocomplete: 'new-password', placeholder: 'Contraseña (8 caracteres o más)' });
    const clave2 = h('input', { class: 'aj-campo', type: 'password', 'aria-label': 'Repetir la contraseña', autocomplete: 'new-password', placeholder: 'Repetir la contraseña' });
    const cajaClave = h('div', { class: 'ds-clave', hidden: true }, clave, clave2, h('p', { class: 'ds-ayuda', texto: 'Sin la contraseña no hay forma de recuperar los datos. Para abrirlo hará falta un sistema que entienda LUKS (Linux).' }));
    const confirma = h('input', { class: 'aj-campo', type: 'text', 'aria-label': `Escribe ${nombre} para confirmar`, autocomplete: 'off', spellcheck: 'false', placeholder: nombre });
    const problema = h('p', { class: 'ds-problema', role: 'alert', hidden: true });
    const aceptar = h('button', { type: 'button', class: 'aj-boton peligro', texto: 'Formatear', disabled: true });
    const cancelar = h('button', { type: 'button', class: 'aj-boton', texto: 'Cancelar' });
    const campo = (texto, ...c) => h('label', { class: 'ds-campo' }, h('span', { texto }), ...c);

    const resumen = h('p', { class: 'ds-peligro' }, ico('cerrar'), h('span', {}, `Se perderán todos los datos de ${particion ? `la partición ${nombre} (${bytes(tamano)}) de ` : ''}${etiquetaDe(disco)}${particion ? '' : ` (${nombre})`}. No se puede deshacer.`));
    const cuerpo = h('div', { class: 'ds-asistente' }, resumen,
      campo('Sistema de archivos', sistema), ayudaSistema,
      ...(tabla ? [campo('Esquema', tabla), ayudaTabla] : []),
      campo('Etiqueta', etiqueta), campo('Borrado', borrado),
      h('label', { class: 'ds-marca' }, cifrar, textoCifrado), cajaClave,
      h('div', { class: 'ds-confirma' }, h('p', { class: 'ed-modal-texto', texto: `Para confirmar, escribe el nombre del dispositivo: ${nombre}` }), confirma), problema);
    const botones = h('div', { class: 'ed-modal-botones' }, cancelar, aceptar);
    const caja = h('div', { class: 'ed-modal ds-modal', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'Formatear' }, h('h3', { texto: particion ? 'Formatear partición' : 'Formatear dispositivo' }), cuerpo, botones);
    const velo = h('div', { class: 'ed-velo' }, caja);
    contenedor.append(velo);

    const clavesCoinciden = () => clave.value === clave2.value;
    function validar() {
      ayudaSistema.textContent = SISTEMAS.find(s => s.id === sistema.value)?.ayuda ?? '';
      if (tabla) ayudaTabla.textContent = TABLAS.find(t => t.id === tabla.value)?.ayuda ?? '';
      cajaClave.hidden = !cifrar.checked;
      let motivo = '';
      if (cifrar.checked) {
        if (clave.value.length < 8) motivo = 'La contraseña debe tener al menos 8 caracteres.';
        else if (!clavesCoinciden()) motivo = 'Las dos contraseñas no coinciden.';
      }
      if (D.disponibles[sistema.value] === false) motivo = 'El sistema de archivos seleccionado no está disponible.';
      if (cifrar.checked && D.disponibles.cifrado === false) motivo = 'El cifrado seleccionado ya no está disponible.';
      problema.textContent = motivo; problema.hidden = !motivo;
      aceptar.disabled = cancelar.disabled || !!motivo || confirma.value.trim() !== nombre;
    }
    for (const x of [sistema, tabla, etiqueta, borrado, cifrar, clave, clave2, confirma]) x?.addEventListener('input', validar);
    function actualizarHerramientas() {
      for (const [i, opcion] of Array.from(sistema.options).entries()) {
        opcion.disabled = D.disponibles[opcion.value] === false;
        opcion.textContent = SISTEMAS[i].nombre + (opcion.disabled ? ' (no instalado)' : '');
      }
      // Si desaparece el cifrado, el usuario debe desmarcarlo explícitamente.
      const sinCifrado = D.disponibles.cifrado === false;
      cifrar.disabled = sinCifrado && !cifrar.checked;
      textoCifrado.textContent = 'Cifrar con contraseña (LUKS)' + (sinCifrado ? ' · no disponible en esta imagen' : '');
      validar();
    }
    cifrar.addEventListener('change', actualizarHerramientas);
    contenedor.addEventListener('discos-herramientas', actualizarHerramientas);
    actualizarHerramientas();
    const dejarAsistente = () => contenedor.removeEventListener('discos-herramientas', actualizarHerramientas);
    const cerrar = () => { dejarAsistente(); velo.remove(); lista.focus(); };
    cancelar.addEventListener('click', cerrar);
    velo.addEventListener('keydown', e => { if (e.key === 'Escape' && !D.trabajo) { e.stopPropagation(); cerrar(); } });
    confirma.focus();

    aceptar.addEventListener('click', async () => {
      aceptar.disabled = true; cancelar.disabled = true;
      const pedido = { ruta, sistema: sistema.value, etiqueta: etiqueta.value.trim(), tabla: tabla?.value ?? '', borrado: borrado.value === 'seguro', clave: cifrar.checked ? clave.value : null,
        confirmar: confirma.value.trim(), tamano, serie: disco.serie };
      let r;
      try { r = await api('/api/discos/formatear', { metodo: 'POST', json: pedido }); }
      catch (e) { problema.textContent = e.message; problema.hidden = false; cancelar.disabled = false; validar(); return; }
      pedido.clave = null; clave.value = ''; clave2.value = '';
      dejarAsistente();
      seguir(r.trabajo, velo, caja, nombre, { titulo: 'Formateando…', fallo: 'No se pudo formatear' });
    });
  }

  // ---------------------------------------------------------------- USB arrancable
  const TIPOS = {
    imagen: 'Se grabará tal cual (Linux, BSD, ChromeOS Flex, Raspberry Pi y casi todos los demás sistemas).',
    windows: 'Instalador de Windows: se crea una partición FAT32 con sus archivos y arranca en equipos UEFI (casi todos los de los últimos 10 años).',
  };
  const FORMATOS = { iso: 'ISO', disco: 'imagen de disco', xz: 'imagen comprimida (xz)', gz: 'imagen comprimida (gzip)', zst: 'imagen comprimida (zstd)', dmg: 'imagen de Mac (dmg)' };

  /** Asistente para grabar una imagen de un sistema operativo en un disco entero, por su ruta (`/dev/sdb`). */
  async function crearArrancable(ruta) {
    if (D.eliminando) return;
    if (D.trabajo) { await avisar('Trabajo en curso', 'Espera a que termine el trabajo que ya está en marcha.'); return; }
    await refrescar(true);
    const disco = D.dispositivos.find(x => x.ruta === ruta);
    if (!disco) { await avisar('No se puede usar este dispositivo', 'No se ofrece el disco del sistema ni uno protegido contra escritura.'); return; }
    if (disco.nombre !== D.elegido) elegir(disco.nombre);
    const nombre = disco.nombre;

    const elegibles = h('select', { class: 'aj-campo', 'aria-label': 'Imágenes encontradas', size: '6' });
    const camino = h('input', { class: 'aj-campo', type: 'text', 'aria-label': 'Ruta de la imagen', autocomplete: 'off', spellcheck: 'false', placeholder: '/home/solh/Descargas/sistema.iso' });
    const info = h('p', { class: 'ds-ayuda', 'aria-live': 'polite', texto: 'Elige una imagen de la lista o escribe su ruta.' });
    const verificar = h('input', { type: 'checkbox', checked: true, 'aria-label': 'Comprobar lo grabado al terminar' });
    const confirma = h('input', { class: 'aj-campo', type: 'text', 'aria-label': `Escribe ${nombre} para confirmar`, autocomplete: 'off', spellcheck: 'false', placeholder: nombre });
    const problema = h('p', { class: 'ds-problema', role: 'alert', hidden: true });
    const aceptar = h('button', { type: 'button', class: 'aj-boton peligro', texto: 'Grabar', disabled: true });
    const cancelar = h('button', { type: 'button', class: 'aj-boton', texto: 'Cancelar' });
    const campo = (texto, ...c) => h('label', { class: 'ds-campo' }, h('span', { texto }), ...c);
    const caja = h('div', { class: 'ed-modal ds-modal', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'Crear USB arrancable' },
      h('h3', { texto: 'Crear USB arrancable' }),
      h('div', { class: 'ds-asistente' },
        h('p', { class: 'ds-peligro' }, ico('cerrar'), h('span', { texto: `Se borrará todo el contenido de ${etiquetaDe(disco)} (${nombre}). No se puede deshacer.` })),
        campo('Imágenes en Descargas y en tu carpeta', elegibles), campo('Imagen', conElegir(camino, { modo: 'abrir', titulo: 'Imagen para el USB arrancable', filtros: FILTRO_IMAGENES })), info,
        h('p', { class: 'ds-ayuda', texto: 'Acepta ISO e IMG (también comprimidas con xz, gzip o zstd), DMG e ISO de Windows. El instalador de macOS solo se puede crear desde una Mac.' }),
        h('label', { class: 'ds-marca' }, verificar, h('span', { texto: 'Comprobar lo grabado al terminar (tarda un poco más)' })),
        h('div', { class: 'ds-confirma' }, h('p', { class: 'ed-modal-texto', texto: `Para confirmar, escribe el nombre del dispositivo: ${nombre}` }), confirma), problema),
      h('div', { class: 'ed-modal-botones' }, cancelar, aceptar));
    const velo = h('div', { class: 'ed-velo' }, caja);
    contenedor.append(velo);

    let analisis = null, pedidoActual = 0;
    function validar() {
      const motivo = analisis?.problema || (analisis?.falta ? `Para leer esta imagen falta ${analisis.falta} en el sistema.` : '')
        || (analisis?.tamano_datos > disco.tamano ? `La imagen no entra en ${nombre}.` : '');
      problema.textContent = motivo; problema.hidden = !motivo;
      aceptar.disabled = cancelar.disabled || !analisis || analisis.ruta !== camino.value.trim() || !!motivo || confirma.value.trim() !== nombre;
    }
    async function revisar() {
      const ruta = camino.value.trim();
      const n = ++pedidoActual;
      analisis = null;
      if (!ruta) { info.textContent = 'Elige una imagen de la lista o escribe su ruta.'; validar(); return; }
      info.textContent = 'Revisando la imagen…';
      validar();
      try {
        const a = await api('/api/discos/analizar', { params: { ruta } });
        if (n !== pedidoActual) return;
        analisis = a;
        const tam = a.tamano_datos != null ? bytes(a.tamano_datos) : `${bytes(a.tamano)} comprimida`;
        info.textContent = `${FORMATOS[a.formato] ?? a.formato}${a.etiqueta ? ` «${a.etiqueta}»` : ''} · ${tam}. ${TIPOS[a.tipo] ?? ''}`;
      } catch (e) {
        if (n !== pedidoActual) return;
        info.textContent = e.message;
      }
      validar();
    }
    let espera;
    camino.addEventListener('input', () => { elegibles.value = ''; clearTimeout(espera); espera = setTimeout(revisar, 300); validar(); });
    elegibles.addEventListener('change', () => { camino.value = elegibles.value; revisar(); });
    confirma.addEventListener('input', validar);
    const cerrar = () => { clearTimeout(espera); velo.remove(); lista.focus(); };
    cancelar.addEventListener('click', cerrar);
    velo.addEventListener('keydown', e => { if (e.key === 'Escape' && !D.trabajo) { e.stopPropagation(); cerrar(); } });
    api('/api/discos/imagenes').then(r => {
      const imagenes = r.imagenes ?? [];
      elegibles.replaceChildren(...imagenes.map(i => h('option', { value: i.ruta, texto: `${i.nombre} · ${bytes(i.tamano)}`, title: i.ruta })));
      if (!imagenes.length) elegibles.replaceChildren(h('option', { disabled: true, texto: 'No hay imágenes en Descargas ni en tu carpeta.' }));
    }).catch(() => elegibles.replaceChildren(h('option', { disabled: true, texto: 'No se pudieron buscar imágenes.' })));
    elegibles.focus();

    aceptar.addEventListener('click', async () => {
      aceptar.disabled = true; cancelar.disabled = true;
      const pedido = { imagen: camino.value.trim(), ruta, confirmar: confirma.value.trim(), tamano: disco.tamano, serie: disco.serie, verificar: verificar.checked };
      let r;
      try { r = await api('/api/discos/grabar', { metodo: 'POST', json: pedido }); }
      catch (e) { problema.textContent = e.message; problema.hidden = false; cancelar.disabled = false; return; }
      seguir(r.trabajo, velo, caja, nombre, { titulo: analisis?.tipo === 'windows' ? 'Preparando el USB de Windows…' : 'Grabando la imagen…', fallo: 'No se pudo crear el USB' });
    });
  }

  /** Muestra el avance del trabajo hasta que termina. */
  async function seguir(id, velo, caja, nombre, { titulo, fallo }) {
    D.trabajo = id;
    const fase = h('p', { class: 'ed-modal-texto', texto: 'Preparando…' });
    const barra = h('progress', { class: 'ds-progreso', 'aria-label': 'Progreso', max: 1 });
    const tiempo = h('p', { class: 'ds-ayuda' });
    const cerrar = h('button', { type: 'button', class: 'aj-boton principal', texto: 'Cerrar', hidden: true, onclick: () => { velo.remove(); lista.focus(); } });
    caja.replaceChildren(h('h3', { texto: titulo }), h('p', { class: 'ds-peligro' }, ico('cerrar'), h('span', { texto: `No desconectes ${nombre} ni apagues el equipo hasta que termine.` })), fase, barra, tiempo, h('div', { class: 'ed-modal-botones' }, cerrar));
    const t0 = Date.now();
    for (;;) {
      await new Promise(r => setTimeout(r, 800));
      let e;
      try { e = await api('/api/discos/trabajo', { params: { id } }); } catch (x) { if (x.estado === 404) { e = { fase: 'fallido', mensaje: 'Se perdió el seguimiento del trabajo.', activo: false }; } else continue; }
      fase.textContent = e.mensaje;
      if (e.progreso != null && e.activo) { barra.max = 1; barra.value = e.progreso; } else if (e.activo) barra.removeAttribute('value');
      tiempo.textContent = `${Math.round((Date.now() - t0) / 1000)} s${e.progreso != null && e.activo ? ` · ${Math.round(e.progreso * 100)} %` : ''}`;
      if (!e.activo) {
        D.trabajo = null;
        const bien = e.fase === 'terminado';
        caja.querySelector('h3').textContent = bien ? 'Listo' : fallo;
        barra.max = 1; barra.value = bien ? 1 : 0;
        fase.className = 'ed-modal-texto' + (bien ? '' : ' ds-problema');
        cerrar.hidden = false; cerrar.focus();
        await refrescar(true);
        return;
      }
    }
  }

  // ---------------------------------------------------------------- superficie y SMART
  /** Estados de una celda del mapa, en el orden de `Celda` en `src/discos/superficie.rs` ('0' a '4'). */
  const ESTADOS_CELDA = [
    { clase: 'pendiente', texto: 'Sin leer' },
    { clase: 'bien', texto: 'Se lee bien' },
    { clase: 'lenta', texto: 'Lenta (el disco reintentó)' },
    { clase: 'reparada', texto: 'Reparada' },
    { clase: 'rota', texto: 'Ilegible' },
  ];

  async function revisarSuperficie(d) {
    if (D.trabajo || D.eliminando) { await avisar('Trabajo en curso', 'Espera a que termine el trabajo en curso.'); return; }
    const smart = h('div', { class: 'ds-smart' }, h('p', { class: 'ds-ayuda', texto: 'Consultando SMART…' }));
    const fase = h('p', { class: 'ed-modal-texto', texto: montado(d)
      ? 'Desmonta el disco (todas sus particiones) para revisarlo.'
      : 'La revisión lee todo el disco sin escribir nada. En un disco mecánico grande puede tardar horas, y cada sector ilegible demora unos segundos más.' });
    const barra = h('progress', { class: 'ds-progreso', 'aria-label': 'Progreso', max: 1, value: 0 });
    const mapa = h('canvas', { class: 'ds-mapa', role: 'img', 'aria-label': 'Mapa de sectores' });
    const leyenda = h('div', { class: 'ds-leyenda' });
    const reparacion = h('div', { class: 'ds-asistente', hidden: true });
    const cancelar = h('button', { type: 'button', class: 'aj-boton', texto: 'Cancelar', hidden: true });
    const cerrar = h('button', { type: 'button', class: 'aj-boton', texto: 'Cerrar', onclick: () => { velo.remove(); lista.focus(); } });
    const empezar = h('button', { type: 'button', class: 'aj-boton principal', texto: 'Revisar superficie' });
    empezar.disabled = montado(d);
    const caja = h('div', { class: 'ed-modal ds-modal ds-superficie', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'Revisar superficie' },
      h('h3', { texto: `Superficie de ${etiquetaDe(d)}` }), smart, fase, barra, mapa, leyenda, reparacion,
      h('div', { class: 'ed-modal-botones' }, cancelar, cerrar, empezar));
    const velo = h('div', { class: 'ed-velo' }, caja);
    contenedor.append(velo);
    (empezar.disabled ? cerrar : empezar).focus();
    pintarMapa(mapa, leyenda, null);
    cargarSmart(d, smart);
    let id = null;

    cancelar.onclick = async () => {
      cancelar.disabled = true;
      try { await api('/api/discos/superficie/cancelar', { metodo: 'POST', json: { id } }); } catch (e) { fase.textContent = e.message; }
    };
    empezar.onclick = async () => {
      empezar.disabled = true;
      try { ({ id } = await api('/api/discos/superficie', { metodo: 'POST', json: { ruta: d.ruta, tamano: d.tamano, serie: d.serie ?? null } })); }
      catch (e) { fase.textContent = e.message; fase.className = 'ed-modal-texto ds-problema'; empezar.disabled = false; return; }
      await seguirRevision();
    };

    // Sigue la revisión (o la reparación) hasta que termina; si se cierra la ventana, sigue en segundo plano y la lista se refresca al final.
    async function seguirRevision() {
      D.trabajo = id;
      empezar.hidden = true; reparacion.hidden = true;
      cancelar.hidden = false; cancelar.disabled = false;
      fase.className = 'ed-modal-texto';
      let e;
      for (;;) {
        await new Promise(r => setTimeout(r, 700));
        try { e = await api('/api/discos/superficie/estado', { params: { id } }); }
        catch (x) { if (x.estado === 404) e = { activo: false, fase: 'fallido', mensaje: 'Se perdió el seguimiento de la revisión.' }; else continue; }
        fase.textContent = e.mensaje;
        if (e.progreso != null) barra.value = e.progreso;
        if (e.celdas) pintarMapa(mapa, leyenda, e);
        if (!e.activo) break;
      }
      D.trabajo = null;
      cancelar.hidden = true;
      if (e.fase === 'fallido') fase.className = 'ed-modal-texto ds-problema';
      else barra.value = 1;
      empezar.hidden = false; empezar.disabled = false; empezar.textContent = 'Revisar de nuevo';
      if (e.fase === 'terminado' && e.ilegibles > 0) ofrecerReparacion(e);
      cargarSmart(d, smart);
      await refrescar(true);
    }

    function ofrecerReparacion(e) {
      const n = e.ilegibles;
      const campo = h('input', { class: 'aj-campo', type: 'text', autocomplete: 'off', spellcheck: 'false', placeholder: d.nombre });
      const boton = h('button', { type: 'button', class: 'aj-boton peligro', texto: n === 1 ? 'Reparar 1 sector' : `Reparar ${n} sectores` });
      boton.disabled = true;
      campo.addEventListener('input', () => { boton.disabled = campo.value.trim() !== d.nombre; });
      boton.onclick = async () => {
        boton.disabled = true;
        try { await api('/api/discos/superficie/reparar', { metodo: 'POST', json: { id, confirmar: campo.value.trim() } }); }
        catch (x) { fase.textContent = x.message; fase.className = 'ed-modal-texto ds-problema'; boton.disabled = false; return; }
        await seguirRevision();
      };
      reparacion.replaceChildren(
        h('p', { class: 'ds-peligro' }, ico('cerrar'), h('span', { texto: `Reparar escribe ceros solo en ${n === 1 ? 'el sector ilegible' : `los ${n} sectores ilegibles`}: lo que tenían ya no se puede leer, y el resto del disco no se toca. Al escribirlos, el disco los reemplaza por sectores de reserva. Si un archivo usaba esos sectores, quedará con esa parte en blanco.` })),
        h('label', { class: 'ds-campo' }, h('span', { texto: `Escribe ${d.nombre} para confirmar.` }), campo),
        h('div', { class: 'ed-modal-botones' }, boton));
      reparacion.hidden = false;
    }
  }

  /** Dibuja el mapa de sectores: una celda por tramo del disco, del color de lo peor que se encontró en él. */
  function pintarMapa(canvas, leyenda, e) {
    const celdas = e?.celdas ?? '0'.repeat(400);
    const n = celdas.length;
    const ancho = canvas.clientWidth || 640;
    const columnas = Math.max(1, Math.min(n, Math.floor(ancho / 9)));
    const lado = Math.max(3, Math.floor(ancho / columnas));
    const filas = Math.ceil(n / columnas);
    const ppp = window.devicePixelRatio || 1;
    canvas.width = Math.round(columnas * lado * ppp);
    canvas.height = Math.round(filas * lado * ppp);
    canvas.style.height = `${filas * lado}px`;
    const ctx = canvas.getContext('2d');
    ctx.scale(ppp, ppp);
    const estilo = getComputedStyle(canvas);
    const colores = ESTADOS_CELDA.map(x => estilo.getPropertyValue(`--ds-${x.clase}`).trim() || '#888');
    const cuenta = ESTADOS_CELDA.map(() => 0);
    for (let i = 0; i < n; i++) {
      const k = Math.min(Number(celdas[i]) || 0, ESTADOS_CELDA.length - 1);
      cuenta[k]++;
      ctx.fillStyle = colores[k];
      ctx.fillRect((i % columnas) * lado, Math.floor(i / columnas) * lado, lado - 1, lado - 1);
    }
    const claves = ESTADOS_CELDA.map((x, k) => h('span', { class: `ds-muestra ds-${x.clase}` }, h('i', {}), h('span', { texto: e ? `${x.texto}: ${cuenta[k]}` : x.texto })));
    const detalle = e ? [h('span', { class: 'ds-ayuda', texto: `Cada cuadro es ${bytes(e.celda)} del disco.${e.ilegibles ? ` Sectores ilegibles: ${e.ilegibles}.` : ''}${e.reparados ? ` Reparados: ${e.reparados}.` : ''}` })] : [];
    leyenda.replaceChildren(...claves, ...detalle);
    canvas.setAttribute('aria-label', e ? `Mapa de sectores: ${ESTADOS_CELDA.map((x, k) => `${x.texto} ${cuenta[k]}`).join(', ')}` : 'Mapa de sectores, sin leer');
  }

  async function cargarSmart(d, nodo) {
    let s;
    try { s = await api('/api/discos/smart', { params: { ruta: d.ruta } }); }
    catch (e) { nodo.replaceChildren(h('p', { class: 'ds-ayuda', texto: `No se pudo consultar SMART: ${e.message}` })); return; }
    if (!s.disponible) { nodo.replaceChildren(h('p', { class: 'ds-ayuda', texto: `SMART: ${s.motivo}` })); return; }
    const datos = [
      s.temperatura != null ? `${s.temperatura} °C` : null,
      s.horas ? `${s.horas} h encendido` : null,
      s.reasignados != null ? `${s.reasignados} sectores reasignados` : null,
      s.pendientes != null ? `${s.pendientes} pendientes` : null,
      s.incorregibles != null ? `${s.incorregibles} incorregibles` : null,
    ].filter(Boolean);
    nodo.replaceChildren(h('p', { class: `ds-smart-estado ds-smart-${s.estado}`, texto: s.resumen }),
      h('p', { class: 'ds-ayuda ds-smart-datos', texto: datos.join(' · ') }));
  }

  // ---------------------------------------------------------------- recuperar archivos
  const TIPOS_RECUPERAR = [{ id: 'png', nombre: 'PNG' }, { id: 'jpg', nombre: 'JPEG' }, { id: 'pdf', nombre: 'PDF' }, { id: 'zip', nombre: 'ZIP' }, { id: 'docx', nombre: 'Word (DOCX)' }, { id: 'xlsx', nombre: 'Excel (XLSX)' }, { id: 'doc', nombre: 'Word (DOC)' }, { id: 'xls', nombre: 'Excel (XLS)' }, { id: 'rar', nombre: 'RAR' }];
  const RECUPERAR = '/api/discos/recuperacion/';
  const MOTIVOS = { 'ya existe': 'ya existía', 'no existe': 'no existe', 'no se pudo leer': 'no se pudo leer', 'no se pudo crear': 'no se pudo crear', 'no se pudo copiar': 'no se pudo copiar', 'no es un archivo común': 'no es un archivo común' };

  /** Asistente «Recuperar archivos…»: busca por firmas (PhotoRec) en una imagen, nunca en el disco mismo. Con un dispositivo (`disp`), lo copia primero
   *  entero a una imagen abriéndolo solo para leer. Revisa, elige y exporta candidatos. */
  async function recuperar(disp = null) {
    if (D.eliminando) return;
    let cap;
    try { cap = await api(RECUPERAR + 'capacidad'); } catch (e) { await avisar('No se puede recuperar archivos', e.message); return; }
    if (disp && !cap.origenes?.includes('dispositivo')) { await avisar('No se puede recuperar archivos', 'Recuperar desde un dispositivo no está disponible en este sistema. Usa una imagen.'); return; }
    const caja = h('div', { class: 'ed-modal ds-modal', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'Recuperar archivos' });
    const velo = h('div', { class: 'ed-velo' }, caja);
    contenedor.append(velo);
    let ocupado = false, abierto = true;
    const cerrar = () => { abierto = false; velo.remove(); lista.focus(); };
    velo.addEventListener('keydown', e => { if (e.key === 'Escape' && !ocupado) { e.stopPropagation(); cerrar(); } });
    const campo = (texto, ...c) => h('label', { class: 'ds-campo' }, h('span', { texto }), ...c);
    const boton = (texto, onclick, clase = '') => h('button', { type: 'button', class: 'aj-boton ' + clase, texto, onclick });
    const problema = () => h('p', { class: 'ds-problema', role: 'alert', hidden: true });
    const mostrar = (p, texto) => { p.textContent = texto; p.hidden = !texto; };
    const espera = ms => new Promise(r => setTimeout(r, ms));
    const METODOS = { firmas: 'Por contenido (PhotoRec): encuentra más tipos de archivo, sin nombres ni carpetas', nombres: 'Con sus nombres y carpetas (Sleuth Kit): para discos con el sistema de archivos aún intacto' };
    /** Elección del método de búsqueda: solo aparece si el sistema ofrece más de uno. `valor()` es el elegido; `alCambiar` avisa para ocultar lo que solo vale por contenido. */
    function elegirMetodo(alCambiar) {
      const ofrecidos = (cap.metodos?.length ? cap.metodos : ['firmas']).filter(m => METODOS[m]);
      let actual = ofrecidos[0];
      const opciones = ofrecidos.map(m => {
        const radio = h('input', { type: 'radio', name: 'ds-metodo', value: m, checked: m === actual });
        radio.addEventListener('change', () => { actual = m; alCambiar(m); });
        return h('label', { class: 'ds-marca' }, radio, h('span', { texto: METODOS[m] }));
      });
      alCambiar(actual);
      return { valor: () => actual, nodo: ofrecidos.length > 1 ? h('div', { class: 'ds-campo' }, h('span', { texto: 'Cómo buscar' }), ...opciones) : null };
    }

    // 1. Proteger el origen y elegir la imagen
    function elegirImagen() {
      const elegibles = h('select', { class: 'aj-campo', 'aria-label': 'Imágenes encontradas', size: '5' });
      const camino = h('input', { class: 'aj-campo', type: 'text', 'aria-label': 'Ruta de la imagen', autocomplete: 'off', spellcheck: 'false', placeholder: '/home/solh/Descargas/disco.img' });
      const marcas = TIPOS_RECUPERAR.map(t => ({ ...t, caja: h('input', { type: 'checkbox', checked: true, 'aria-label': t.nombre }) }));
      const discos = h('select', { class: 'aj-campo', 'aria-label': 'Discos conectados', size: '4' });
      let candidatos = [];
      const usarDisco = boton('Recuperar de este disco…', () => { const d = candidatos.find(x => x.ruta === discos.value); if (d) elegirDispositivo(d); else mostrar(falla, 'Elige un disco de la lista.'); });
      usarDisco.disabled = true;
      const falla = problema();
      const seguir = boton('Preparar', null, 'principal');
      seguir.disabled = !cap.disponible;
      if (!cap.disponible) mostrar(falla, cap.motivo || 'La recuperación no está disponible.');
      const tiposCaja = h('div', { class: 'ds-campo' }, h('span', { texto: 'Tipos de archivo a buscar' }), h('div', { class: 'ds-marca' }, ...marcas.map(m => h('label', { class: 'ds-marca' }, m.caja, h('span', { texto: m.nombre })))));
      const metodo = elegirMetodo(m => { tiposCaja.hidden = m !== 'firmas'; });
      caja.replaceChildren(h('h3', { texto: 'Recuperar archivos' }), h('div', { class: 'ds-asistente' },
        h('p', { class: 'ds-peligro' }, ico('cerrar'), h('span', { texto: 'Deja de usar el disco original: no lo formatees, repares ni guardes archivos en él. Aquí se trabaja con una imagen (copia) del disco, nunca con el disco mismo.' })),
        campo('Imágenes en Descargas y en tu carpeta', elegibles), campo('Imagen', conElegir(camino, { modo: 'abrir', titulo: 'Imagen donde buscar archivos', filtros: FILTRO_IMAGENES })),
        h('p', { class: 'ds-ayuda', texto: 'Acepta imágenes sin comprimir (IMG, RAW o ISO). Por contenido no se recuperan nombres ni carpetas; con nombres solo vuelven los que no se sobrescribieron. Lo que ya se sobrescribió no vuelve.' }),
        ...(cap.disponible && cap.origenes?.includes('dispositivo') ? [campo('O un disco conectado (SOLH lo lee sin tocarlo)', discos), usarDisco] : []),
        metodo.nodo, tiposCaja,
        falla),
      h('div', { class: 'ed-modal-botones' }, boton('Cancelar', cerrar), seguir));
      api('/api/discos/imagenes').then(r => {
        const imagenes = r.imagenes ?? [];
        elegibles.replaceChildren(...imagenes.map(i => h('option', { value: i.ruta, texto: `${i.nombre} · ${bytes(i.tamano)}`, title: i.ruta })));
        if (!imagenes.length) elegibles.replaceChildren(h('option', { disabled: true, texto: 'No hay imágenes en Descargas ni en tu carpeta.' }));
      }).catch(() => elegibles.replaceChildren(h('option', { disabled: true, texto: 'No se pudieron buscar imágenes.' })));
      if (cap.disponible && cap.origenes?.includes('dispositivo')) {
        api(RECUPERAR + 'dispositivos').then(r => {
          candidatos = r.dispositivos ?? [];
          discos.replaceChildren(...candidatos.map(d => h('option', { value: d.ruta, texto: `${etiquetaDe(d)} · ${d.ruta}${d.extraible ? '' : ' · interno'}${montado(d) ? ' · montado' : ''}`, title: d.ruta })));
          if (!candidatos.length) discos.replaceChildren(h('option', { disabled: true, texto: 'No hay otros discos conectados.' }));
          usarDisco.disabled = !candidatos.length;
        }).catch(() => discos.replaceChildren(h('option', { disabled: true, texto: 'No se pudieron buscar discos.' })));
      }
      elegibles.addEventListener('change', () => { camino.value = elegibles.value; });
      camino.addEventListener('input', () => { elegibles.value = ''; mostrar(falla, ''); });
      seguir.addEventListener('click', async () => {
        const tipos = marcas.filter(m => m.caja.checked).map(m => m.id);
        if (!camino.value.trim()) { mostrar(falla, 'Elige una imagen o escribe su ruta.'); return; }
        if (metodo.valor() === 'firmas' && !tipos.length) { mostrar(falla, 'Elige al menos un tipo de archivo.'); return; }
        seguir.disabled = true;
        try { revisarPlan(await api(RECUPERAR + 'plan', { metodo: 'POST', json: { imagen: camino.value.trim(), metodo: metodo.valor(), ...(metodo.valor() === 'firmas' ? { tipos } : {}) } })); }
        catch (e) { mostrar(falla, e.message); seguir.disabled = false; }
      });
      elegibles.focus();
    }

    // 1b. Elegido un dispositivo extraíble: se lee solo, se copia a una imagen y se analiza la copia
    function elegirDispositivo(d, carpeta = '') {
      const marcas = TIPOS_RECUPERAR.map(t => ({ ...t, caja: h('input', { type: 'checkbox', checked: true, 'aria-label': t.nombre }) }));
      const falla = problema();
      const tiposCaja = h('div', { class: 'ds-campo' }, h('span', { texto: 'Tipos de archivo a buscar' }), h('div', { class: 'ds-marca' }, ...marcas.map(m => h('label', { class: 'ds-marca' }, m.caja, h('span', { texto: m.nombre })))));
      const metodo = elegirMetodo(m => { tiposCaja.hidden = m !== 'firmas'; });
      const destino = h('input', { class: 'aj-campo', type: 'text', value: carpeta, list: 'ds-recuperar-destinos',
        autocomplete: 'off', spellcheck: 'false', placeholder: '/run/media/solh/Mi disco' });
      const montajes = D.dispositivos.filter(x => x.ruta !== d.ruta)
        .flatMap(x => [...x.montajes, ...x.particiones.flatMap(p => p.montajes)])
        .filter(ruta => ruta.startsWith('/run/media/') || ruta.startsWith('/media/'));
      const opciones = h('datalist', { id: 'ds-recuperar-destinos' },
        ...[...new Set([cap.carpeta_personal, ...montajes].filter(Boolean))].map(value => h('option', { value })));
      const seguir = boton('Preparar', null, 'principal');
      seguir.disabled = !cap.disponible || montado(d);
      if (!cap.disponible) mostrar(falla, cap.motivo || 'La recuperación no está disponible.');
      else if (montado(d)) mostrar(falla, 'El dispositivo está montado. Cierra lo que tengas abierto en él y usa «Desmontar todo»; SOLH no lo monta ni lo toca durante la recuperación.');
      caja.replaceChildren(h('h3', { texto: 'Recuperar archivos del dispositivo' }), h('div', { class: 'ds-asistente' },
        h('p', { class: 'ds-peligro' }, ico('cerrar'), h('span', { texto: 'Deja de usar el dispositivo: no lo formatees ni guardes archivos en él. SOLH solo lo lee: lo copia entero a una imagen en el destino elegido y busca en la copia.' })),
        h('p', { class: 'ed-modal-texto', texto: `${etiquetaDe(d)} · ${d.ruta}${d.extraible === false ? ' · disco interno' : ''}` }),
        ...(d.extraible === false ? [h('p', { class: 'ds-ayuda', texto: 'Es un disco interno: SOLH lo abre solo para leer, pero la copia y el análisis pueden tardar mucho y ocupan tanto espacio libre como el disco entero.' })] : []),
        h('p', { class: 'ds-ayuda', texto: 'La copia puede tardar y ocupa tanto espacio como el dispositivo. Por contenido no se recuperan nombres ni carpetas; con nombres solo vuelven los que no se sobrescribieron. Lo que ya se sobrescribió no vuelve.' }),
        campo('Carpeta para el respaldo y los archivos recuperados', conElegir(destino, { modo: 'carpeta', titulo: 'Carpeta para el respaldo y los archivos recuperados', crearCarpeta: true })), opciones,
        h('p', { class: 'ds-ayuda', texto: 'Usa «Elegir…», una unidad montada de la lista o escribe la ruta de una carpeta existente. Usa un disco distinto del que quieres recuperar.' }),
        metodo.nodo, tiposCaja,
        falla),
      h('div', { class: 'ed-modal-botones' }, boton('Cancelar', cerrar), seguir));
      seguir.addEventListener('click', async () => {
        const carpeta = destino.value.trim();
        if (!carpeta) { mostrar(falla, 'Elige una carpeta para el respaldo y los archivos recuperados.'); destino.focus(); return; }
        const tipos = marcas.filter(m => m.caja.checked).map(m => m.id);
        if (metodo.valor() === 'firmas' && !tipos.length) { mostrar(falla, 'Elige al menos un tipo de archivo.'); return; }
        seguir.disabled = true;
        try { revisarPlan(await api(RECUPERAR + 'plan', { metodo: 'POST', json: { destino: carpeta, dispositivo: d.ruta, tamano: d.tamano, serie: d.serie ?? undefined, metodo: metodo.valor(), ...(metodo.valor() === 'firmas' ? { tipos } : {}) } }), () => elegirDispositivo(d, carpeta)); }
        catch (e) { mostrar(falla, e.message); seguir.disabled = false; }
      });
      seguir.focus();
    }

    // 2. Revisar el plan antes de empezar
    function revisarPlan(plan, atras = elegirImagen) {
      const falla = problema();
      const empezar = boton('Buscar archivos', null, 'principal');
      caja.replaceChildren(h('h3', { texto: 'Revisar antes de empezar' }), h('div', { class: 'ds-asistente' },
        h('p', { class: 'ed-modal-texto', texto: plan.origen ? `Dispositivo: ${[plan.origen.modelo, plan.origen.dispositivo].filter(Boolean).join(' · ')} (${bytes(plan.origen.tamano)})` : `Imagen: ${plan.imagen.nombre} (${bytes(plan.imagen.tamano)})` }),
        h('p', { class: 'ed-modal-texto', texto: plan.metodo === 'nombres' ? 'Método: con nombres y carpetas (Sleuth Kit)' : `Tipos: ${plan.tipos.map(t => TIPOS_RECUPERAR.find(x => x.id === t)?.nombre ?? t).join(', ')}` }),
        h('p', { class: 'ed-modal-texto', texto: `Espacio para los resultados: se reservan hasta ${bytes(plan.necesita)} y hay ${bytes(plan.libre)} libres.` }),
        plan.destino ? h('p', { class: 'ed-modal-texto', texto: `Destino del respaldo y los archivos: ${plan.destino}` }) : null,
        h('ul', { class: 'ds-ayuda' }, ...plan.avisos.map(a => h('li', { texto: a }))),
        h('p', { class: 'ds-ayuda', texto: `Este plan vale ${Math.round(plan.vence_en / 60)} minutos.` }), falla),
      h('div', { class: 'ed-modal-botones' }, boton('Atrás', atras), empezar));
      empezar.addEventListener('click', async () => {
        empezar.disabled = true;
        try { analizar((await api(RECUPERAR + 'trabajos', { metodo: 'POST', json: { plan: plan.plan } })).trabajo, !!plan.origen, plan.destino); }
        catch (e) { mostrar(falla, e.message); empezar.disabled = false; }
      });
      empezar.focus();
    }

    // 3. Copiar (solo de un dispositivo) y analizar: el avance sale de bytes copiados y de lo que ya hay en disco, no del texto de PhotoRec
    async function analizar(id, copia = false, destino = null) {
      const ubicacion = destino ? `${destino.replace(/\/$/, '')}/solh-recuperacion-${id}` : null;
      ocupado = true;
      const fase = h('p', { class: 'ed-modal-texto', texto: copia ? 'Copiando el dispositivo (solo lectura)…' : 'Buscando archivos…' });
      const cuenta = h('p', { class: 'ds-ayuda', 'aria-live': 'polite' });
      const barra = h('progress', { class: 'ds-progreso', 'aria-label': 'Buscando' });
      const cancelar = boton('Cancelar la búsqueda', async () => {
        cancelar.disabled = true;
        try { await api(RECUPERAR + 'cancelar', { metodo: 'POST', json: { id } }); } catch (e) { fase.textContent = e.message; }
      });
      caja.replaceChildren(h('h3', { texto: copia ? 'Recuperando archivos…' : 'Buscando archivos…' }), fase, barra, cuenta, h('div', { class: 'ed-modal-botones' }, cancelar));
      let e;
      for (;;) {
        await espera(1000);
        if (!abierto) return;
        try { e = await api(RECUPERAR + 'trabajo', { params: { id } }); } catch (x) { if (x.estado === 404) { e = { estado: 'fallido', activo: false, mensaje: 'Se perdió el seguimiento del análisis.', encontrados: 0 }; } else continue; }
        fase.textContent = e.mensaje;
        if (e.estado === 'adquiriendo') { barra.max = e.tamano_imagen || 1; barra.value = e.adquirido; cuenta.textContent = `${bytes(e.adquirido)} de ${bytes(e.tamano_imagen)} copiados · ${e.segundos} s`; }
        else { barra.removeAttribute('value'); cuenta.textContent = `${e.encontrados} candidato(s) · ${bytes(e.bytes)} · ${e.segundos} s`; }
        if (!e.activo) break;
      }
      ocupado = false;
      if (e.encontrados > 0 && e.estado !== 'fallido') { resultados(id, e, destino, ubicacion); return; }
      const bien = e.estado === 'terminado' || e.estado === 'cancelado';
      const respaldo = ubicacion && e.adquirido === e.tamano_imagen && e.codigo !== 'escritura'
        ? h('p', { class: 'ds-ayuda', texto: `Imagen y carpeta del trabajo: ${ubicacion}` }) : null;
      caja.replaceChildren(h('h3', { texto: bien ? 'Sin resultados' : 'No se pudo completar' }), h('p', { class: 'ed-modal-texto' + (bien ? '' : ' ds-problema'), texto: e.mensaje }), respaldo,
        h('div', { class: 'ed-modal-botones' }, boton(ubicacion ? 'Olvidar el trabajo' : 'Eliminar el trabajo', async () => { try { await api(RECUPERAR + 'eliminar', { metodo: 'POST', json: { id } }); } catch { /* ya no está */ } cerrar(); }), boton('Cerrar', cerrar, 'principal')));
    }

    // 4. Revisar los candidatos y exportar
    async function resultados(id, estado, carpeta = null, ubicacion = null) {
      const elegidos = new Set();
      const cuerpo = h('tbody');
      const todos = h('input', { type: 'checkbox', 'aria-label': 'Elegir todos los de la página' });
      const mas = boton('Cargar más', () => cargar());
      const destino = h('input', { class: 'aj-campo', type: 'text', 'aria-label': 'Carpeta de destino', autocomplete: 'off', spellcheck: 'false', placeholder: '/home/solh/Documentos', value: carpeta ?? '' });
      const exportar = boton('Exportar lo elegido', null, 'principal');
      const falla = problema();
      const informe = h('p', { class: 'ds-ayuda', role: 'status', 'aria-live': 'polite' });
      let siguiente = 0, cargando = false;
      const fila = r => {
        const nombre = r.original ?? r.nombre;
        const c = h('input', { type: 'checkbox', 'aria-label': `Elegir ${nombre}` });
        c.addEventListener('change', () => { if (c.checked) elegidos.add(r.id); else elegidos.delete(r.id); sincronizar(); });
        return h('tr', {}, h('td', {}, c), h('td', { texto: nombre, title: nombre }), h('td', { texto: r.tipo === 'otro' ? '' : r.tipo.toUpperCase() }), h('td', { texto: bytes(r.tamano) }), h('td', { class: 'ds-sin', texto: 'candidato' }));
      };
      const sincronizar = () => { exportar.disabled = !elegidos.size || !destino.value.trim(); exportar.textContent = elegidos.size ? `Exportar ${elegidos.size} archivo(s)` : 'Exportar lo elegido'; };
      async function cargar() {
        if (cargando) return;
        cargando = true; mas.disabled = true;
        try {
          const r = await api(RECUPERAR + 'resultados', { params: { id, cursor: String(siguiente), limite: '50' } });
          cuerpo.append(...r.resultados.map(fila));
          siguiente = r.siguiente ?? 0; mas.hidden = r.siguiente == null; mostrar(falla, '');
        } catch (e) { mostrar(falla, e.message); }
        cargando = false; mas.disabled = false;
      }
      todos.addEventListener('change', () => {
        for (const c of cuerpo.querySelectorAll('input[type=checkbox]')) { if (c.checked !== todos.checked) c.click(); }
      });
      destino.addEventListener('input', sincronizar);
      exportar.addEventListener('click', async () => {
        exportar.disabled = true; mostrar(falla, '');
        try {
          const r = await api(RECUPERAR + 'exportar', { metodo: 'POST', json: { id, ids: [...elegidos].sort((a, b) => a - b), destino: destino.value.trim() } });
          const motivos = {};
          for (const o of r.omitidos) motivos[o.motivo] = (motivos[o.motivo] ?? 0) + 1;
          const omitidos = Object.entries(motivos).map(([m, n]) => `${n} ${MOTIVOS[m] ?? m}`).join(', ');
          informe.textContent = `${r.exportados} archivo(s) copiado(s) a ${r.destino}${omitidos ? `; no se copiaron: ${omitidos}` : ''}.`;
        } catch (e) { mostrar(falla, e.message); }
        sincronizar();
      });
      caja.replaceChildren(h('h3', { texto: estado.estado === 'terminado' ? 'Resultados' : 'Resultados parciales' }), h('div', { class: 'ds-asistente' },
        h('p', { class: 'ed-modal-texto', texto: `${estado.mensaje} Son candidatos identificados por su firma: pueden estar incompletos o dañados, y la lista puede incluir archivos que no estaban borrados. No se abren ni se muestran.` }),
        ubicacion ? h('p', { class: 'ds-ayuda', texto: `Respaldo y archivos recuperados: ${ubicacion}. Olvidar el trabajo no borra esa carpeta.` }) : null,
        h('table', { class: 'ds-tabla' }, h('thead', {}, h('tr', {}, h('th', {}, todos), h('th', { texto: 'Nombre' }), h('th', { texto: 'Tipo' }), h('th', { texto: 'Tamaño' }), h('th', { texto: 'Estado' }))), cuerpo), mas,
        campo('Carpeta de destino (dentro de tu carpeta personal o de una unidad externa)', conElegir(destino, { modo: 'carpeta', titulo: 'Carpeta de destino', crearCarpeta: true })), falla, informe),
      h('div', { class: 'ed-modal-botones' }, boton(ubicacion ? 'Olvidar el trabajo' : 'Eliminar el trabajo', async () => {
        try { await api(RECUPERAR + 'eliminar', { metodo: 'POST', json: { id } }); cerrar(); } catch (e) { mostrar(falla, e.message); }
      }), boton('Cerrar', cerrar), exportar));
      sincronizar();
      await cargar();
    }

    if (disp) elegirDispositivo(disp); else elegirImagen();
  }

  // ---------------------------------------------------------------- estado
  let firma = '';
  async function refrescar(forzar = false) {
    if (D.trabajo && !forzar) return;
    try {
      const r = await api('/api/discos', forzar ? { params: { renovar: '1' } } : {});
      const cambio = JSON.stringify(D.disponibles) !== JSON.stringify(r.disponibles ?? {});
      D.dispositivos = r.dispositivos; D.ocultos = r.ocultos; D.disponibles = r.disponibles ?? {}; D.error = null;
      if (cambio) contenedor.dispatchEvent(new Event('discos-herramientas'));
    } catch (e) {
      D.error = e?.message || 'Error de comunicación con el servicio.';
      pintarNota();
      return;
    }
    pintarNota();
    const nueva = JSON.stringify([D.dispositivos, D.ocultos]);
    if (nueva === firma && !forzar) return;
    firma = nueva;
    if (!dispositivo(D.elegido)) D.elegido = D.dispositivos[0]?.nombre ?? null;
    pintarLista(); pintarDetalle();
  }
  contenedor.addEventListener('keydown', e => { if (e.key === 'F5') { e.preventDefault(); refrescar(true); } });
  const intervalo = setInterval(() => { if (!contenedor.isConnected) { clearInterval(intervalo); return; } if (contenedor.closest('.app.activa') && !document.hidden) refrescar(); }, 3000);
  senal?.addEventListener('abort', () => clearInterval(intervalo));
  await refrescar(true);
  return {
    cerrar() { clearInterval(intervalo); },
    mostrar() { if (!contenedor.contains(document.activeElement)) lista.focus({ preventScroll: true }); refrescar(); },
    /** Lo llama el escritorio con «Formatear…» del menú de una unidad en Archivos. */
    formatear,
  };
}
