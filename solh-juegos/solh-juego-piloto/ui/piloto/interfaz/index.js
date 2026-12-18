// Etapa 16 — interfaz opt-in de LH Piloto 2.0.
// Uso (desde ui/juego.js, sin tocar el motor):
//   const ui = new URLSearchParams(location.search).has('interfaz')
//     ? (await import('/apps/piloto/piloto/interfaz/index.js')).montarInterfaz(contenedor, { crearJuego, paso, crearPintor, crearSonido })
//     : null;
// Sin `?interfaz` este módulo no se carga: el título y el comportamiento originales quedan intactos.
import { PANTALLAS, NIVELES, MODOS, AVIONES15, IDS_AVIONES, MEDALLAS, AJUSTES_POR_OMISION, CONTROLES_ORIGINALES, minijefeDeNivel, enemigosPrevistos, objetivosDe } from './datos.js';
import { leerEstado, guardarEstado, exportarEstado, importarEstado, borrarEstado, normalizar } from './estado.js';
import { crearNavegacion } from './navigation/navegacion.js';
import { PANTALLAS_RENDER } from './screens/pantallas.js';
import { crearFoco, crearAnuncios, aplicarPreferencias, instalarTeclado } from './accessibility/accesibilidad.js';
import { transicion, pulso } from './animations/animaciones.js';
import { notificaciones, confirmacion } from './components/componentes.js';
import { h } from './components/dom.js';
import { resultadoDe, registrarResultado, evaluarLogros, siguienteNivel } from './progreso.js';
import { crearJuego as crearJuegoMotor, paso as pasoMotor, irANivel, saltarAlJefe } from '../mundo.js';
import { reglaDe, nivelInicial, siguienteEnSecuencia, prepararJuego, agotado, bonoDeTiempo, textoDeModo } from './modos.js';
import { crearPintor as crearPintorMotor } from '../dibujo.js';
import { crearSonido as crearSonidoMotor } from '../sonido.js';
import { leerPerfil as leerPerfilV2, guardarPerfil as guardarPerfilV2, aplicarEventos } from '../desbloqueos.js';
import { hudDe } from '../aviones.js';
import { ANCHO, ALTO } from '../constantes.js';

const URLS_CSS = ['theme.css', 'layout.css', 'responsive.css'].map(n => new URL(n, import.meta.url).href);
const PASO_MS = 1000 / 60;

function instalarCSS() {
  for (const href of URLS_CSS) {
    if (document.head.querySelector(`link[data-lh-css="${href}"]`)) continue;
    const l = document.createElement('link');
    l.rel = 'stylesheet'; l.href = href; l.dataset.lhCss = href;
    document.head.append(l);
  }
}

/**
 * Monta la interfaz completa dentro de `contenedor`.
 * @param {HTMLElement} contenedor
 * @param {object} opciones crearJuego, paso, crearPintor, crearSonido, leerPerfil, guardarPerfil, aviones, niveles, modos, alEmpezar, alTerminar, almacen, semilla, minijefes, jefes
 */
export function montarInterfaz(contenedor, opciones = {}) {
  if (!contenedor || typeof contenedor.append !== 'function') throw new Error('montarInterfaz necesita un contenedor DOM');
  instalarCSS();

  const crearJuego = opciones.crearJuego ?? crearJuegoMotor;
  const paso = opciones.paso ?? pasoMotor;
  const crearPintor = opciones.crearPintor ?? crearPintorMotor;
  const crearSonido = opciones.crearSonido ?? crearSonidoMotor;
  const leerPerfil = opciones.leerPerfil ?? leerPerfilV2;
  const guardarPerfil = opciones.guardarPerfil ?? guardarPerfilV2;
  const almacen = opciones.almacen ?? globalThis.localStorage;
  const registry = {
    aviones: opciones.aviones ?? AVIONES15, idsAviones: opciones.idsAviones ?? IDS_AVIONES,
    niveles: opciones.niveles ?? NIVELES, modos: opciones.modos ?? MODOS, medallas: opciones.medallas ?? MEDALLAS,
  };

  const raiz = h('div', { class: 'lh-interfaz', dataset: { lhInterfaz: '16' }, tabIndex: -1, aria: { label: 'Interfaz de LH Piloto' } });
  contenedor.append(raiz);
  const avisos = notificaciones(raiz);
  const anunciar = crearAnuncios(raiz);
  const foco = crearFoco(raiz);

  let estado = leerEstado(almacen);
  let perfil = normalizarPerfil(leerPerfil(almacen));
  sincronizarFlota(estado, perfil);
  const sesion = {
    juego: null, pintor: null, sonido: null, marco: null, lienzo: null, entrada: null,
    nivel: Math.min(20, Math.max(1, estado.progreso.nivelMax)), avion: estado.flota.seleccionado,
    modo: 'campaña', ultimoResultado: null, nuevoRecord: false, terminado: false,
  };
  let preferencias = aplicarPreferencias(raiz, estado.ajustes);
  let raf = null, ultimoT = 0, acumulado = 0, desmontado = false;
  let pantallaActual = null;
  const listeners = [];

  function normalizarPerfil(p) {
    if (p && Array.isArray(p.desbloqueados)) return p;
    return { version: 2, desbloqueados: ['lh-classic'], seleccionado: 'lh-classic', campana: { nivelMax: 1, capitulos: [] }, record: 0, logros: [], estadisticas: {}, controles: {}, eventos: [] };
  }

  /** La flota del perfil v2 manda: la interfaz nunca desbloquea aeronaves por su cuenta. */
  function sincronizarFlota(e, p) {
    const desbloqueados = IDS_AVIONES.filter(id => (p.desbloqueados ?? []).includes(id) || id === 'lh-classic');
    if (desbloqueados.length) e.flota.desbloqueados = desbloqueados;
    if (desbloqueados.includes(p.seleccionado)) e.flota.seleccionado = p.seleccionado;
    e.progreso.nivelMax = Math.max(e.progreso.nivelMax, Number(p.campana?.nivelMax) || 1);
    if (Array.isArray(p.campana?.capitulos)) e.progreso.capitulos = [...new Set([...e.progreso.capitulos, ...p.campana.capitulos])];
  }

  function guardar() {
    estado = guardarEstado(estado, almacen);
    guardarPerfil(perfil, almacen);
    preferencias = aplicarPreferencias(raiz, estado.ajustes);
    return estado;
  }

  /** Pausa real: se cancela el animation frame. No quedan pasos en segundo plano al abrir un menú. */
  function detenerBucle() {
    if (raf !== null) { cancelAnimationFrame(raf); raf = null; }
    acumulado = 0;
  }

  function iniciarBucle() {
    if (raf !== null || desmontado || !sesion.juego || sesion.terminado) return;
    ultimoT = performance.now();
    const frame = ahora => {
      raf = null;
      if (desmontado || !sesion.juego || sesion.terminado || navegacion.pausado) return;
      const dt = Math.min(100, ahora - ultimoT);
      ultimoT = ahora;
      acumulado += dt;
      let pasos = 0;
      while (acumulado >= PASO_MS && pasos < 5) {
        paso(sesion.juego, { ...sesion.entrada, habilidad: !!sesion.entrada.habilidad });
        sesion.entrada.habilidad = false;
        acumulado -= PASO_MS;
        pasos++;
        if (procesarEventos()) break;
      }
      dibujar(pasos);
      actualizarHud();
      raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
  }

  function dibujar(pasos = 1) {
    if (!sesion.pintor || !sesion.juego) return;
    try {
      sesion.pintor.partida(sesion.juego, {
        record: estado.estadisticas.mejorPuntuacion, pausa: navegacion.pausado, alfa: 1, pasos: navegacion.pausado ? 0 : pasos,
      });
    } catch (error) {
      avisos.avisar('No se pudo dibujar la partida: ' + error.message, { tipo: 'error' });
      detenerBucle();
    }
  }

  /** Traduce los eventos reales del motor a desbloqueos y comprueba el final de misión. */
  function procesarEventos() {
    const j = sesion.juego;
    if (!j) return false;
    const regla = reglaDe(sesion.modo);
    if (j.desbloqueosNuevos?.length && !regla.progreso) j.desbloqueosNuevos.length = 0; // este modo no desbloquea ni avanza la campaña
    if (j.desbloqueosNuevos?.length) {
      const r = aplicarEventos(perfil, j.desbloqueosNuevos);
      perfil = r.perfil;
      j.desbloqueosNuevos.length = 0;
      sincronizarFlota(estado, perfil);
      if (r.nuevos.length) {
        for (const id of r.nuevos) avisos.avisar(`Aeronave desbloqueada: ${registry.aviones[id]?.nombre ?? id}`, { tipo: 'logro', icono: 'avion' });
        guardar();
      }
    }
    if (j.fase === 'jugando' && agotado(regla, j)) { finalizar('fin'); return true; }
    if (j.fase === 'completo' && regla.secuencia) {
      // Boss Rush: al caer un jefe, directo al siguiente; tras el último, victoria.
      if (j.faseT < 150) return false;
      const siguiente = siguienteEnSecuencia(regla, j.nivel);
      if (siguiente) { irANivel(j, siguiente); saltarAlJefe(j); sesion.nivel = siguiente; return false; }
      finalizar('victoria');
      return true;
    }
    // Los modos continuos no se detienen entre niveles: el motor pasa solo al siguiente; solo cierran la victoria y la derrota.
    if (j.fase === 'completo' && regla.continuo) return false;
    if (j.fase === 'completo' || j.fase === 'fin' || j.fase === 'victoria') {
      finalizar(j.fase);
      return true;
    }
    return false;
  }

  /** Guarda un resultado del juego real y abre la pantalla correspondiente. */
  function finalizar(fase) {
    if (sesion.terminado) return;
    sesion.terminado = true;
    detenerBucle();
    const j = sesion.juego;
    const regla = reglaDe(sesion.modo);
    if (fase === 'completo' && j) j.puntos += bonoDeTiempo(regla, j); // Contrarreloj: puntos por el tiempo que sobra
    const datos = {
      avion: sesion.avion, modo: sesion.modo, dificultad: 'normal', fecha: new Date().toISOString(),
      jefe: j?.jefeDerrotado ? NIVELES[sesion.nivel - 1]?.nombreJefe ?? null : null,
      minijefe: j?.jefe?.clase === 'minijefe' ? j.jefe.nombre ?? true : null,
    };
    const r = resultadoDe(j ?? {}, datos);
    r.fase = fase === 'completo' ? 'victoria' : fase;
    sesion.ultimoResultado = r;
    sesion.nuevoRecord = false;
    if (regla.registra) {
      const registrado = registrarResultado(estado, r, { progreso: regla.progreso });
      estado = registrado.estado;
      sesion.nuevoRecord = registrado.nuevoRecord;
      const ev = evaluarLogros(estado, { tipo: 'resultado', resultado: r, fecha: r.fecha });
      estado = ev.estado;
      if (ev.nuevos.length) for (const id of ev.nuevos) avisos.avisar(`Logro conseguido: ${id}`, { tipo: 'logro', icono: 'estrella' });
    }
    if (regla.progreso && (fase === 'victoria' || (fase === 'completo' && sesion.nivel >= 20))) {
      perfil = aplicarEventos(perfil, [{ tipo: 'campaña', continuaciones: j?.continuaciones ?? 0, asistencias: j?.asistencias ?? 0 }]).perfil;
      sincronizarFlota(estado, perfil);
    }
    guardar();
    anunciar(fase === 'fin' ? 'Partida terminada' : 'Misión completada');
    navegacion.ir(fase === 'fin' ? 'gameover' : fase === 'victoria' ? 'victoria' : 'resultados', {}, { reemplazar: true, forzar: true });
    opciones.alTerminar?.(r);
  }

  const navegacion = crearNavegacion({
    inicio: 'splash',
    alSalir: () => { foco.recordar(); },
    alEntrar: (id, anterior, datos) => {
      pantallaActual?.remove();
      const render = PANTALLAS_RENDER[id];
      pantallaActual = render ? render(ctx) : h('section', { class: 'lh-pantalla', texto: id });
      raiz.insertBefore(pantallaActual, raiz.querySelector('.lh-avisos'));
      if (datos && typeof datos === 'object') ctx.datos = datos;
      foco.enfocarse(pantallaActual);
      if (id === 'hud' || id === 'jefes') { dibujar(0); iniciarBucle(); }
      anunciar(id);
    },
    alPausar: () => { detenerBucle(); dibujar(0); opciones.alPausar?.(); },
    alReanudar: () => { if (sesion.juego && !sesion.terminado) { ultimoT = performance.now(); dibujar(0); iniciarBucle(); } opciones.alReanudar?.(); },
  });

  /** Prepara un lienzo 480×640 para la partida (o 240×320 si el jugador eligió escala 1). */
  function crearMarco() {
    const escala = Number(estado.ajustes.graficos.escala) === 1 ? 1 : 2;
    // El lienzo mide exactamente lo que la imagen (3:4, ver `.lh-marco-juego canvas`): así el ratón y el tacto se miden sobre el campo de batalla y
    // no sobre las bandas laterales, que llevan un fondo propio.
    const marco = h('div', { class: 'lh-capa lh-marco-juego' });
    const lienzo = h('canvas', {
      width: ANCHO * escala, height: ALTO * escala,
      style: { touchAction: 'none', imageRendering: 'pixelated' },
      aria: { label: 'Campo de batalla' }, role: 'img',
    });
    lienzo.tabIndex = 0;
    marco.append(lienzo);
    return { marco, lienzo, escala };
  }

  /** Crea una partida nueva con el avión real seleccionado y reinicia el bucle. Opt-in experimental heredado de ui/juego.js. */
  function empezar(nivel = sesion.nivel) {
    const regla = reglaDe(sesion.modo);
    const n = nivelInicial(regla, Math.max(1, Math.min(20, Number(nivel) || 1)));
    sesion.nivel = n;
    sesion.avion = estado.flota.seleccionado in registry.aviones ? estado.flota.seleccionado : 'lh-classic';
    sesion.ultimoResultado = null;
    sesion.nuevoRecord = false;
    sesion.terminado = false;
    sesion.juego = crearJuego({
      nivel: n, semilla: opciones.semilla ?? Date.now(), avion: sesion.avion,
      minijefes: opciones.minijefes ?? false, jefes: opciones.jefes ?? false,
    });
    prepararJuego(sesion.juego, regla);
    if (regla.secuencia) saltarAlJefe(sesion.juego);
    const m = crearMarco();
    sesion.marco = m.marco; sesion.lienzo = m.lienzo;
    const ctx2d = m.lienzo.getContext('2d');
    ctx2d.imageSmoothingEnabled = false;
    sesion.pintor = crearPintor(ctx2d, {
      escala: m.escala, perfil: estado.ajustes.graficos.calidad,
      reducidos: preferencias.reducidos, vibracion: !estado.ajustes.accesibilidad.sinVibracion && estado.ajustes.graficos.vibracion,
      altoContraste: preferencias.altoContraste, avion: sesion.avion,
    });
    sesion.sonido ??= (() => { try { return crearSonido(); } catch { return null; } })();
    sesion.entrada = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false, habilidad: false };
    // evaluarLogros cuenta la partida iniciada (antes se sumaba también aquí y cada partida contaba doble).
    if (regla.registra) estado = evaluarLogros(estado, { tipo: 'partida' }).estado;
    perfil = aplicarEventos(perfil, [{ tipo: 'jugador', id: sesion.avion }]).perfil;
    sincronizarFlota(estado, perfil);
    guardar();
    navegacion.ir('hud', { nivel: n }, { reemplazar: true, forzar: true });
    opciones.alEmpezar?.({ nivel: n, avion: sesion.avion, modo: sesion.modo, juego: sesion.juego });
    anunciar(`Misión ${n} iniciada`);
    return sesion.juego;
  }

  /** Elige el modo de la próxima partida (solo los implementados); devuelve si quedó elegido. */
  function elegirModo(id) {
    if (!registry.modos.some(m => m.id === id && m.implementado)) return false;
    sesion.modo = id;
    return true;
  }

  function reanudar() {
    if (!sesion.juego || sesion.terminado) return navegacion.ir('menu');
    navegacion.ir('hud', {}, { reemplazar: true, forzar: true });
  }

  function salirPartida() {
    detenerBucle();
    sesion.juego = null; sesion.pintor = null; sesion.marco = null; sesion.terminado = false;
    sesion.ultimoResultado = null;
    navegacion.reiniciar('menu');
  }

  function seleccionarAvion(id) {
    if (!IDS_AVIONES.includes(id) || !estado.flota.desbloqueados.includes(id)) return false;
    estado.flota.seleccionado = id;
    perfil = { ...perfil, seleccionado: id };
    guardar();
    avisos.avisar(`Aeronave seleccionada: ${registry.aviones[id]?.nombre ?? id}`, { icono: 'avion' });
    navegacion.ir('hangar', {}, { forzar: true });
    return true;
  }

  function cambiarAjuste(grupo, clave, valor) {
    if (!estado.ajustes[grupo] || !(clave in estado.ajustes[grupo])) return;
    estado.ajustes[grupo][clave] = valor;
    guardar();
    navegacion.ir('configuracion', {}, { forzar: true });
  }

  function restaurarControles() {
    estado.ajustes.controles = { ...CONTROLES_ORIGINALES };
    guardar();
    navegacion.ir('configuracion', {}, { forzar: true });
    avisos.avisar('Controles originales restaurados.');
  }

  function descargar(nombre, contenido, tipo) {
    try {
      const blob = new Blob([contenido], { type: tipo });
      const url = URL.createObjectURL(blob);
      const a = h('a', { href: url, download: nombre });
      document.body.append(a); a.click(); a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch { avisos.avisar('El navegador no permite descargar el archivo.', { tipo: 'error' }); }
  }

  function exportar() {
    const json = exportarEstado(estado);
    descargar('lh-piloto-progreso-v1.json', json, 'application/json');
    ctx.datos = { exportado: json };
    avisos.avisar('Progreso exportado como JSON.', { icono: 'guardar' });
    return json;
  }

  function importar(texto) {
    const r = importarEstado(texto, { actual: estado });
    if (!r.ok) { avisos.avisar(r.error, { tipo: 'error' }); return r; }
    estado = guardarEstado(r.estado, almacen);
    perfil = normalizarPerfil(leerPerfil(almacen));
    sincronizarFlota(estado, perfil);
    guardar();
    navegacion.ir('configuracion', {}, { forzar: true });
    avisos.avisar('Progreso importado y fusionado sin borrar datos.', { icono: 'guardar' });
    return r;
  }

  async function borrar() {
    const ok = await confirmacion(raiz, {
      titulo: 'Borrar progreso', mensaje: 'Esto elimina el progreso guardado por la interfaz. No se puede deshacer.',
      aceptar: 'Borrar todo', peligro: true,
    });
    if (!ok) return false;
    borrarEstado(almacen, true);
    estado = normalizar({});
    perfil = normalizarPerfil({ desbloqueados: ['lh-classic'] });
    guardar();
    navegacion.reiniciar('splash');
    avisos.avisar('Progreso borrado.', { tipo: 'info' });
    return true;
  }

  const ETIQUETA_HUD = { puntos: 'Puntos ', vidas: 'Vidas ', nivel: 'Nivel ', rizos: 'Rizos ', escudo: 'Escudo ', hab: 'Habilidad ' };
  /** Fases que se muestran en el HUD; mientras se juega no hace falta decir nada. */
  const FASE_HUD = { completo: 'Nivel completado', victoria: 'Victoria', fin: 'Fin de la partida' };
  function actualizarHud() {
    if (!['hud', 'jefes'].includes(navegacion.actual) || !pantallaActual) return;
    const j = sesion.juego;
    if (!j) return;
    const datos = {
      puntos: j.puntos.toLocaleString('es'), vidas: j.vidas, nivel: j.nivel,
      fase: FASE_HUD[j.fase] ?? '', rizos: j.rizos ?? '—', escudo: hudDe(j)?.escudo ? 'activo' : 'inactivo',
      hab: hudDe(j)?.habilidad ?? '—', potencia: j.potencia, porcentaje: j.porcentaje,
      modo: textoDeModo(sesion.modo, reglaDe(sesion.modo), j),
    };
    for (const n of pantallaActual.querySelectorAll('[data-tipo]')) {
      const k = n.dataset.tipo;
      if (!(k in datos)) continue;
      const texto = datos[k] === '' ? '' : `${ETIQUETA_HUD[k] ?? ''}${datos[k]}`;
      // Solo cambia el texto: el ícono del indicador queda. Un indicador sin dato se oculta.
      const nodo = [...n.childNodes].find(c => c.nodeType === 3) ?? n.appendChild(document.createTextNode(''));
      if (nodo.data !== texto) nodo.data = texto;
      n.hidden = texto === '';
    }
  }

  // ---------------------------------------------------------------- entrada (teclado, ratón y táctil)
  const pulsadas = new Set();
  function teclaAbajo(e) {
    if (desmontado || !sesion.juego) return;
    const c = estado.ajustes.controles;
    const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    const normal = v => v.length === 1 ? v.toLowerCase() : v;
    // La tecla de pausa también reanuda: el original de la 1.0 hace lo mismo, incluso con un menú encima.
    if (k === normal(c.pausa)) {
      e.preventDefault();
      if (navegacion.actual === 'pausa') reanudar();
      else if (!navegacion.pausado) navegacion.ir('pausa');
      return;
    }
    if (navegacion.pausado) return;
    const mapa = {
      [normal(c.izq)]: 'izq', [normal(c.der)]: 'der', [normal(c.arr)]: 'arr', [normal(c.aba)]: 'aba',
      [normal(c.fuego)]: 'fuego', [normal(c.rizo)]: 'rizo', [normal(c.habilidad)]: 'habilidad',
    };
    if (k === normal(c.silencio)) { e.preventDefault(); cambiarAjuste('audio', 'mudo', !estado.ajustes.audio.mudo); return; }
    const accion = mapa[k];
    if (!accion) return;
    e.preventDefault();
    if (accion === 'rizo' && !pulsadas.has(k)) sesion.entrada.rizo = true;
    if (accion === 'habilidad' && !pulsadas.has(k)) sesion.entrada.habilidad = true;
    if (accion !== 'habilidad') sesion.entrada[accion] = true;
    pulsadas.add(k);
    sesion.sonido?.activar?.();
  }
  function teclaArriba(e) {
    const c = estado.ajustes.controles;
    const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    const normal = v => v.length === 1 ? v.toLowerCase() : v;
    const mapa = {
      [normal(c.izq)]: 'izq', [normal(c.der)]: 'der', [normal(c.arr)]: 'arr', [normal(c.aba)]: 'aba',
      [normal(c.fuego)]: 'fuego', [normal(c.rizo)]: 'rizo',
    };
    const accion = mapa[k];
    // Sin partida (`entrada` es null) una tecla soltada solo se olvida: puede venir de antes de terminar la partida o de otra pantalla.
    if (accion && sesion.entrada) { sesion.entrada[accion] = false; e.preventDefault(); }
    pulsadas.delete(k);
  }
  function puntero(e, activo) {
    if (!sesion.juego || navegacion.pausado || !sesion.lienzo) return;
    const r = sesion.lienzo.getBoundingClientRect();
    const x = (e.clientX - r.left) / (r.width || 1) * ANCHO;
    const y = (e.clientY - r.top) / (r.height || 1) * ALTO;
    sesion.entrada.izq = activo && x < ANCHO * 0.40;
    sesion.entrada.der = activo && x > ANCHO * 0.60;
    sesion.entrada.aba = activo && y > ALTO * 0.70;
    sesion.entrada.arr = activo && y < ALTO * 0.22;
    sesion.entrada.fuego = activo;
    sesion.sonido?.activar?.();
  }
  function escuchar(objeto, nombre, fn, opcionesEvento) {
    objeto.addEventListener(nombre, fn, opcionesEvento);
    listeners.push(() => objeto.removeEventListener(nombre, fn, opcionesEvento));
  }
  escuchar(window, 'keydown', teclaAbajo);
  escuchar(window, 'keyup', teclaArriba);
  escuchar(raiz, 'pointerdown', e => { if (e.target === sesion.lienzo) puntero(e, true); });
  escuchar(raiz, 'pointermove', e => { if (e.buttons && e.target === sesion.lienzo) puntero(e, true); });
  escuchar(raiz, 'pointerup', e => { puntero(e, false); });
  escuchar(raiz, 'pointercancel', e => { puntero(e, false); });
  listeners.push(instalarTeclado(raiz, {
    alEscape: () => navegacion.actual === 'hud' ? navegacion.ir('pausa') : navegacion.actual === 'pausa' ? reanudar() : navegacion.volver(),
    alAyuda: () => avisos.avisar('Flechas mueven, Espacio dispara, X rizo, E habilidad, P pausa.', { duracion: 6000 }),
  }));

  /** Contexto compartido por las 18 pantallas. */
  const ctx = {
    get estado() { return estado; }, get sesion() { return sesion; }, get datos() { return datosCtx; },
    set datos(v) { datosCtx = v; },
    avisar: (m, o) => avisos.avisar(m, o), anunciar, registry, preferencias,
    ir: (id, datos = {}) => navegacion.ir(id, datos), volver: () => navegacion.volver(),
    empezar, reanudar, salirPartida, seleccionarAvion, cambiarAjuste, restaurarControles, elegirModo,
    exportar, importar, borrar, siguienteNivel: n => siguienteNivel(estado, Number(n) || 1),
    objetivosDe, enemigosPrevistos: n => enemigosPrevistos(n), minijefeDeNivel: (n, exp) => minijefeDeNivel(n, exp ?? opciones.minijefes),
    guardar, transicion, pulso,
  };
  let datosCtx = {};
  navegacion.ir(opciones.inicio && PANTALLAS.includes(opciones.inicio) ? opciones.inicio : 'splash', {}, { reemplazar: true, forzar: true });

  function desmontar() {
    desmontado = true;
    detenerBucle();
    for (const quitar of listeners) try { quitar(); } catch { /* ya quitado */ }
    listeners.length = 0;
    avisos.limpiar();
    navegacion.cerrar();
    raiz.remove();
  }

  return {
    raiz, navegacion, sesion, estado, get pantalla() { return navegacion.actual; },
    ir: ctx.ir, volver: ctx.volver, empezar, reanudar, salirPartida, seleccionarAvion,
    cambiarAjuste, exportar, importar, borrar, guardar, desmontar,
    get pausado() { return navegacion.pausado; },
  };
}

export default montarInterfaz;
export { PANTALLAS, AJUSTES_POR_OMISION };
