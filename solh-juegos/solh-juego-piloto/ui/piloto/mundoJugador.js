// mundo: parte de mundo.js (ver ese archivo). Comparte funciones con él por import/export.
import { ALTO, ANCHO } from './constantes.js';
import { dispararJugador, disparoEscolta, vaciar } from './proyectiles.js';
import { PROYECTILES, potenciaMaxima } from './armas.js';
import { PREMIOS, activarEfecto, elegirPorRareza, limpiarTemporales, nuevoPremio, quitarEfecto, suceso, tipoDe, tirarPremio } from './premios.js';
import { DURACION_RIZO, RESPAWN, TIPOS, VEL_JUGADOR, explotar, nuevoJugador, puedeRecibir, sumar } from './mundo.js';
import { vidaTotal } from './mundoJefes.js';

// ---------------------------------------------------------------- jugador

export function moverJugador(j, entrada) {
  const p = j.jugador;
  if (p.muerto > 0) {
    actualizarEscoltas(j);
    if (--p.muerto === 0) {
      if (j.vidas > 0) Object.assign(p, nuevoJugador());
      else { j.fase = 'fin'; j.faseT = 0; j.eventos.push('fin'); }
    }
    return;
  }
  const dx = (entrada.der ? 1 : 0) - (entrada.izq ? 1 : 0), dy = (entrada.aba ? 1 : 0) - (entrada.arr ? 1 : 0);
  // Hipervelocidad: mismos límites y misma caja. `impulso` es la aceleración de Viper; en Classic vale 0.
  const k = dx && dy ? Math.SQRT1_2 : 1;
  const v = (j.avion15?.vel ?? VEL_JUGADOR) * j.mods.velJugador * (p.impulso ? 1.45 : 1);
  const acel = j.avion15?.acel ?? 0;
  if (acel > 0) {
    // Inercia visual y de control de los aviones nuevos; la hitbox no cambia. Classic sigue con movimiento instantáneo exacto.
    const objetivoX = dx * v * k, objetivoY = dy * v * k;
    p.vx = (p.vx ?? 0) + (objetivoX - (p.vx ?? 0)) * acel;
    p.vy = (p.vy ?? 0) + (objetivoY - (p.vy ?? 0)) * acel;
    const nx = Math.max(9, Math.min(ANCHO - 9, p.x + p.vx)), ny = Math.max(26, Math.min(ALTO - 14, p.y + p.vy));
    if (nx !== p.x + p.vx) p.vx = 0;
    if (ny !== p.y + p.vy) p.vy = 0;
    p.x = nx; p.y = ny;
  } else {
    p.x = Math.max(9, Math.min(ANCHO - 9, p.x + dx * v * k));
    p.y = Math.max(26, Math.min(ALTO - 14, p.y + dy * v * k));
  }
  actualizarEscoltas(j); // antes de disparar: las balas de las escoltas salen de su lugar de este paso
  if (p.inv) p.inv--;
  if (p.rizo) p.rizo--;
  if (p.fuegoT > 0) p.fuegoT--; // puede quedar en (−1, 0] con el disparo rápido: el resto se descuenta del próximo intervalo
  if (entrada.rizo && !p.rizo && j.rizos > 0) {
    p.rizo = DURACION_RIZO;
    j.rizos--;
    j.eventos.push('rizo');
  }
  // Armas del jugador (registro de armas.js, motor de proyectiles.js). Con la configuración por omisión, las mismas balas que la 1.0.
  if (dispararJugador(j, p, entrada)) {
    for (const e of escoltasActivas(j)) disparoEscolta(j, e); // misma salida que antes en formación: x ± 15, y − 4
    j.eventos.push('disparo');
  }
}

// ---------------------------------------------------------------- escoltas

/**
 * Formaciones de escolta: el lugar de cada escolta respecto del jugador (unidades lógicas). Por ahora solo está activa la lateral (la de la versión 1.0);
 * las demás quedan definidas para más adelante, sin ventajas nuevas.
 */
export const FORMACIONES = {
  lateral: [{ dx: -15, dy: 2 }, { dx: 15, dy: 2 }],
  triangular: [{ dx: -11, dy: 9 }, { dx: 11, dy: 9 }],
  defensiva: [{ dx: -9, dy: 12 }, { dx: 9, dy: 12 }],
  ofensiva: [{ dx: -12, dy: -6 }, { dx: 12, dy: -6 }],
  concentrada: [{ dx: -10, dy: 2 }, { dx: 10, dy: 2 }],
  abierta: [{ dx: -22, dy: 4 }, { dx: 22, dy: 4 }],
};
export const FORMACIONES_ACTIVAS = ['lateral'];
/** Caja de choque de una escolta (igual que en la 1.0) y pasos que tarda en llegar a su lugar desde abajo de la pantalla. */
const CAJA_ESCOLTA = { w: 7, h: 6 };
const PASOS_DESTRUIDA = 60;

/** Dónde va la escolta según la formación: al lado del jugador, sin salirse de la pantalla. */
function lugarDe(j, e) {
  const s = FORMACIONES[j.formacion][e.slot], p = j.jugador;
  return { x: Math.max(6, Math.min(ANCHO - 6, p.x + s.dx)), y: p.y + s.dy };
}
/** Una escolta nueva entra desde abajo de la pantalla hacia su lugar en la formación. */
function crearEscolta(j, slot) {
  const e = { id: j.sigEscolta++, slot, lado: Math.sign(FORMACIONES[j.formacion][slot].dx), estado: 'entrando', t: 0, hp: 1, ...CAJA_ESCOLTA, x: 0, y: ALTO + 14 };
  e.x = lugarDe(j, e).x;
  e.px = e.x; e.py = e.y;
  return e;
}
/** Para pruebas y herramientas: `n` escoltas ya en formación. */
export function ponerEscoltas(j, n) {
  j.escoltas = Array.from({ length: n }, (_, slot) => { const e = crearEscolta(j, slot); Object.assign(e, lugarDe(j, e), { estado: 'formacion' }); e.px = e.x; e.py = e.y; return e; });
}
function actualizarEscoltas(j) {
  for (const e of j.escoltas) {
    e.t++;
    if (e.estado === 'destruida') continue;
    const l = lugarDe(j, e);
    if (e.estado === 'entrando') {
      // Sube rápido y frena al llegar; dispara y puede recibir balazos desde que aparece.
      const dy = l.y - e.y;
      e.y += Math.sign(dy) * Math.min(Math.abs(dy), Math.max(1.2, Math.abs(dy) * 0.1));
      e.x += (l.x - e.x) * 0.25;
      if (Math.abs(l.y - e.y) < 0.5 && Math.abs(l.x - e.x) < 0.5) e.estado = 'formacion';
    }
    if (e.estado === 'formacion') { e.x = l.x; e.y = l.y; }
  }
  j.escoltas = j.escoltas.filter(e => e.estado !== 'destruida' || e.t < PASOS_DESTRUIDA);
}
export function destruirEscolta(j, e) {
  e.estado = 'destruida';
  e.t = 0;
}
/** Las escoltas que están volando (no destruidas). */
export function escoltasActivas(j) {
  return j.escoltas.filter(e => e.estado !== 'destruida');
}

/** `b`: el proyectil que lo tocó (si fue uno). El escudo (etapa 8) absorbe el impacto: se gasta, da un instante de invulnerabilidad y borra el proyectil. */
export function golpearJugador(j, b = null) {
  const p = j.jugador;
  if (j.dios || p.inv || p.rizo || p.muerto) return false;
  // Escudo de renacimiento (etapa 15): absorbe UN impacto y cancela la habilidad. Un rizo ya impide el choque, así que no gasta el escudo.
  if (p.escudoHab > 0) {
    p.escudoHab = 0;
    if (j.hab) j.hab.activa = 0;
    p.inv = 60;
    if (b && !PROYECTILES[b.tipo]?.haz) b.vivo = false;
    j.eventos.push('avion:escudo');
    return true;
  }
  if (j.mods.escudo > 0) {
    quitarEfecto(j, 'S', apiDe(j), 'impacto');
    p.inv = 40;
    if (b && !PROYECTILES[b.tipo]?.haz) b.vivo = false;
    j.eventos.push('escudo');
    return true;
  }
  explotar(j, p.x, p.y, true, null, 'jugador');
  j.vidas--;
  j.potencia = Math.max(1, j.potencia - 1);
  for (const e of escoltasActivas(j)) destruirEscolta(j, e); // al morir el jugador se pierden las escoltas
  p.muerto = RESPAWN;
  limpiarTemporales(j, apiDe(j)); // política de muerte: se pierden los efectos temporales
  vaciar(j, j.balasEnemigas);
  j.eventos.push('muerte');
  return true;
}

// ---------------------------------------------------------------- daño y premios

export function derribar(j, e) {
  j.stats.derribados++;
  sumar(j, TIPOS[e.tipo].puntos);
  explotar(j, e.x, e.y, !!e.def, e.def ? null : e.tipo, 'derribo', e.tipo);
  // La tirada de probabilidad es la de la 1.0; el tipo sale de la tabla del origen (por omisión, P/E/R como en la 1.0).
  if (e.def && j.rng() < e.def.premio) j.premios.push(nuevoPremio(j, e.x, e.y, tipoDe(j, 'bombardero'), 'bombardero'));
  // Enemigos de élite: solo con los premios ampliados (probabilidad 0 en la campaña original: no gasta números del generador).
  if (e.tipo === 'elite' || e.tipo === 'experimental') { const t = tirarPremio(j, 'elite'); if (t) j.premios.push(nuevoPremio(j, e.x, e.y, t, 'elite')); }
  if (e.escuadra) {
    const s = j.escuadras.get(e.escuadra);
    if (s) { s.derribados++; s.x = e.x; s.y = e.y; }
  }
}

/** Una escuadrilla roja derribada completa deja un premio donde cayó el último. */
export function cerrarEscuadra(j, e) {
  const s = e.escuadra && j.escuadras.get(e.escuadra);
  if (!s) return;
  s.fuera++;
  if (s.fuera < s.total) return;
  if (s.roja && s.derribados === s.total) {
    j.premios.push(nuevoPremio(j, Math.max(12, Math.min(ANCHO - 12, s.x)), Math.max(20, s.y), tipoDe(j, 'escuadraRoja'), 'escuadraRoja'));
  }
  j.escuadras.delete(e.escuadra);
}

/** Recoge un premio (una sola vez: queda marcado como recogido). Los puntos y eventos son los de la 1.0. */
export function tomarPremio(j, pr) {
  pr.estado = 'recogido';
  suceso(j, 'recogido', pr.tipo, pr.x, pr.y);
  sumar(j, 200); // antes del efecto: la doble puntuación no multiplica el premio que la activa (mismos puntos y eventos que la 1.0)
  aplicarPremio(j, pr.tipo);
  j.eventos.push('premio');
}
/** Aplica un premio del registro: su acción inmediata o su efecto temporal (si no se puede activar, 500 puntos). Exportada para el laboratorio. */
export function aplicarPremio(j, id) {
  const d = PREMIOS[id];
  if (!d) return null;
  j.premiosNivel[id] = (j.premiosNivel[id] ?? 0) + 1;
  if (d.duracion) {
    const r = activarEfecto(j, id, apiDe(j));
    if (r === 'rechazado') sumar(j, 500);
    return r;
  }
  d.alRecoger(j, apiDe(j), d);
  return 'inmediato';
}

/**
 * Lo que los premios del registro pueden hacer sobre la partida (premios.js no conoce mundo.js). Un objeto por partida, creado una vez.
 * Potencia, escoltas, rizo y vida: exactamente las reglas de la 1.0.
 */
const apis = new WeakMap();
export function apiDe(j) {
  let api = apis.get(j);
  if (api) return api;
  api = {
    sumar: p => sumar(j, p),
    potencia: () => { if (j.potencia < potenciaMaxima(j.armas)) j.potencia++; else sumar(j, 1000); },
    agregarEscoltas: () => { // dos escoltas: las que falten entran desde abajo
      for (let slot = 0; slot < FORMACIONES[j.formacion].length; slot++) if (!escoltasActivas(j).some(e => e.slot === slot)) j.escoltas.push(crearEscolta(j, slot));
    },
    rizo: () => { j.rizos = Math.min(9, j.rizos + 1); },
    vida: () => { j.vidas++; j.eventos.push('vida'); },
    /** Superbomba: borra los proyectiles enemigos y daña a los enemigos a la vista; al jefe le saca a lo sumo `limiteJefe` y nunca lo mata. */
    superbomba: (dano, limiteJefe) => {
      vaciar(j, j.balasEnemigas);
      for (const e of j.enemigos) if (e.hp > 0 && !e.muriendo && e.y < ALTO && puedeRecibir(e)) { e.hp -= dano; e.flash = 4; }
      const b = j.jefe;
      if (b && !b.muriendo && b.y > 0) {
        const nucleo = b.componentes ? b.hpNucleo : b.hp, d = Math.min(limiteJefe, nucleo - 1);
        if (d > 0) { if (b.componentes) { b.hpNucleo -= d; b.hp = vidaTotal(b); } else b.hp -= d; b.flash = 6; }
      }
      j.eventos.push('superbomba');
      suceso(j, 'superbomba', 'B', j.jugador.x, j.jugador.y);
    },
    /** Superpoder LH: la superarma de la etapa 6 durante `pasos` (dispara sola; sin invulnerabilidad). */
    superarma: pasos => { const p = j.jugador; p.super = pasos; p.superT = 0; j.eventos.push('arma:superarma'); j.eventos.push('superarma'); },
    /** Premio sorpresa: una recompensa de la tabla por rareza (solo premios habilitados y elegibles; nunca negativa, nunca otro sorpresa). */
    sorpresa: () => {
      const id = elegirPorRareza(j.rng, j.configPremios, j.nivel, { excluir: ['?'], j }) ?? 'P';
      suceso(j, 'sorpresa', id, j.jugador.x, j.jugador.y);
      aplicarPremio(j, id);
    },
  };
  apis.set(j, api);
  return api;
}