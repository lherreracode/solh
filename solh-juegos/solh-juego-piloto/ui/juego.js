// LH Piloto: aviones con la mascota de LH (scroll vertical, 20 niveles). Este módulo une la simulación (piloto/mundo.js), el dibujo y el sonido con el shell:
// teclado, pausa automática al perder el foco, récords y el pie con el botón, como los otros juegos de LH.
import { h } from '/dom.js';
import { ANCHO, ALTO, ULTIMO_NIVEL } from './piloto/constantes.js';
import { crearJuego, paso } from './piloto/mundo.js';
import { crearPintor } from './piloto/dibujo.js';
import { crearSonido } from './piloto/sonido.js';
// Etapa 17: el motor nuevo es opt-in (`?audio`). Sin ese parámetro se usa el sintetizador original de la 1.0.
import { crearMotorAudio } from './piloto/audio/engine/audio-engine.js';
import { leerRecord, guardarRecord, leerNivelMax, guardarNivelMax, leerGraficos, guardarGraficos, leerContraste, guardarContraste, CALIDADES, leerCalidad, guardarCalidad, leerVibracion, guardarVibracion, leerReducidos, guardarReducidos, leerPremiosAmpliados } from './piloto/puntos.js';
import { createAccumulator, stepsFor, resetAccumulator, STEP_MS } from './piloto/loop.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie, cargarPremios, cargarEscenarios, cargarAtlasDesierto, cargarMinijefes, cargarComponentesMinijefe, cargarJefes, cargarComponentesJefe, cargarAviones } from './piloto/sprites.js';
import { avionDe } from './piloto/aviones.js';
import { leerPerfil, guardarPerfil, aplicarEventos, seleccionarAvion } from './piloto/desbloqueos.js';
import { PREMIOS } from './piloto/premios.js';

const MASCOTA = new URL('./piloto/sprites/lh-reposo.png', import.meta.url).href;
function cargarMascota() {
  return new Promise(resolve => { const img = new Image(); img.onload = () => resolve(img); img.onerror = () => resolve(null); img.src = MASCOTA; });
}

const TECLAS = {
  ArrowLeft: 'izq', a: 'izq', A: 'izq', ArrowRight: 'der', d: 'der', D: 'der', ArrowUp: 'arr', w: 'arr', W: 'arr', ArrowDown: 'aba', s: 'aba', S: 'aba',
  ' ': 'fuego', z: 'fuego', Z: 'fuego', j: 'fuego', J: 'fuego',
};

const NOMBRES_COMUNES_SELVA = ['trees', 'palms', 'vegetation', 'rocks', 'river', 'waterfalls', 'bridges', 'roads', 'ruins', 'buildings', 'mangrove', 'decorations'];
// Etapa 11: las baldosas desérticas se cargan con prefijo para no reemplazar a las de los capítulos anteriores.
const NOMBRES_COMUNES_DESIERTO = ['sand', 'dunes', 'rocks', 'cliffs', 'roads', 'palms', 'oasis', 'ruins', 'bridges', 'buildings', 'dust', 'storm', 'decorations'];
const NOMBRES_COMUNES_NOCHE = ['water', 'waves', 'foam', 'clouds', 'rain', 'lightning', 'reflections', 'lights', 'buildings', 'hangars', 'radar', 'platforms', 'decorations'];
// Desde la 2.0 todo viene activado: la interfaz completa (seis modos, hangar, medallas), los jefes y minijefes nuevos, las seis aeronaves y el
// audio nuevo. `?clasico` vuelve a la 1.0 (el título original, los cuatro jefes de siempre, el avión LH-01 y el sonido original). Los parámetros
// sueltos (`?interfaz`, `?jefes`, `?minijefes`, `?aviones`, `?audio`) se siguen aceptando, y `?sin-audio`, `?sin-jefes`… apagan solo uno.
const PARAMETROS = new URLSearchParams(globalThis.location?.search ?? '');
const CLASICO = PARAMETROS.has('clasico');
const activo = nombre => PARAMETROS.has(nombre) || (!CLASICO && !PARAMETROS.has('sin-' + nombre));
const MINIJEFES_EXPERIMENTALES = activo('minijefes');
const JEFES_EXPERIMENTALES = activo('jefes');
// La selección de aeronave y las hojas nuevas; con la interfaz también se cargan: el Hangar muestra el avión elegido, no un sustituto.
const AVIONES_EXPERIMENTALES = activo('aviones') || activo('interfaz');
const AUDIO_EXPERIMENTAL = activo('audio');
const INTERFAZ_ACTIVA = activo('interfaz');

export async function montar(contenedor) {
  function dimensionar(ventana) {
    const marco = ventana.getBoundingClientRect();
    const area = contenedor.getBoundingClientRect();
    const borde = marco.width - area.width;
    const barraYBorde = marco.height - area.height;
    // El área del juego abre a escala 2 y se reduce proporcionalmente si el escritorio es más chico.
    const escala = Math.min(2, area.width / ANCHO, area.height / ALTO);
    ventana.style.width = ANCHO * escala + borde + 'px';
    ventana.style.height = ALTO * escala + barraYBorde + 'px';
  }

  const mascota = await cargarMascota();
  // Hoja del avión de LH (etapa 1). Si no carga, el juego sigue con el avión procedural.
  const [lh, escolta, cazas, bombarderos, superficie, efectos, premios, escenariosMar, escenariosSelva, escenariosDesierto, escenariosNoche, atlasDesierto] = await Promise.all([
    cargarHoja(new URL('./piloto/sprites/player/lh-classic/', import.meta.url)),
    cargarHoja(new URL('./piloto/sprites/escorts/', import.meta.url), 'escort.png'),
    cargarCazas(new URL('./piloto/sprites/enemies/fighters/', import.meta.url)),
    cargarBombarderos(new URL('./piloto/sprites/enemies/bombers/', import.meta.url)),
    cargarSuperficie(new URL('./piloto/sprites/enemies/', import.meta.url)),
    // Etapa 7: explosiones y partículas (si no carga, los efectos son procedurales).
    cargarHoja(new URL('./piloto/sprites/effects/', import.meta.url), 'explosions/small.png'),
    // Etapa 8: premios (los que no tienen hoja usan el ícono procedural).
    cargarPremios(new URL('./piloto/sprites/powerups/', import.meta.url), PREMIOS),
    cargarEscenarios(new URL('./piloto/sprites/scenarios/maritime/', import.meta.url)),
    cargarEscenarios(new URL('./piloto/sprites/scenarios/jungle/', import.meta.url), [6, 7, 8, 9, 10], NOMBRES_COMUNES_SELVA),
    cargarEscenarios(new URL('./piloto/sprites/scenarios/desert/', import.meta.url), [11, 12, 13, 14, 15], NOMBRES_COMUNES_DESIERTO, 'desierto_'),
    cargarEscenarios(new URL('./piloto/sprites/scenarios/night/', import.meta.url), [16, 17, 18, 19, 20], NOMBRES_COMUNES_NOCHE, 'noche_'),
    cargarAtlasDesierto(new URL('./piloto/sprites/scenarios/desert/atlas/', import.meta.url)),
  ]);
  const minijefes = MINIJEFES_EXPERIMENTALES ? await cargarMinijefes(new URL('./piloto/sprites/minibosses/', import.meta.url)) : {};
  const componentesMinijefe = MINIJEFES_EXPERIMENTALES ? await cargarComponentesMinijefe(new URL('./piloto/sprites/minibosses/', import.meta.url)) : null;
  const jefes14 = JEFES_EXPERIMENTALES ? await cargarJefes(new URL('./piloto/sprites/bosses/', import.meta.url)) : {};
  const componentesJefe = JEFES_EXPERIMENTALES ? await cargarComponentesJefe(new URL('./piloto/sprites/bosses/', import.meta.url)) : null;
  // Etapa 15: las cinco hojas nuevas solo se piden cuando se entra en modo aeronaves; Classic comparte la hoja de siempre.
  const aviones = AVIONES_EXPERIMENTALES ? await cargarAviones(new URL('./piloto/sprites/player/', import.meta.url)) : { 'lh-classic': lh };
  const escenarios = {
    fondos: { ...escenariosMar.fondos, ...escenariosSelva.fondos, ...escenariosDesierto.fondos, ...escenariosNoche.fondos },
    definiciones: { ...escenariosMar.definiciones, ...escenariosSelva.definiciones, ...escenariosDesierto.definiciones, ...escenariosNoche.definiciones },
    terrenos: { ...escenariosMar.terrenos, ...escenariosSelva.terrenos, ...escenariosDesierto.terrenos, ...escenariosNoche.terrenos },
    decoraciones: { ...escenariosMar.decoraciones, ...escenariosSelva.decoraciones, ...escenariosDesierto.decoraciones, ...escenariosNoche.decoraciones },
    animaciones: { ...escenariosMar.animaciones, jungle: escenariosSelva.animaciones, desierto: escenariosDesierto.animaciones, noche: escenariosNoche.animaciones },
    comunes: { ...escenariosMar.comunes, ...escenariosSelva.comunes, ...escenariosDesierto.comunes, ...escenariosNoche.comunes },
    atlas: atlasDesierto,
  };
  const hojas = { lh, escolta, cazas, bombarderos, superficie, efectos, premios, escenarios, minijefes, componentesMinijefe, jefes14, componentesJefe, aviones };
  let perfil = leerPerfil();
  const seleccionVisible = () => AVIONES_EXPERIMENTALES || perfil.desbloqueados.length > 1;
  let graficos = leerGraficos(), contraste = leerContraste(), calidad = leerCalidad(), vibracion = leerVibracion(), reducidos = leerReducidos();
  /** Opciones del pintor: solo cambian el dibujo (la partida sigue igual). */
  const opciones = () => ({ mascota, escala: escalaDe(graficos), hojas, altoContraste: contraste, perfil: calidad, vibracion, reducidos, avion: perfil.seleccionado });
  const escalaDe = modo => (modo === 'clasico' ? 1 : 2);

  // Etapa 16: la interfaz completa se monta en lugar del Canvas original y devuelve la misma API de ciclo de vida.
  // Con `?clasico` este módulo ni se importa: el título y la campaña son los de la 1.0.
  if (INTERFAZ_ACTIVA) {
    const { montarInterfaz } = await import('./piloto/interfaz/index.js');
    let sonidoInterfaz = null;
    const crearSonidoInterfaz = () => {
      const s = AUDIO_EXPERIMENTAL ? crearMotorAudio() : crearSonido();
      sonidoInterfaz = s;
      return s;
    };
    const interfaz = montarInterfaz(contenedor, {
      crearJuego: (conf = {}) => crearJuego({
        ...conf,
        premios: { ampliados: leerPremiosAmpliados() },
        minijefes: conf.minijefes ?? MINIJEFES_EXPERIMENTALES,
        jefes: conf.jefes ?? JEFES_EXPERIMENTALES,
        avion: conf.avion ?? perfil.seleccionado,
      }),
      paso,
      crearPintor: (ctx2d, dibujo = {}) => crearPintor(ctx2d, {
        ...opciones(), ...dibujo,
        escala: dibujo.escala ?? escalaDe(graficos),
      }),
      crearSonido: crearSonidoInterfaz,
      minijefes: MINIJEFES_EXPERIMENTALES,
      jefes: JEFES_EXPERIMENTALES,
      alEmpezar: ({ nivel }) => sonidoInterfaz?.musica?.('mision', { nivel }),
      alTerminar: r => sonidoInterfaz?.musica?.(r.fase === 'fin' ? 'derrota' : 'victoria', {}),
      alPausar: () => sonidoInterfaz?.pausar?.(),
      alReanudar: () => sonidoInterfaz?.reanudar?.(),
    });
    return {
      dimensionar,
      mostrar: () => interfaz.raiz?.focus?.(),
      ocultar: () => { if (['hud', 'jefes'].includes(interfaz.pantalla)) interfaz.navegacion.ir('pausa'); },
      cerrar: () => { interfaz.desmontar(); sonidoInterfaz?.cerrar?.(); },
    };
  }

  const pantalla = h('canvas', { width: ANCHO * escalaDe(graficos), height: ALTO * escalaDe(graficos), tabindex: '0', 'aria-label': 'LH Piloto. Flechas para volar, espacio para disparar, X para el rizo, E para la habilidad del avión, P para pausar.' });
  const ctx = pantalla.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  const marcador = h('span');
  const boton = h('button', { type: 'button', onclick: () => { botonPrincipal(); pantalla.focus(); } });
  contenedor.append(h('div', { class: 'juego-piloto' }, pantalla, h('footer', {}, marcador, boton),
    h('small', { texto: 'Flechas o WASD para volar · Espacio o Z para disparar · X o Shift para el rizo (esquiva) · E habilidad del avión · N cambiar de avión · P para pausar · M para el sonido · G para los gráficos · C para el alto contraste · Q calidad de efectos · V vibración · F efectos reducidos.' })));

  let pintor = crearPintor(ctx, opciones());
  /** Cambia entre gráficos mejorados (480×640) y clásicos (240×320): solo el dibujo; la partida sigue igual. */
  function cambiarGraficos() {
    graficos = graficos === 'clasico' ? 'mejorado' : 'clasico';
    guardarGraficos(graficos);
    pantalla.width = ANCHO * escalaDe(graficos);
    pantalla.height = ALTO * escalaDe(graficos);
    ctx.imageSmoothingEnabled = false;
    pintor = crearPintor(ctx, opciones());
    pintar();
  }
  /** Alto contraste: contorno blanco en los proyectiles enemigos (solo el dibujo). */
  function cambiarContraste() {
    contraste = !contraste;
    guardarContraste(contraste);
    pintor = crearPintor(ctx, opciones());
    pintar();
  }
  /** Etapa 7: calidad de los efectos (Q), vibración de cámara (V) y efectos reducidos (F). */
  function cambiarEfectos(tecla) {
    if (tecla === 'q') guardarCalidad((calidad = CALIDADES[(CALIDADES.indexOf(calidad) + 1) % CALIDADES.length]));
    else if (tecla === 'v') guardarVibracion((vibracion = !vibracion));
    else guardarReducidos((reducidos = !reducidos));
    pintor = crearPintor(ctx, opciones());
    pintar();
  }
  const sonido = AUDIO_EXPERIMENTAL ? crearMotorAudio() : crearSonido();
  const reloj = createAccumulator();
  const entrada = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false, habilidad: false };
  let modo = 'titulo', juego = null, pausa = false, cuadro = 0, t = 0, ultimoSuceso = 0, ultimaMusica = '';
  /** Elige el estado musical del motor nuevo sin mirar el reloj ni tocar la simulación. */
  function estadoDeMusica(j) {
    if (j.fase === 'victoria') return ['victoria', { campanaCompleta: true }];
    if (j.fase === 'fin') return ['derrota', {}];
    if (j.fase === 'completo') return ['mision', { nivel: j.nivel }];
    if (j.jefe?.clase === 'minijefe') return ['minijefe', { nivel: j.nivel, id: j.jefe.id }];
    if (j.jefe) return ['jefe', { nivel: j.nivel, jefe: j.jefe.id }];
    if (j.vidas <= 1) return ['critica', { nivel: j.nivel }];
    return ['combate', { nivel: j.nivel }];
  }
  /** Cambia de pista solo cuando cambia el estado; el gestor hace fundidos y no reinicia la capa-base. */
  function cambiarMusica(estado, contexto = {}) {
    if (!AUDIO_EXPERIMENTAL || !sonido.musica) return;
    sonido.musica(estado, contexto);
  }
  function sincronizarMusica(j) {
    const [estado, contexto] = estadoDeMusica(j);
    const clave = estado + ':' + (contexto.id ?? contexto.jefe ?? contexto.nivel ?? '');
    if (clave === ultimaMusica) return;
    ultimaMusica = clave;
    cambiarMusica(estado, contexto);
  }

  /**
   * Sonidos de un paso: los eventos de siempre más los de los premios (etapa 8, por rareza y por efecto). Sin repetir el mismo sonido en el paso;
   * si suena uno de premio especial, no suena además el común.
   */
  function sonarPaso(j) {
    const sonidos = new Set(j.eventos);
    for (const s of j.sucesos) {
      if (s.n <= ultimoSuceso) continue;
      ultimoSuceso = s.n;
      const d = PREMIOS[s.id];
      if (s.tipo === 'activado' && d && d.sonido !== 'premio' && d.sonido !== 'vida') sonidos.add('premio:' + d.sonido);
      else if (s.tipo === 'recogido' && d?.sonido === 'premioRaro') sonidos.add('premio:premioRaro');
      else if (s.tipo === 'sorpresa') sonidos.add('premio:premioRaro');
      else if (s.tipo === 'expirado' && s.motivo === 'tiempo') sonidos.add('premio:expira');
    }
    if ([...sonidos].some(x => x.startsWith('premio:'))) sonidos.delete('premio');
    // Etapa 14: los eventos concretos (`jefe:destruccion:...`, `jefe:transformacion:b01-...`) comparten el efecto de su familia.
    for (const ev of [...sonidos]) if (ev.startsWith('jefe:') && ev.split(':').length > 2) sonidos.add(ev.split(':').slice(0, 2).join(':'));
    for (const ev of sonidos) sonido.reproducir(ev, j.eventos, { x: j.jugador?.x ?? 120 });
  }
  let record = leerRecord(), nivelMax = leerNivelMax(), nivelElegido = nivelMax, cerrado = false;

  function empezar() {
    sonido.activar();
    ultimaMusica = '';
    cambiarMusica('mision', { nivel: nivelElegido });
    // Premios ampliados (etapa 8): experimentales, apagados por omisión; solo se activan desde el almacenamiento local (desarrollo y balance).
    juego = crearJuego({ nivel: nivelElegido, premios: { ampliados: leerPremiosAmpliados() }, minijefes: MINIJEFES_EXPERIMENTALES, jefes: JEFES_EXPERIMENTALES, avion: perfil.seleccionado });
    ultimoSuceso = 0;
    modo = 'juego';
    pausa = false;
    resetAccumulator(reloj);
    seguir();
  }
  function alTitulo() {
    modo = 'titulo';
    juego = null;
    ultimaMusica = '';
    cambiarMusica('menu');
    nivelMax = leerNivelMax();
    nivelElegido = Math.min(nivelElegido, nivelMax);
    seguir();
  }
  function pausar() {
    if (modo !== 'juego' || juego.fase !== 'jugando' && juego.fase !== 'completo') { detener(); return; }
    pausa = true;
    for (const k in entrada) entrada[k] = false;
    if (AUDIO_EXPERIMENTAL) sonido.pausar();
    detener();
    pintar();
  }
  function reanudar() {
    pausa = false;
    if (AUDIO_EXPERIMENTAL) sonido.reanudar();
    resetAccumulator(reloj);
    pintar();
    seguir();
  }
  function botonPrincipal() {
    if (modo === 'titulo') empezar();
    else if (juego.fase === 'fin' || juego.fase === 'victoria') alTitulo();
    else if (pausa) reanudar();
    else pausar();
  }

  function detener() { cancelAnimationFrame(cuadro); cuadro = 0; }
  function seguir() { if (!cuadro && !cerrado) cuadro = requestAnimationFrame(avanzar); }
  function avanzar(ahora) {
    cuadro = 0;
    if (!pantalla.isConnected) { cerrado = true; return; }
    const pasos = stepsFor(reloj, ahora);
    let simulados = 0;
    for (let n = pasos; n > 0; n--) {
      t++;
      if (modo !== 'juego' || pausa) continue;
      paso(juego, entrada);
      simulados++;
      entrada.rizo = false;
      entrada.habilidad = false;
      sonarPaso(juego);
      sincronizarPerfil(juego);
      sincronizarMusica(juego);
      if (juego.nivel > nivelMax) nivelMax = guardarNivelMax(juego.nivel);
      if ((juego.fase === 'fin' || juego.fase === 'victoria') && juego.faseT === 1) record = guardarRecord(juego.puntos);
    }
    pintar(simulados, reloj.carry / STEP_MS);
    if (!pausa) seguir();
  }
  /** Los eventos de desbloqueo viven aparte de `j.eventos` para no alterar la huella de la campaña original. */
  function sincronizarPerfil(j) {
    const eventos = j.desbloqueosNuevos ?? [];
    if (!eventos.length) return;
    j.desbloqueosNuevos = [];
    const r = aplicarEventos(perfil, eventos);
    perfil = r.perfil;
    guardarPerfil(perfil);
    if (r.nuevos.length) sonido.reproducir('desbloqueo', ['desbloqueo']);
  }
  /** Selección provisional: solo entre aeronaves desbloqueadas y nunca durante una partida activa. */
  function cambiarAvion() {
    if (modo !== 'titulo' || !seleccionVisible()) return;
    const libres = perfil.desbloqueados;
    const actual = libres.indexOf(perfil.seleccionado);
    perfil = guardarPerfil(seleccionarAvion(perfil, libres[(actual + 1) % libres.length]));
    pintor = crearPintor(ctx, opciones());
    pintar();
  }
  function pintar(pasos = 0, alfa = 1) {
    if (modo === 'titulo') pintor.pantallaTitulo({ t, record, nivelMax, nivelElegido, mudo: sonido.mudo, modoGrafico: graficos, calidad, vibracion, reducidos, avion: seleccionVisible() ? avionDe(perfil.seleccionado) : null });
    else pintor.partida(juego, { record, pausa, alfa, pasos });
    const texto = 'Récord ' + Math.max(record, juego?.puntos ?? 0) + ' · Nivel más alto ' + nivelMax + ' de ' + ULTIMO_NIVEL;
    if (marcador.textContent !== texto) marcador.textContent = texto;
    const etiqueta = modo === 'titulo' ? 'Despegar' : juego.fase === 'fin' || juego.fase === 'victoria' ? 'Volver al título' : pausa ? 'Continuar' : 'Pausar';
    if (boton.textContent !== etiqueta) boton.textContent = etiqueta;
  }

  pantalla.addEventListener('keydown', e => {
    sonido.activar();
    if (modo === 'titulo') cambiarMusica('menu');
    const accion = TECLAS[e.key];
    if (e.key === 'm' || e.key === 'M') { sonido.alternar(); pintar(); }
    else if (e.key === 'g' || e.key === 'G') cambiarGraficos();
    else if (e.key === 'c' || e.key === 'C') cambiarContraste();
    else if (e.key === 'n' || e.key === 'N') cambiarAvion();
    else if (['q', 'v', 'f'].includes(e.key.toLowerCase())) cambiarEfectos(e.key.toLowerCase());
    else if (modo === 'titulo') {
      if (e.key === 'Enter' || e.key === ' ') empezar();
      else if (accion === 'izq' || accion === 'der') { nivelElegido = Math.max(1, Math.min(nivelMax, nivelElegido + (accion === 'der' ? 1 : -1))); pintar(); }
      else return;
    } else if (juego.fase === 'fin' || juego.fase === 'victoria') {
      if (e.key === 'Enter') alTitulo(); else return;
    } else if (e.key === 'p' || e.key === 'P' || e.key === 'Escape') {
      if (pausa) reanudar(); else pausar();
    } else if (pausa && e.key === ' ') reanudar();
    else if (accion) entrada[accion] = true;
    else if (e.key === 'x' || e.key === 'X' || e.key === 'Shift' || e.key === 'k' || e.key === 'K') { if (!e.repeat) entrada.rizo = true; }
    // E: habilidad especial (C está reservado al alto contraste desde la etapa 1).
    else if (e.key === 'e' || e.key === 'E') { if (!e.repeat) entrada.habilidad = true; }
    else return;
    e.preventDefault();
  });
  pantalla.addEventListener('keyup', e => { const accion = TECLAS[e.key]; if (accion) entrada[accion] = false; });
  pantalla.addEventListener('pointerdown', () => { pantalla.focus(); if (modo === 'titulo') empezar(); else if (pausa) botonPrincipal(); });
  pantalla.addEventListener('blur', pausar);
  boton.addEventListener('mousedown', e => e.preventDefault()); // el botón no le saca el foco a la pantalla
  // Los manejadores de window y document se guardan para quitarlos al cerrar (si no, cada apertura del juego los acumulaba).
  const alOcultarse = () => { if (document.hidden) pausar(); };
  window.addEventListener('blur', pausar);
  document.addEventListener('visibilitychange', alOcultarse);

  pintar();
  seguir();
  return {
    dimensionar,
    mostrar: () => { pantalla.focus(); if (modo === 'titulo') seguir(); else if (!pausa) seguir(); else pintar(); },
    ocultar: pausar,
    /** El shell lo llama al cerrar la ventana: detiene el bucle y libera manejadores y audio. */
    cerrar: () => {
      cerrado = true;
      detener();
      window.removeEventListener('blur', pausar);
      document.removeEventListener('visibilitychange', alOcultarse);
      sonido.cerrar();
    },
  };
}
