// LH Piloto: la simulación, sin DOM (se puede probar sola). `crearJuego` arma una partida y `paso` la avanza 1/60 s con lo que se está apretando.
// Lo que conviene que suene o se vea fuera de la simulación queda en `juego.eventos` durante ese paso (disparo, explosión, premio…).
import { AVISO_ENTRADA, BOMBARDEROS, DURACION_DESTRUCCION, esBombardero, vidaBombardero } from './bombarderos.js';
import { DURACION_HUNDIMIENTO, SUPERFICIE, cabe, candidatos, esSuperficie, submarinoVulnerable, superficieEn } from './superficie.js';
import { MINIJEFES13, minijefe13De } from './minijefes.js';
import { AVIONES15, avionDe, crearEstadoHabilidad, pasoHabilidad } from './aviones.js';
import { configArmas } from './armas.js';
import { ALTO, ANCHO, RIZOS_POR_NIVEL, ULTIMO_NIVEL, VEL_SCROLL, VIDAS_INICIALES, VIDA_EXTRA_CADA } from './constantes.js';
import { azar, dificultad, generarNivel } from './niveles.js';
import { actualizarProgramas, avanzarImpactos, chocarAliados, chocarEnemigos, crearSistema, moverProyectiles, vaciar } from './proyectiles.js';
import { PASOS_APARICION, actualizarActivos, configPremios, modsNeutros, nuevoPremio, podarSucesos, suceso, tipoDe, tirarPremio } from './premios.js';
import { actualizarJefe, aparecerJefe, aparecerMinijefe, golpearJefe } from './mundoJefes.js';
import { apiDe, aplicarPremio, cerrarEscuadra, derribar, destruirEscolta, golpearJugador, moverJugador, tomarPremio } from './mundoJugador.js';
import { dispararEnemigo, fuera, mover } from './mundoEnemigos.js';
export { golpearJefe, golpearJefe14 } from './mundoJefes.js';
export { FORMACIONES, FORMACIONES_ACTIVAS, aplicarPremio, escoltasActivas, ponerEscoltas } from './mundoJugador.js';

/** Tamaño de la caja de choque (más chica que el dibujo, para que sea justo), vida y puntos de cada enemigo. */
export const TIPOS = {
  caza: { w: 10, h: 9, hp: 1, puntos: 100, aire: true },
  rojo: { w: 10, h: 9, hp: 1, puntos: 150, aire: true },
  pesado: { w: 14, h: 11, hp: 4, puntos: 400, aire: true },
  // Etapa 3: cazas nuevos (valores iniciales del pedido, sujetos a balance).
  interceptor: { w: 9, h: 9, hp: 2, puntos: 250, aire: true, nivel: 4 },
  ataque: { w: 12, h: 10, hp: 3, puntos: 350, aire: true, nivel: 6 },
  elite: { w: 12, h: 11, hp: 6, puntos: 750, aire: true, nivel: 9 },
  nocturno: { w: 11, h: 10, hp: 3, puntos: 450, aire: true, nivel: 16 },
  experimental: { w: 13, h: 12, hp: 8, puntos: 1200, aire: true, nivel: 18 },
};
// Etapa 4: los seis bombarderos salen del registro central (bombarderos.js).
for (const [t, d] of Object.entries(BOMBARDEROS)) TIPOS[t] = { w: d.w, h: d.h, hp: d.hp, puntos: d.puntos, aire: true, nivel: d.nivelMin };
// Etapa 5: los doce enemigos de superficie salen de superficie.js (no son aéreos: el jugador los sobrevuela sin chocar).
for (const [t, d] of Object.entries(SUPERFICIE)) TIPOS[t] = { w: d.w, h: d.h, hp: d.hp, puntos: d.puntos, aire: false, nivel: d.nivelMin };
/** Jefes 1–4: vida y puntos. */
export const JEFES = [null, { hp: 230, puntos: 10000 }, { hp: 320, puntos: 20000 }, { hp: 420, puntos: 30000 }, { hp: 640, puntos: 50000 }];
/** Minijefes: vida del núcleo, componentes (posición relativa, caja y vida) y puntos. Destruir un componente cambia su comportamiento. */
export const MINIJEFES = {
  'bombardero-pesado': {
    nombre: 'Bombardero pesado', hp: 70, w: 52, h: 26, puntos: 6000, abanico: 3, apertura: 0.55, rafaga: 2, cicloRafaga: 110,
    componentes: [{ id: 'motorIzq', dx: -19, dy: 2, w: 10, h: 10, hp: 22, puntos: 1500 }, { id: 'motorDer', dx: 19, dy: 2, w: 10, h: 10, hp: 22, puntos: 1500 }],
  },
  // Los nuevos se añaden al mismo registro, pero solo aparecen con `crearJuego({ minijefes: true })`.
  ...MINIJEFES13,
};
/** Pasos de aviso antes de un ataque fuerte (la nariz del minijefe se ilumina). */
export const AVISO = 24;
/** Pasos que se ve la marca de una emboscada nocturna antes de que entre el caza. */
export const AVISO_EMBOSCADA = 50;
export const DURACION_RIZO = 72;
export const VEL_JUGADOR = 1.7;
export const RESPAWN = 90;
const INVULNERABLE = 120;

/**
 * `armas`: configuración de armamento (armas.js, CONFIG_ARMAS); sin ella, el armamento de la versión 1.0.
 * `premios`: configuración de premios (premios.js, CONFIG_PREMIOS); sin ella, los premios de la versión 1.0 (`{ ampliados: true }`: experimental).
 * `minijefes`: etapa 13; con `true`, los niveles sin jefe principal terminan con uno de los dieciséis minijefes nuevos. Por omisión, campaña original.
 * `jefes`: etapa 14; con `true`, los niveles 5/10/15/20 terminan con Poseidón, Coloso, Anubis u Omega. Por omisión, los cuatro jefes originales.
 * `avion`: etapa 15; id del registro de aeronaves. Por omisión LH-01 Classic, cuyo comportamiento es exactamente el de la versión 1.0.
 */
export function crearJuego({ nivel = 1, semilla = Date.now(), armas = {}, premios = {}, minijefes = false, jefes = false, avion = 'lh-classic' } = {}) {
  const defAvion = avionDe(avion);
  const configArmas15 = configArmas(armas);
  // Classic no activa ninguna tabla nueva: `avion` queda en null y todo sigue como antes.
  if (defAvion.id !== 'lh-classic' && !configArmas15.arma) configArmas15.avion = defAvion.id;
  const j = {
    fase: 'jugando', nivel: 1, puntos: 0, vidas: VIDAS_INICIALES, proximaVida: VIDA_EXTRA_CADA, potencia: 1, escoltas: [], formacion: 'lateral', sigEscolta: 1, rizos: RIZOS_POR_NIVEL,
    jugador: null, avisos: [], restos: [], balas: [], balasEnemigas: [], enemigos: [], premios: [], explosiones: [], pendientes: [], escuadras: new Map(),
    jefe: null, jefeAparecio: false, jefeDerrotado: false, mapa: null, dif: null, scroll: 0, idxEvento: 0, t: 0, faseT: 0, cartelT: 0, finT: 0,
    stats: { derribados: 0, total: 0 }, bonus: 0, porcentaje: 0, proximoPremio: 0, sigEscuadra: 1, eventos: [], rng: azar(semilla), dios: false,
    armas: configArmas15, proy: crearSistema(), impactos: [], cargasSuper: 0,
    // Etapa 15: avión, estado de su habilidad y eventos de desbloqueo para la capa de persistencia (no entran en `eventos`: no alteran la huella).
    avion15: defAvion, hab: crearEstadoHabilidad(defAvion), desbloqueosNuevos: [], continuaciones: 0, asistencias: 0,
    // Etapa 8: configuración de premios, efectos temporales activos, modificadores derivados de ellos y sucesos para el dibujo y el sonido.
    configPremios: configPremios(premios), activos: [], mods: modsNeutros(), sucesos: [], nSuceso: 0, sigPremio: 0, premiosNivel: {},
    minijefes13: !!minijefes, recompensas13: new Set(),
    jefes14: !!jefes, recompensas14: new Set(),
  };
  j.cargasSuper = j.armas.cargasSuper;
  empezarNivel(j, Math.max(1, Math.min(ULTIMO_NIVEL, nivel)));
  return j;
}

export function nuevoJugador(def = AVIONES15['lh-classic']) {
  return {
    x: ANCHO / 2, y: ALTO - 40, fuegoT: 0, rizo: 0, inv: INVULNERABLE, muerto: 0, haz: null, recargaHaz: 0, super: 0, superT: 0, armasT: [],
    // Multiplicadores reales del avión (1 y 0 en Classic) y estados de sus efectos; nunca cambian la caja de choque.
    dano: def.danoFactor, cadencia: def.cadenciaFactor, camuflaje: 0, impulso: 0, escudoHab: 0, plasma: 0,
  };
}

function empezarNivel(j, n) {
  if (j.proy) { vaciar(j, j.balas); vaciar(j, j.balasEnemigas); j.proy.programas.length = 0; j.impactos.length = 0; }
  Object.assign(j, {
    // scrollPrev en 0: que la interpolación del dibujo no cruce de un nivel al otro.
    nivel: n, mapa: generarNivel(n), dif: dificultad(n), scroll: 0, scrollPrev: 0, idxEvento: 0, fase: 'jugando', faseT: 0, cartelT: 170, finT: 0,
    rizos: Math.max(j.rizos, RIZOS_POR_NIVEL), avisos: [], restos: [], balas: [], balasEnemigas: [], enemigos: [], premios: [], pendientes: [], escuadras: new Map(),
    jefe: null, jefeAparecio: false, jefeDerrotado: false, stats: { derribados: 0, total: 0 }, bonus: 0, porcentaje: 0, premiosNivel: {},
  });
  // Etapa 13: la configuración experimental sustituye el minijefe del nivel 1 por M01 y asigna los demás a los niveles sin jefe principal.
  // Sin la opción, `mapa.minijefe` queda exactamente como lo generó niveles.js (solo el bombardero pesado del nivel 1).
  if (j.minijefes13 && !j.mapa.jefe) j.mapa.minijefe = minijefe13De(n);
  j.jugador = { ...nuevoJugador(j.avion15), inv: 60 };
  j.eventos.push('nivel');
}

/** Pasa la partida al nivel `n` conservando puntos, vidas y armas (la usan los modos que encadenan o saltan niveles). */
export function irANivel(j, n) { empezarNivel(j, Math.max(1, Math.min(ULTIMO_NIVEL, n))); }

/** Lleva el nivel actual directo al combate final: sin oleadas, el scroll ya está en el final y el jefe entra enseguida. */
export function saltarAlJefe(j) {
  j.scroll = j.scrollPrev = j.mapa.largo;
  j.idxEvento = j.mapa.eventos.length;
  j.cartelT = 0;
}

export const vivo = j => j.fase === 'jugando' && j.jugador.muerto === 0;

/** Un jefe derrotado registra aquí su evento de desbloqueo; no se suma a `j.eventos` para no alterar la huella de la campaña original. */
export function registrarJefe15(j, b, id14 = null) {
  const originales = { 1: 'b01-poseidon', 2: 'b02-coloso', 3: 'b03-anubis', 4: 'b04-omega' };
  const id = id14 ?? originales[b.variante] ?? (b.def13 ? null : b.id);
  if (!id || b.clase === 'minijefe') return;
  j.desbloqueosNuevos.push({ tipo: 'jefe', id, nivel: j.nivel });
  j.desbloqueosNuevos.push({ tipo: 'capitulo', capitulo: Math.ceil(j.nivel / 5), nivel: j.nivel });
}

/**
 * Avanza la habilidad del avión con el reloj de la simulación (nunca en pausa: `paso` no se llama) y aplica sus efectos al jugador.
 * Solo los aviones nuevos tienen `j.hab`; Classic sigue sin contadores ni eventos adicionales.
 */
function actualizarHabilidad15(j, entrada) {
  const def = j.avion15, S = j.hab, p = j.jugador;
  if (!S || !def.habilidad) return;
  const recargaAntes = S.recarga;
  const iniciada = pasoHabilidad(S, def, !!entrada.habilidad && vivo(j));
  const id = def.habilidad.id;
  p.camuflaje = id === 'camuflaje' ? S.activa : 0;
  p.impulso = id === 'aceleracion' && S.activa > 0 ? 1 : 0;
  p.escudoHab = id === 'renacimiento' && S.activa > 0 ? 1 : 0;
  p.plasma = id === 'plasma' ? S.activa : 0;
  if (iniciada === 'activada') {
    j.eventos.push('avion:habilidad:' + id, def.habilidad.sonido);
    if (id === 'descarga') descarga15(j, def.habilidad);
  }
  if (recargaAntes > 0 && S.recarga === 0) j.eventos.push('avion:recarga');
}

/** Descarga eléctrica de Thunder: daño configurable a enemigos cercanos y tope para jefes (nunca una eliminación automática). */
function descarga15(j, H) {
  const p = j.jugador, radio = H.radio ?? 64;
  for (const e of j.enemigos) {
    if (e.hp > 0 && !e.muriendo && Math.hypot(e.x - p.x, e.y - p.y) <= radio) { e.hp -= H.dano ?? 2; e.flash = 4; }
  }
  const b = j.jefe;
  if (b && !b.muriendo && b.y > 0 && Math.hypot(b.x - p.x, b.y - p.y) <= radio + 16) {
    const nucleo = b.componentes ? b.hpNucleo : b.hp;
    const d = Math.min(H.limiteJefe ?? 2, Math.max(0, nucleo - 1));
    if (d > 0) golpearJefe(j, { x: b.x, y: b.y, w: 2, h: 2 }, d);
  }
  suceso(j, 'habilidad', 'avion:descarga', p.x, p.y);
}
/** Si un enemigo puede recibir disparos ahora (las reglas de la 1.0: en pantalla, no escondido en una emboscada, submarino visible). */
export const puedeRecibir = e => e.y > -4 && !(e.ruta === 'emboscada' && e.aviso > 0) && !(e.sup && !submarinoVulnerable(e));
export const choca = (a, b) => Math.abs(a.x - b.x) * 2 < (a.w + b.w) && Math.abs(a.y - b.y) * 2 < (a.h + b.h);

/** Suma puntos. `multiplica`: los puntos de combate y premios se multiplican por la doble puntuación (no el bono de fin de nivel). */
export function sumar(j, p, multiplica = true) {
  j.puntos += multiplica ? p * j.mods.puntos : p;
  while (j.puntos >= j.proximaVida) {
    j.vidas++;
    j.proximaVida += VIDA_EXTRA_CADA;
    j.eventos.push('vida');
  }
}

/**
 * Una explosión (para el dibujo y el sonido). `tipo`: qué se destruyó (el dibujo usa su animación de destrucción); `clase` y `entidad` (etapa 7)
 * solo dicen qué efecto corresponde (jugador, escolta, secundaria, componente, jefe, jefeFinal, resto…). No cambian nada de la partida.
 */
export function explotar(j, x, y, grande = false, tipo = null, clase = null, entidad = tipo, fase = 0) {
  j.explosiones.push({ x, y, t: 0, max: grande ? 40 : 22, grande, tipo, clase, entidad, fase });
  j.eventos.push(grande ? 'explosionGrande' : 'explosion');
}

// ---------------------------------------------------------------- aparición de enemigos

/** Exportada para las pruebas (ubicar un enemigo puntual); el juego la usa solo internamente. */
export function crearEnemigo(j, tipo, datos) {
  const T = TIPOS[tipo];
  const e = { tipo, w: T.w, h: T.h, hp: esBombardero(tipo) ? vidaBombardero(tipo, j.nivel) : T.hp, t: 0, flash: 0, aviso: 0, fuegoT: 30 + j.rng() * j.dif.cadencia, ...datos };
  e.hpMax = e.hp;
  if (esBombardero(tipo)) { e.def = BOMBARDEROS[tipo]; e.muriendo = 0; e.alt = false; e.ciclos = 0; }
  if (esSuperficie(tipo)) {
    e.sup = SUPERFICIE[tipo]; e.ciclos = 0; e.alt = false; e.rondas = 0; e.disparoT = 0;
    e.angs = e.sup.torretas.map(() => Math.PI / 2); // las torretas empiezan apuntando hacia abajo (hacia el jugador)
    if (e.sup.movimiento.tipo === 'submarino') e.sub = { estado: 'sumergido', t: 40 }; // entra sumergido; emerge al rato, siempre con aviso
  }
  e.x0 = e.x;
  e.y0 = e.y;
  j.enemigos.push(e);
  j.stats.total++;
  return e;
}

export function lanzarEvento(j, ev) {
  if (ev.tipo === 'escuadra') {
    const id = j.sigEscuadra++;
    j.escuadras.set(id, { total: ev.n, fuera: 0, derribados: 0, roja: ev.clase === 'rojo', x: ev.x, y: 40 });
    for (let i = 0; i < ev.n; i++) {
      let x = ev.x, y = -14, lado = ev.lado;
      if (ev.ruta === 'lateral' || ev.ruta === 'rapida') { x = ev.lado > 0 ? -12 : ANCHO + 12; y = 40 + (ev.x / ANCHO) * 60; }
      // Ataque cruzado: la mitad entra por la esquina izquierda y la otra mitad por la derecha.
      if (ev.ruta === 'diagonal') { lado = i % 2 ? -1 : 1; x = lado > 0 ? -10 : ANCHO + 10; y = -6 - Math.floor(i / 2) * 4; }
      // Emboscada nocturna: entra por un costado, pero antes avisa (marca en el borde) durante AVISO_EMBOSCADA pasos.
      if (ev.ruta === 'emboscada') { x = ev.lado > 0 ? -12 : ANCHO + 12; y = 90 + i * 26; }
      j.pendientes.push({ espera: i * ev.sep, tipo: ev.clase, datos: { x, y, ruta: ev.ruta, lado, escuadra: id, giro: 60 + (ev.x % 40), yb: 70 + (ev.x % 50), fase: i * 0.6, ...(ev.ruta === 'emboscada' ? { aviso: AVISO_EMBOSCADA } : {}) } });
    }
  } else if (ev.tipo === 'bombardero') {
    const clase = ev.clase ?? 'bombardero', D = BOMBARDEROS[clase], M = D.movimiento;
    const lado = ev.lado ?? (ev.x < ANCHO / 2 ? 1 : -1), porLado = M.tipo === 'diagonal' || M.tipo === 'fantasma';
    const datos = { x: porLado ? (lado > 0 ? -22 : ANCHO + 22) : ev.x, y: porLado ? 34 : -24, ruta: 'bombardero', lado, yObjetivo: 54 + j.rng() * 30, permanencia: M.permanencia ?? 420 };
    if (D.aviso) {
      // Los bombarderos grandes avisan antes de entrar: una flecha discreta en el borde por donde van a aparecer (y un sonido), sin tapar la vista.
      j.avisos.push({ x: porLado ? (lado > 0 ? 6 : ANCHO - 6) : ev.x, y: porLado ? datos.y : 8, lado: porLado ? lado : 0, t: AVISO_ENTRADA, tipo: clase });
      j.eventos.push('avisoBombardero');
      j.pendientes.push({ espera: AVISO_ENTRADA, tipo: clase, datos });
    } else crearEnemigo(j, clase, datos);
  } else if (ev.tipo === 'superficie') aparecerSuperficie(j, ev);
}

/**
 * Enemigo de superficie: busca, cerca de `ev.x`, un lugar donde la huella entera del modelo quede sobre una superficie compatible (agua para los
 * barcos, tierra para los terrestres) y elige el modelo entre los del capítulo y nivel (o el pedido por el evento, si cabe). Si no hay lugar, no aparece.
 */
function aparecerSuperficie(j, ev) {
  for (let intento = 0; intento < 12; intento++) {
    const x = (ev.x + intento * 37) % (ANCHO - 24) + 12;
    const sup = superficieEn(j, x, -16);
    if (!sup) continue;
    // Como mucho un barco grande (destructor o crucero) a la vez: no saturar la pantalla con balas de varias capas.
    const hayGrande = j.enemigos.some(e => e.sup?.h >= 40);
    const posibles = candidatos(j.nivel, sup).filter(t => !(hayGrande && SUPERFICIE[t].h >= 40) && cabe(j, SUPERFICIE[t], x, -SUPERFICIE[t].h / 2 - 4));
    if (!posibles.length) continue;
    // Un solo candidato: sin consumir azar (los niveles que solo tienen los modelos originales quedan iguales).
    const tipo = ev.clase && posibles.includes(ev.clase) ? ev.clase : posibles.length === 1 ? posibles[0] : posibles[Math.floor(j.rng() * posibles.length)];
    const D = SUPERFICIE[tipo];
    const datos = { x, y: -D.h / 2 - 4, ruta: 'superficie', vx: 0, vy: 0, rumbo: Math.PI / 2 };
    if (tipo === 'lancha') datos.vx = (j.rng() - 0.5) * 0.3; // deriva original
    if (D.movimiento.tipo === 'diagonal') { datos.vx = (x < ANCHO / 2 ? 1 : -1) * D.movimiento.vel; datos.vy = D.movimiento.vel * 0.6; }
    if (ev.convoy) { datos.rumbo = ev.convoy > 0 ? 0 : Math.PI; datos.convoy = true; }
    // Se crea después de que el scroll ya avanzó en este paso: el primer movimiento no lo vuelve a sumar (si no, queda medio píxel corrido del terreno verificado).
    crearEnemigo(j, tipo, { ...datos, recienCreado: true });
    return;
  }
}

// ---------------------------------------------------------------- un paso

/** Posición del paso anterior de todo lo que se mueve: el dibujo interpola entre las dos según el tiempo transcurrido (pantallas de más de 60 Hz). */
function guardarPrevias(j) {
  j.scrollPrev = j.scroll;
  const p = j.jugador;
  p.px = p.x; p.py = p.y;
  for (const l of [j.enemigos, j.balas, j.balasEnemigas, j.premios, j.escoltas, j.restos]) for (const e of l) { e.px = e.x; e.py = e.y; }
  if (j.jefe) { j.jefe.px = j.jefe.x; j.jefe.py = j.jefe.y; }
}

/** `entrada`: { izq, der, arr, aba, fuego, rizo } (rizo solo en el paso en que se pidió). */
export function paso(j, entrada) {
  j.eventos.length = 0;
  j.t++;
  podarSucesos(j);
  j.faseT++;
  guardarPrevias(j);
  for (const x of j.explosiones) x.t++;
  j.explosiones = j.explosiones.filter(x => x.t <= x.max);

  if (j.fase === 'fin' || j.fase === 'victoria') return;
  if (j.fase === 'completo') {
    moverJugador(j, { ...entrada, fuego: false, rizo: false });
    if (j.faseT >= 220) {
      if (j.nivel >= ULTIMO_NIVEL) {
        j.fase = 'victoria'; j.faseT = 0; j.eventos.push('victoria');
        // Sin continuaciones en la versión actual: se registra la campaña limpia para desbloquear Omega.
        j.desbloqueosNuevos.push({ tipo: 'campaña', continuaciones: j.continuaciones, asistencias: j.asistencias + (j.dios ? 1 : 0) });
      }
      else empezarNivel(j, j.nivel + 1);
    }
    return;
  }

  if (j.cartelT) j.cartelT--;
  for (const a of j.avisos) a.t--;
  j.avisos = j.avisos.filter(a => a.t > 0);
  const avanza = j.scroll < j.mapa.largo;
  if (avanza) j.scroll = Math.min(j.mapa.largo, j.scroll + VEL_SCROLL);

  // Oleadas que llegan y miembros de escuadrilla que todavía esperan su turno.
  while (j.idxEvento < j.mapa.eventos.length && j.mapa.eventos[j.idxEvento].s <= j.scroll) lanzarEvento(j, j.mapa.eventos[j.idxEvento++]);
  for (const p of j.pendientes) if (--p.espera <= 0) crearEnemigo(j, p.tipo, p.datos);
  j.pendientes = j.pendientes.filter(p => p.espera > 0);
  if (!avanza && !j.jefeAparecio) { if (j.mapa.jefe) aparecerJefe(j); else if (j.mapa.minijefe) aparecerMinijefe(j); }

  actualizarHabilidad15(j, entrada); // reloj de simulación: detenido en pausa y entre niveles
  moverJugador(j, entrada);
  const p = j.jugador;

  moverProyectiles(j, puedeRecibir);

  // Tiempo lento (etapa 8): los aviones enemigos avanzan su rutina (movimiento y disparo) al 60 % con un reloj propio. La simulación sigue a 60 pasos
  // por segundo y el jugador no cambia. Los de superficie van pegados al terreno y no se frenan (sus proyectiles sí).
  const lento = j.mods.lento;
  for (const e of j.enemigos) {
    if (lento < 1 && !e.sup) { e.reloj = (e.reloj ?? 0) + lento; if (e.reloj < 1) continue; e.reloj -= 1; }
    e.t++;
    if (e.flash) e.flash--;
    mover(e, j, avanza);
    dispararEnemigo(e, j);
  }
  if (j.jefe) {
    // Tiempo lento (etapa 8): el jefe avanza su rutina al 60 % (reloj propio); destruyéndose, sigue a velocidad normal.
    if (lento < 1 && !j.jefe.muriendo) { j.jefe.reloj = (j.jefe.reloj ?? 0) + lento; if (j.jefe.reloj >= 1) { j.jefe.reloj -= 1; actualizarJefe(j); } }
    else actualizarJefe(j);
  }
  actualizarProgramas(j, vivo(j)); // patrones de varios pasos (herramientas y familias nuevas; la campaña no los usa todavía)
  avanzarImpactos(j);

  // Disparos del jugador contra enemigos, jefe y proyectiles destructibles.
  chocarAliados(j, puedeRecibir, (caja, dano) => golpearJefe(j, caja, dano));

  // El jugador (y sus escoltas) contra balas y aviones enemigos.
  if (vivo(j)) {
    const yo = { x: p.x, y: p.y, w: 4, h: 4 };
    chocarEnemigos(j, b => golpearJugador(j, b), e => { destruirEscolta(j, e); explotar(j, e.x, e.y, false, null, 'escolta'); j.eventos.push('escoltaDerribada'); });
    if (vivo(j) && !p.rizo) {
      for (const e of j.enemigos) {
        if (e.hp > 0 && TIPOS[e.tipo].aire && !(e.ruta === 'emboscada' && e.aviso > 0) && choca(yo, e) && golpearJugador(j)) { if (!e.def) { e.hp = 0; } break; }
      }
      if (j.jefe && !j.jefe.muriendo && choca(yo, j.jefe)) golpearJugador(j);
    }
  }

  // Bajas y salidas.
  const quedan = [];
  for (const e of j.enemigos) {
    if (e.hp <= 0 && e.def) {
      // Bombardero destruido: puntos y premio UNA sola vez; sin ataques ni choques; explosiones sucesivas hasta quitarlo.
      if (!e.muriendo) { derribar(j, e); e.muriendo = 1; e.aviso = 0; e.rondas = 0; }
      else e.muriendo++;
      if (e.muriendo % 6 === 0) explotar(j, e.x + (j.rng() - 0.5) * e.w, e.y + (j.rng() - 0.5) * e.h, e.muriendo % 18 === 0, null, 'secundaria', e.tipo);
      if (e.muriendo < DURACION_DESTRUCCION) quedan.push(e);
    } else if (e.hp <= 0 && e.sup) {
      // Superficie destruida: puntos y premio una sola vez; la entidad sale de la simulación (sin choque ni ataques) y quedan sus restos.
      derribar(j, e);
      if (e.sup.premio && j.rng() < e.sup.premio) j.premios.push(nuevoPremio(j, e.x, e.y, tipoDe(j, 'superficie'), 'superficie'));
      j.restos.push({ tipo: e.tipo, x: e.x, y: e.y, t: 0, naval: e.sup.categoria === 'agua', angs: e.angs.slice(), rumbo: e.rumbo, w: e.w, h: e.h });
    } else if (e.hp <= 0) { derribar(j, e); cerrarEscuadra(j, e); }
    else if (fuera(e)) cerrarEscuadra(j, e);
    else quedan.push(e);
  }
  j.enemigos = quedan;
  // Restos de superficie: avanzan con el terreno; los barcos grandes y el búnker estallan varias veces; los barcos se hunden y los terrestres
  // quedan hasta salir de la pantalla.
  for (const r of j.restos) {
    r.t++;
    if (avanza) r.y += VEL_SCROLL;
    if (r.h >= 16 && r.t < 60 && r.t % 9 === 0) explotar(j, r.x + (j.rng() - 0.5) * r.w, r.y + (j.rng() - 0.5) * r.h, r.t % 27 === 0, null, 'resto', r.tipo);
  }
  j.restos = j.restos.filter(r => r.y < ALTO + 40 && !(r.naval && r.t > DURACION_HUNDIMIENTO));

  // Efectos temporales (etapa 8): el tiempo corre solo durante el juego activo (ni en pausa, ni entre niveles, ni con el jugador derribado).
  if (vivo(j) && j.activos.length) actualizarActivos(j, apiDe(j));

  // Premios: el movimiento de la 1.0 (baja y oscila); con el imán, los cercanos van hacia el jugador.
  const iman = vivo(j) ? j.mods.iman : 0;
  for (const pr of j.premios) {
    pr.t++;
    if (pr.estado === 'generado') pr.estado = 'aparicion';
    else if (pr.estado === 'aparicion' && pr.t >= PASOS_APARICION) pr.estado = 'disponible';
    if (iman) {
      const dx = p.x - pr.x, dy = p.y - pr.y, d = Math.hypot(dx, dy);
      if (d < iman && d > 0) { const v = Math.min(d, 2.6); pr.x += (dx / d) * v; pr.y += (dy / d) * v; pr.estado = 'atraccion'; continue; }
    }
    if (pr.estado === 'atraccion') pr.estado = 'disponible';
    pr.y += 0.45;
    pr.x += Math.sin(pr.t * 0.05) * 0.4;
  }
  j.premios = j.premios.filter(pr => {
    if (pr.estado === 'recogido') return false; // ya recogido en este paso (colisión simultánea): no se aplica dos veces
    if (vivo(j) && Math.abs(pr.x - p.x) < 10 && Math.abs(pr.y - p.y) < 10) { tomarPremio(j, pr); return false; }
    if (pr.y < ALTO + 12 && pr.x > -24 && pr.x < ANCHO + 24) return true;
    pr.estado = 'eliminado';
    return false;
  });

  // Fin del nivel: escenario recorrido, jefe derrotado (si lo hay) y sin aviones en el aire.
  const aire = j.enemigos.some(e => TIPOS[e.tipo].aire) || j.pendientes.length > 0;
  if (!avanza && (!(j.mapa.jefe || j.mapa.minijefe) || j.jefeDerrotado) && !aire && j.fase === 'jugando' && p.muerto === 0) {
    if (++j.finT >= 90) {
      j.porcentaje = j.stats.total ? Math.round((j.stats.derribados / j.stats.total) * 100) : 100;
      j.bonus = j.porcentaje * 100 + (j.porcentaje === 100 ? 10000 : 0);
      sumar(j, j.bonus, false);
      // Recompensa de fin de nivel (preparada; probabilidad 0 por omisión, sin gastar números del generador).
      const recompensa = tirarPremio(j, 'nivel');
      if (recompensa) { suceso(j, 'recompensa', recompensa, p.x, p.y); aplicarPremio(j, recompensa); }
      j.enemigos = [];
      vaciar(j, j.balasEnemigas);
      j.fase = 'completo';
      j.faseT = 0;
      j.eventos.push('completo');
      // Desbloqueos centralizados: se entregan a la capa de persistencia al terminar el paso, sin tocar la huella.
      j.desbloqueosNuevos.push({ tipo: 'nivel', nivel: j.nivel });
      if (j.nivel % 5 === 0) j.desbloqueosNuevos.push({ tipo: 'capitulo', capitulo: j.nivel / 5, nivel: j.nivel });
    }
  }
}