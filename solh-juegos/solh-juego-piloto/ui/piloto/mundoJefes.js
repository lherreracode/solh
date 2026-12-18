// mundo: parte de mundo.js (ver ese archivo). Comparte funciones con él por import/export.
import { ANCHO } from './constantes.js';
import { emitirEnemigo, vaciar } from './proyectiles.js';
import { PATRONES } from './armas.js';
import { PREMIOS, nuevoPremio, tipoDe } from './premios.js';
import { faseDe } from './minijefes.js';
import { JEFES14, fase14De, jefe14De } from './jefes.js';
import { AVISO, JEFES, MINIJEFES, choca, explotar, lanzarEvento, registrarJefe15, sumar, vivo } from './mundo.js';
import { abanico, anguloAl, bala } from './mundoEnemigos.js';

export function aparecerMinijefe(j) {
  const M = MINIJEFES[j.mapa.minijefe];
  j.jefe = {
    tipo: 'jefe', clase: 'minijefe', id: j.mapa.minijefe, nombre: M.nombre, x: ANCHO / 2, y: -40, px: ANCHO / 2, py: -40, w: M.w, h: M.h,
    hp: M.hp, hpNucleo: M.hp, t: 0, flash: 0, muriendo: 0, aviso: 0,
    componentes: M.componentes.map(c => ({ ...c, hpMax: c.hp, flash: 0 })),
  };
  if (M.etapa13) {
    // Etapa 13: campos propios de la máquina de estados; el minijefe original sigue con su rutina de siempre.
    Object.assign(j.jefe, {
      def13: M, estado: 'esperando', estadoT: 0, fase: 0, ciclo: 0, angulo: 0, oculto: 0, rafagaT: 0, criticoHecho: false,
      componentes: M.componentes.map(c => ({ ...c, hpMax: c.hp, flash: 0, estado: 'intacto' })),
    });
  }
  j.jefe.hpMax = M.hp + M.componentes.reduce((a, c) => a + c.hp, 0);
  j.jefeAparecio = true;
  j.eventos.push('minijefe');
}

/** Vida total que muestra la barra: núcleo + componentes vivos. */
export const vidaTotal = b => b.hpNucleo + b.componentes.reduce((a, c) => a + Math.max(0, c.hp), 0);

function actualizarMinijefe(j) {
  const b = j.jefe, d = j.dif;
  if (b.def13) { actualizarMinijefe13(j, b, d); return; }
  const motores = b.componentes.filter(c => c.hp > 0);
  const lento = motores.length === 0 ? 0.45 : motores.length === 1 ? 0.75 : 1;
  if (b.y < 70) { b.y += 0.5; return; }
  b.t++;
  b.x = ANCHO / 2 + Math.sin(b.t * 0.006 * lento) * 70;
  if (!vivo(j)) return;
  const M = MINIJEFES[b.id];
  // Cada motor vivo dispara ráfagas cortas apuntadas, alternados (el de nivel 1 es un primer jefe: ráfagas de 2 y abanicos de 3).
  for (const [i, c] of b.componentes.entries()) {
    if (c.hp <= 0) continue;
    const fase = (b.t + i * Math.floor(M.cicloRafaga / 2)) % M.cicloRafaga;
    if (fase < M.rafaga * 7 && fase % 7 === 0) bala(j, b.x + c.dx, b.y + c.dy + 4, anguloAl(j, b.x + c.dx, b.y + c.dy), d.bala);
  }
  // Abanico desde la nariz, con aviso previo; sin motores (daño crítico) dispara más seguido pero más angosto.
  const ciclo = motores.length ? 120 : 80;
  if (b.t % ciclo === ciclo - AVISO) b.aviso = AVISO;
  if (b.aviso && --b.aviso === 0) abanico(j, b.x, b.y + 14, anguloAl(j, b.x, b.y + 14), M.abanico, motores.length ? M.apertura : M.apertura * 0.7, d.bala * 1.05);
}

// ---------------------------------------------------------------- etapa 13: máquina de estados de los minijefes

/** Los ataques que cubren mucha pantalla siempre avisan antes; los demás tienen ventanas de reacción propias. */
const PATRONES_AVISADOS = new Set(['pesado', 'circular', 'cruzado', 'onda', 'misiles', 'fragmentada', 'minas', 'laser', 'coordinado']);

/** Cambia de estado una sola vez y lo anota para el dibujo, el sonido y las pruebas. La etapa 14 usa el mismo auxiliar con otro prefijo. */
function estado13(b, nombre, eventos, prefijo = 'minijefe') {
  if (b.estado === nombre) return false;
  b.estado = nombre;
  b.estadoT = 0;
  if (eventos) eventos.push(prefijo + ':' + nombre);
  return true;
}

/** Disparo enemigo de la etapa 13: reutiliza los proyectiles de la etapa 6; no crea tipos ni mods nuevos. */
const tiro13 = (j, x, y, ang, vel, tipo) => emitirEnemigo(j, x, y, ang, vel, tipo);

/** Ejecuta el patrón indicado desde el ancla de la nariz o de los componentes vivos. Los patrones simples son los de `armas.js`; los alias
 * (`onda`, `fragmentada`, `energia`, `plasma`, `pesado`, `lateral`, `defensivo`) usan los mismos proyectiles con parámetros de minijefe. */
function patron13(j, b, nombre, vel) {
  const def = b.def14 ?? b.def13;
  const y = b.y + (def.anclas?.nariz?.[1] ?? 12), ang = anguloAl(j, b.x, y), vivos = b.componentes.filter(c => c.hp > 0 && c.visible !== false);
  const o = { x: b.x, y }, emitir = (x, yy, a, v, tipo = 'circular') => tiro13(j, x, yy, a, v, tipo);
  const desde = (c, tipo, angulo = ang) => emitir(b.x + c.dx, b.y + c.dy + 4, angulo, vel, tipo);
  switch (nombre) {
    case 'frontal': PATRONES.frontal(o, { vel }, emitir); break;
    case 'apuntado': PATRONES.apuntado(o, { ang, vel: vel * 1.05 }, emitir); break;
    case 'doble': PATRONES.doble(o, { ang, vel, sep: 4 }, emitir); break;
    case 'abanico': PATRONES.abanico(o, { ang, n: 5, apertura: 0.9, vel }, emitir); break;
    case 'circular': PATRONES.circular(o, { n: 8, giro: b.t * 0.03, vel: vel * 0.75, tipo: 'energia' }, emitir); break;
    case 'cruzado': PATRONES.cruzado(o, { giro: b.t * 0.02, vel: vel * 0.8 }, emitir); break;
    case 'ondas': case 'onda': PATRONES.ondas(o, { ang, vel: vel * 0.6 }, emitir); break;
    case 'fragmentado': case 'fragmentada': PATRONES.fragmentado(o, { ang, vel: vel * 0.7 }, emitir); break;
    case 'minas': PATRONES.minas(o, {}, emitir); break;
    case 'misiles': PATRONES.misiles(o, { ang, vel, n: 2 }, emitir); break;
    case 'laser': PATRONES.laser(o, {}, emitir); break;
    case 'energia': emitir(b.x, y, ang, vel * 0.9, 'energia'); break;
    case 'plasma': PATRONES.abanico(o, { ang, n: 3, apertura: 0.28, vel: vel * 0.95, tipo: 'energia' }, emitir); break;
    case 'pesado': emitir(b.x, y, ang, vel * 0.7, 'pesada'); break;
    case 'coordinado': for (const [i, c] of vivos.slice(0, 5).entries()) desde(c, i % 2 ? 'energia' : 'circular'); break;
    case 'alternado': { const c = vivos[b.ciclo % Math.max(1, vivos.length)]; if (c) desde(c, 'circular'); break; }
    case 'lateral': for (const lado of [-1, 1]) emitir(b.x + lado * b.w / 3, b.y, Math.PI / 2 + lado * 0.45, vel * 0.9, 'circular'); break;
    case 'defensivo': for (let i = 0; i < 6; i++) emitir(b.x, b.y, i * Math.PI / 3 + b.t * 0.04, vel * 0.6, 'circular'); break;
    case 'secuencial': emitir(b.x, y, ang + ((b.ciclo % 4) - 1.5) * 0.2, vel * 1.05, 'rapida'); break;
    case 'rafaga':
      b.rafagaT = 3;
      b.rafagaAng = ang;
      break;
  }
}

/** Avanza la máquina de los diez estados. Solo se llama desde `actualizarMinijefe` para definiciones de la etapa 13. */
function actualizarMinijefe13(j, b, d) {
  const M = b.def13;
  if (b.estado === 'derrota') {
    // El núcleo ya está a 0: la derrota se anuncia antes de la destrucción visual.
    if (++b.estadoT >= 24) estado13(b, 'destruccion', j.eventos);
    return;
  }
  if (b.estado === 'destruccion') {
    b.estadoT++;
    b.y += 0.25;
    if (b.estadoT % 6 === 0) explotar(j, b.x + (j.rng() - 0.5) * b.w, b.y + (j.rng() - 0.5) * b.h, b.estadoT % 18 === 0, null, 'jefe', null, b.estadoT / 90);
    if (b.estadoT >= 90) { explotar(j, b.x, b.y, true, null, 'jefeFinal'); estado13(b, 'recompensa', j.eventos); }
    return;
  }
  if (b.estado === 'recompensa') {
    // Un solo premio por minijefe: el identificador queda marcado aunque la partida siga a otro nivel.
    if (!j.recompensas13.has(b.id)) {
      j.recompensas13.add(b.id);
      const premio = PREMIOS[M.recompensas?.premio] ? M.recompensas.premio : 'P';
      j.premios.push(nuevoPremio(j, b.x, Math.max(30, b.y), premio, 'minijefe'));
    }
    if (++b.estadoT >= 12) estado13(b, 'eliminacion', j.eventos);
    return;
  }
  if (b.estado === 'eliminacion') {
    if (++b.estadoT >= 12) { j.jefe = null; j.jefeDerrotado = true; j.eventos.push('jefeDerrotado'); }
    return;
  }
  if (b.estado === 'esperando') estado13(b, 'entrada', j.eventos);
  if (b.estado === 'entrada') {
    b.y += 0.6 * M.velocidad;
    if (b.y >= 72) estado13(b, 'presentacion', j.eventos);
    return;
  }
  b.estadoT++;
  if (b.estado === 'presentacion') {
    // 45 pasos de cartel: nadie puede recibir un impacto inevitable durante la presentación.
    if (b.estadoT >= 45) estado13(b, 'combate', j.eventos);
    return;
  }
  if (b.estado === 'transicionFase' || b.estado === 'danoCritico') {
    if (b.estadoT >= 30) estado13(b, 'combate', j.eventos);
    return;
  }
  if (b.estado !== 'combate') return;
  b.t++;
  // Movimiento según el patrón del registro; nunca consume `j.rng` (la aleatoriedad visual es independiente).
  if (M.movimiento === 'linea') {
    const recorrido = ANCHO - M.w - 20;
    b.x = 10 + (Math.sin(b.t * 0.004 * M.velocidad) * 0.5 + 0.5) * recorrido;
  } else if (M.movimiento === 'inmersion') {
    b.x = ANCHO / 2 + Math.sin(b.t * 0.005 * M.velocidad) * 72;
    b.y = 72 + (b.t % 180 < 60 ? -12 : 0);
  } else {
    b.x = ANCHO / 2 + Math.sin(b.t * 0.006 * M.velocidad) * (M.movimiento === 'rapido' ? 86 : 66);
  }
  if (M.id === 'm13-fantasma' && b.t % 240 === 120) b.oculto = 50; // ocultación temporal, nunca permanente
  if (b.oculto > 0) b.oculto--;
  if (!vivo(j)) return;
  const fase = M.fases[b.fase] ?? M.fases[0];
  const fraccion = b.hp / b.hpMax;
  const nuevaFase = faseDe(b, M);
  if (nuevaFase > b.fase) { b.fase = nuevaFase; estado13(b, 'transicionFase', j.eventos); return; }
  if (fraccion <= 0.2 && !b.criticoHecho) { b.criticoHecho = true; estado13(b, 'danoCritico', j.eventos); return; }
  if (b.rafagaT > 0) { tiro13(j, b.x, b.y + 12, b.rafagaAng, d.bala * 1.1, 'rapida'); b.rafagaT--; return; }
  const cadencia = Math.max(16, Math.round(fase.cadencia * (b.criticoHecho ? 0.85 : 1)));
  const nombre = fase.patrones[b.ciclo % fase.patrones.length];
  // Cuenta atrás propia: funciona aunque el aviso sea más largo que la cadencia (los patrones grandes avisan siempre).
  if (b.disparoT === undefined || b.disparoT <= 0 || b.disparoT > cadencia) b.disparoT = cadencia;
  if (PATRONES_AVISADOS.has(nombre) && b.disparoT === M.aviso + 1) b.aviso = M.aviso;
  if (b.aviso) b.aviso--;
  if (--b.disparoT <= 0) {
    b.ciclo++;
    patron13(j, b, nombre, d.bala);
    b.disparoT = cadencia;
  }
}

// ---------------------------------------------------------------- etapa 14: jefes principales

/** Eventos de audio del pedido que acompañan a cada cambio de estado (el registro decide cuáles declara). */
const EVENTOS_ESTADO14 = {
  advertencia: 'jefe:advertencia', entrada: 'jefe:entrada', presentacion: 'jefe:presentacion', combate: 'jefe:combate',
  transicionFase: 'jefe:fase', transformacion: 'jefe:transformacion', danoCritico: 'jefe:critico', derrota: 'jefe:derrota',
  destruccion: 'jefe:destruccion', recompensa: 'jefe:recompensa', finalizacionNivel: 'jefe:finalizacion', eliminacion: 'jefe:eliminacion',
};
/** Igual que la etapa 13, pero el evento `jefe14:*` no sustituye a los eventos `jefe:*` de la campaña original. */
function estado14(b, nombre, eventos, def) {
  if (!estado13(b, nombre, eventos, 'jefe14')) return false;
  const ev = EVENTOS_ESTADO14[nombre];
  if (ev && def?.eventos?.includes(ev) && eventos) eventos.push(ev);
  return true;
}

/** Los componentes con `apareceEnFase` entran en juego al cambiar de fase; las dependencias esperan a que caiga su pieza. */
function revelarComponentes14(b, fase) {
  for (const c of b.componentes) {
    c.visible = fase >= (c.apareceEnFase ?? 0) && (c.dependencias ?? []).every(id => b.componentes.find(o => o.id === id)?.hp <= 0);
  }
}

/** Movimiento de los cuatro encuentros: mismo reloj que la etapa 13, sin consumir el generador de la partida. */
function moverJefe14(b, def, tipo) {
  if (tipo === 'linea' || tipo === 'tierra') {
    const recorrido = ANCHO - def.w - 20;
    b.x = 10 + (Math.sin(b.t * 0.004 * def.velocidad) * 0.5 + 0.5) * recorrido;
  } else if (tipo === 'inmersion' || tipo === 'mar') {
    b.x = ANCHO / 2 + Math.sin(b.t * 0.005 * def.velocidad) * 72;
    b.y = 72 + (b.t % 220 < 70 ? -10 : 0);
  } else if (tipo === 'mecanico') {
    b.x = ANCHO / 2 + Math.sin(b.t * 0.005 * def.velocidad) * 74;
    b.y = 72 + Math.sin(b.t * 0.012) * 4;
  } else {
    b.x = ANCHO / 2 + Math.sin(b.t * 0.006 * def.velocidad) * (tipo === 'rapido' ? 86 : 62);
  }
}

/**
 * Escudo con ventana avisada: solo rige en las fases declaradas, se abre y se cierra con un reloj propio y se rompe a golpes.
 * Nunca impide avanzar el encuentro: si se destruye el generador, se apaga y el núcleo queda expuesto.
 */
function actualizarEscudo14(j, b, def) {
  const S = def.escudo, e = b.escudo;
  if (!e) return;
  if (!S || b.fase < S.desdeFase || b.fase > S.hastaFase || b.componentes.find(c => c.id === S.generador)?.hp <= 0) {
    if (e.activo) { e.activo = false; j.eventos.push('jefe:escudo:baja'); }
    e.t = 0;
    return;
  }
  if (e.activo) {
    if (--e.restante <= 0) { e.activo = false; e.t = 0; j.eventos.push('jefe:escudo:baja'); }
    return;
  }
  e.t++;
  if (e.t === S.periodo - 30) j.eventos.push('jefe:escudo:aviso');
  if (e.t >= S.periodo) {
    e.activo = true;
    e.restante = S.ventana;
    e.hp = S.capacidad;
    e.t = 0;
    j.eventos.push('jefe:escudo:activo');
    if (def.sonidos?.includes('jefe:escudo')) j.eventos.push('jefe:escudo');
  }
}

/** Pasos de cada estado terminal; todos acotados para que ningún fallo deje el nivel sin salida. */
const PLAZO14 = { derrota: 24, recompensa: 12, finalizacionNivel: 32, eliminacion: 12, presentacion: 48, preparacion: 24, transicionFase: 34, danoCritico: 30 };

/** Avanza la máquina de los catorce estados. Solo se llama desde `actualizarJefe` para definiciones de la etapa 14. */
function actualizarJefe14(j, b, d) {
  const def = b.def14;
  if (b.estado === 'derrota') {
    if (++b.estadoT >= PLAZO14.derrota) estado14(b, 'destruccion', j.eventos, def);
    return;
  }
  if (b.estado === 'destruccion') {
    const S = def.destruccion, total = S.pasos.length * S.duracion;
    b.estadoT++;
    b.muriendo = b.estadoT;
    b.y += 0.25;
    const pasoActual = Math.floor(b.estadoT / S.duracion);
    if (pasoActual !== b.destruccionPaso && pasoActual < S.pasos.length) {
      b.destruccionPaso = pasoActual;
      j.eventos.push('jefe:destruccion:' + S.pasos[pasoActual]);
      explotar(j, b.x + (j.rng() - 0.5) * b.w, b.y + (j.rng() - 0.5) * b.h, pasoActual % 3 === 2, null, 'jefe', null, pasoActual / S.pasos.length);
    }
    if (b.estadoT % 6 === 0) explotar(j, b.x + (j.rng() - 0.5) * b.w, b.y + (j.rng() - 0.5) * b.h, false, null, 'jefe', null, b.estadoT / total);
    if (b.estadoT >= total) {
      explotar(j, b.x, b.y, true, null, 'jefeFinal');
      estado14(b, 'recompensa', j.eventos, def);
    }
    return;
  }
  if (b.estado === 'recompensa') {
    if (!j.recompensas14.has(b.id)) {
      j.recompensas14.add(b.id);
      const premio = PREMIOS[def.recompensas?.premio] ? def.recompensas.premio : 'V';
      j.premios.push(nuevoPremio(j, b.x, Math.max(30, b.y), premio, 'jefe'));
    }
    if (++b.estadoT >= PLAZO14.recompensa) estado14(b, 'finalizacionNivel', j.eventos, def);
    return;
  }
  if (b.estado === 'finalizacionNivel') {
    if (b.estadoT === 1) j.eventos.push('jefe:finalizacion:' + b.id);
    if (++b.estadoT >= PLAZO14.finalizacionNivel) estado14(b, 'eliminacion', j.eventos, def);
    return;
  }
  if (b.estado === 'eliminacion') {
    if (++b.estadoT >= PLAZO14.eliminacion) {
      j.jefe = null;
      j.jefeDerrotado = true;
      j.eventos.push('jefeDerrotado');
      if (b.id === 'b04-omega' && def.recompensas.desbloqueo) j.eventos.push(def.recompensas.desbloqueo);
    }
    return;
  }
  if (b.estado === 'esperando') {
    // Aviso previo discreto: el jugador ve de dónde va a entrar antes de que aparezca la caja de choque.
    j.avisos.push({ x: ANCHO / 2, y: 8, lado: 0, t: def.aviso, tipo: def.id });
    estado14(b, 'advertencia', j.eventos, def);
    return;
  }
  if (b.estado === 'advertencia') {
    if (++b.estadoT >= def.aviso) estado14(b, 'entrada', j.eventos, def);
    return;
  }
  if (b.estado === 'entrada') {
    b.y += 0.8 * def.velocidad;
    if (b.y >= 72) estado14(b, 'presentacion', j.eventos, def);
    return;
  }
  b.estadoT++;
  if (b.estado === 'presentacion') {
    if (b.estadoT >= PLAZO14.presentacion) estado14(b, 'preparacion', j.eventos, def);
    return;
  }
  if (b.estado === 'preparacion') {
    if (b.estadoT >= PLAZO14.preparacion) estado14(b, 'combate', j.eventos, def);
    return;
  }
  if (b.estado === 'transicionFase') {
    if (b.estadoT >= PLAZO14.transicionFase) {
      // Una transformación por fase: se marca con el índice para no repetirla al volver a pasar por ella.
      if (def.transformaciones[b.fase] && b.transformado <= b.fase) estado14(b, 'transformacion', j.eventos, def);
      else estado14(b, 'combate', j.eventos, def);
    }
    return;
  }
  if (b.estado === 'danoCritico') {
    if (b.estadoT >= PLAZO14.danoCritico) estado14(b, 'combate', j.eventos, def);
    return;
  }
  if (b.estado === 'transformacion') {
    if (b.estadoT === 1) {
      const T = def.transformaciones[b.fase];
      // `transformado` guarda la fase en que cambió de forma: sus patrones extra rigen mientras dure la transformación.
      b.transformado = b.fase;
      b.w = T.w; b.h = T.h;
      b.transformacionT = T.duracion;
      j.eventos.push('jefe:transformacion:' + b.id);
      if (def.sonidos?.includes('jefe:transformacion')) j.eventos.push('jefe:transformacion');
    }
    if (b.estadoT >= (def.transformaciones[b.fase]?.duracion ?? 50)) estado14(b, 'combate', j.eventos, def);
    return;
  }
  if (b.estado !== 'combate') return;
  b.t++;
  const fase = def.fases[b.fase] ?? def.fases[0];
  moverJefe14(b, def, fase.movimiento);
  actualizarEscudo14(j, b, def);
  if (!vivo(j)) return;
  const nuevaFase = fase14De(b, def);
  if (nuevaFase > b.fase) {
    b.fase = nuevaFase;
    revelarComponentes14(b, nuevaFase);
    estado14(b, 'transicionFase', j.eventos, def);
    return;
  }
  if (b.hp / b.hpMax <= 0.18 && !b.criticoHecho) {
    b.criticoHecho = true;
    estado14(b, 'danoCritico', j.eventos, def);
    return;
  }
  if (b.rafagaT > 0) { tiro13(j, b.x, b.y + 12, b.rafagaAng, d.bala * 1.1, 'rapida'); b.rafagaT--; return; }
  const cadencia = Math.max(16, Math.round(fase.cadencia * (b.criticoHecho ? 0.85 : 1)));
  // La forma transformada agrega sus patrones solo durante la ventana declarada; después conserva el tamaño, no el ataque extra.
  if (b.transformacionT > 0) b.transformacionT--;
  const T = b.transformacionT > 0 ? def.transformaciones[b.transformado] : null;
  const patrones = T ? [...fase.patrones, ...T.patrones] : fase.patrones;
  const nombre = patrones[b.ciclo % patrones.length];
  if (b.disparoT === undefined || b.disparoT <= 0 || b.disparoT > cadencia) b.disparoT = cadencia;
  if (PATRONES_AVISADOS.has(nombre) && b.disparoT === def.aviso + 1) b.aviso = def.aviso;
  if (b.aviso) b.aviso--;
  if (--b.disparoT <= 0) {
    b.ciclo++;
    patron13(j, b, nombre, d.bala);
    b.disparoT = cadencia;
  }
}

/** Daño recibido por uno de los cuatro jefes: escudo, piezas con blindaje, puntos débiles y núcleo, en ese orden. */
export function golpearJefe14(j, caja, dano = 1) {
  const b = j.jefe;
  if (!b || b.muriendo || b.y <= 0 || !choca(caja, b)) return false;
  if (['esperando', 'advertencia', 'entrada', 'presentacion', 'preparacion'].includes(b.estado)) return false;
  const def = b.def14;
  if (b.escudo?.activo && b.escudo.hp > 0) {
    b.escudo.hp = Math.max(0, b.escudo.hp - dano * (caja.dano ?? 1));
    b.flash = 2;
    j.eventos.push('jefe:escudo:impacto');
    if (b.escudo.hp === 0) {
      b.escudo.activo = false; b.escudo.t = 0; b.escudo.rotos++;
      j.eventos.push('jefe:escudo:roto');
    }
    return true;
  }
  for (const c of b.componentes) {
    if (!c.visible || c.hp <= 0 || !choca(caja, { x: b.x + c.dx, y: b.y + c.dy, w: c.w, h: c.h })) continue;
    let restante = dano * (caja.dano ?? 1);
    if (c.blindaje > 0) {
      const absorbido = Math.min(c.blindaje, restante);
      c.blindaje -= absorbido;
      restante -= absorbido;
      if (c.blindaje === 0) j.eventos.push('jefe:blindaje:' + c.id);
    }
    if (restante > 0) { c.flash = 3; c.hp = Math.max(0, c.hp - restante); }
    if (c.hp === 0) {
      c.estado = 'destruido';
      sumar(j, c.puntos);
      explotar(j, b.x + c.dx, b.y + c.dy, true, null, 'componente');
      j.eventos.push('jefe:componente', 'jefe:componente:' + c.id);
      if (def.escudo?.generador === c.id && b.escudo) { b.escudo.activo = false; b.escudo.t = 0; j.eventos.push('jefe:escudo:baja'); }
    }
    b.hp = vidaTotal(b);
    return true;
  }
  let multiplicador = 1, idDebil = null;
  for (const p of def.puntosDebiles ?? []) {
    if (b.fase < p.desdeFase || b.fase > p.hastaFase) continue;
    if (p.componente && b.componentes.find(c => c.id === p.componente)?.hp <= 0) continue;
    if (choca(caja, { x: b.x + p.dx, y: b.y + p.dy, w: p.w, h: p.h })) { multiplicador = p.multiplicador; idDebil = p.id; break; }
  }
  b.hpNucleo = Math.max(0, b.hpNucleo - dano * (caja.dano ?? 1) * multiplicador);
  b.hp = vidaTotal(b);
  b.flash = 3;
  if (idDebil) { j.eventos.push('jefe:debil', 'jefe:debil:' + idDebil); }
  if (b.hpNucleo === 0 && b.estado !== 'derrota') {
    estado14(b, 'derrota', j.eventos, def);
    b.muriendo = 1; // bloquea nuevos impactos; la secuencia la lleva actualizarJefe14
    b.hp = 0;
    sumar(j, def.puntos);
    vaciar(j, j.balasEnemigas);
    registrarJefe15(j, b, def.id);
  }
  return true;
}

/** Un disparo del jugador contra el jefe o minijefe: primero los componentes vivos que toca, si no el núcleo. Exportada para el laboratorio. */
export function golpearJefe(j, caja, dano = 1) {
  if (j.jefe?.def14) return golpearJefe14(j, caja, dano);
  const b = j.jefe;
  if (!b || b.muriendo || b.y <= 0 || !choca(caja, b)) return false;
  for (const c of b.componentes ?? []) {
    if (c.hp > 0 && choca(caja, { x: b.x + c.dx, y: b.y + c.dy, w: c.w, h: c.h })) {
      c.flash = 3;
      c.hp -= dano;
      if (c.hp <= 0) {
        c.estado = 'destruido';
        sumar(j, c.puntos);
        explotar(j, b.x + c.dx, b.y + c.dy, true, null, 'componente');
        j.eventos.push('componente');
        if (b.def13) j.eventos.push('minijefe:componente:' + c.id);
      }
      b.hp = vidaTotal(b);
      return true;
    }
  }
  b.flash = 3;
  if (b.componentes) { b.hpNucleo -= dano; b.hp = vidaTotal(b); } else b.hp -= dano;
  if ((b.componentes ? b.hpNucleo : b.hp) <= 0) {
    if (b.def13) {
      // Etapa 13: la derrota inicia la secuencia de estados; la destrucción y el premio se resuelven aparte del daño.
      if (b.estado !== 'derrota') {
        estado13(b, 'derrota', j.eventos);
        b.muriendo = 1; // evita nuevos impactos; la secuencia de etapa 13 se maneja en actualizarMinijefe13
        b.hp = 0;
        sumar(j, b.def13.puntos);
        vaciar(j, j.balasEnemigas);
      }
    } else {
      b.muriendo = 1;
      sumar(j, b.clase === 'minijefe' ? MINIJEFES[b.id].puntos : JEFES[b.variante].puntos);
      vaciar(j, j.balasEnemigas);
      j.eventos.push('jefeDerrotado');
      registrarJefe15(j, b);
    }
  }
  return true;
}

export function aparecerJefe(j) {
  const v = j.mapa.jefe;
  // Etapa 14: la opción sustituye el encuentro final sin tocar el mapa ni la rutina original (que sigue disponible si se apaga).
  const id14 = j.jefes14 ? jefe14De(j.nivel) : null;
  const D = id14 ? JEFES14[id14] : null;
  if (!D) {
    j.jefe = { tipo: 'jefe', clase: 'jefe', variante: v, x: ANCHO / 2, y: -50, px: ANCHO / 2, py: -50, w: 70, h: 38, hp: JEFES[v].hp, hpMax: JEFES[v].hp, t: 0, flash: 0, muriendo: 0, angulo: 0 };
  } else {
    const componentes = D.componentes.map(c => ({
      ...c, hpMax: c.hp, caja: { w: c.w, h: c.h }, blindaje: c.blindaje ?? 0, estado: 'intacto',
      visible: (c.apareceEnFase ?? 0) === 0, dependencias: [...(c.dependencias ?? [])], animacion: 'combate',
    }));
    j.jefe = {
      tipo: 'jefe', clase: 'jefe', variante: v, id: D.id, nombre: D.nombre, def14: D,
      x: ANCHO / 2, y: -50, px: ANCHO / 2, py: -50, w: D.w, h: D.h,
      hpNucleo: D.hp, hp: D.hp + componentes.reduce((a, c) => a + c.hp, 0),
      hpMax: D.hp + componentes.reduce((a, c) => a + c.hp, 0),
      t: 0, flash: 0, muriendo: 0, angulo: 0, aviso: 0, disparoT: 0, rafagaT: 0, rafagaAng: 0,
      estado: 'esperando', estadoT: 0, fase: 0, ciclo: 0, criticoHecho: false, transformado: 0, transformacionT: 0, destruccionPaso: -1,
      escudo: { activo: false, t: 0, restante: 0, hp: D.escudo?.capacidad ?? 0, hpMax: D.escudo?.capacidad ?? 0, rotos: 0 },
      componentes,
    };
  }
  j.jefeAparecio = true;
  j.eventos.push('jefe');
  if (D) j.eventos.push('jefe14');
}

export function actualizarJefe(j) {
  const b = j.jefe, v = b.variante, d = j.dif;
  if (b.flash) b.flash--;
  for (const c of b.componentes ?? []) if (c.flash) c.flash--;
  // Etapas 13 y 14: la máquina de estados propia sustituye la cuenta de destrucción de la campaña (incluida la fase final).
  if (b.def14) { actualizarJefe14(j, b, d); return; }
  if (b.def13) { actualizarMinijefe13(j, b, d); return; }
  if (b.muriendo) {
    b.muriendo++;
    b.y += 0.25;
    if (b.muriendo % 6 === 0) explotar(j, b.x + (j.rng() - 0.5) * b.w, b.y + (j.rng() - 0.5) * b.h, b.muriendo % 18 === 0, null, 'jefe', null, b.muriendo / 130);
    if (b.muriendo > 130) {
      explotar(j, b.x, b.y, true, null, 'jefeFinal');
      j.premios.push(nuevoPremio(j, b.x, Math.max(30, b.y), tipoDe(j, b.clase === 'minijefe' ? 'minijefe' : 'jefe'), 'jefe'));
      j.jefe = null;
      j.jefeDerrotado = true;
    }
    return;
  }
  if (b.clase === 'minijefe') { actualizarMinijefe(j); return; }
  b.t++;
  if (b.y < 64) { b.y += 0.6; return; }
  b.x = ANCHO / 2 + Math.sin(b.t * 0.008 * (1 + v * 0.15)) * 62;
  const furia = b.hp < b.hpMax / 2;
  const motores = [[-24, 8], [24, 8]];
  const vel = d.bala * (furia ? 1.15 : 1);
  if (!vivo(j)) return;
  // Abanico hacia el jugador desde la nariz.
  if (b.t % (furia ? 42 : 56) === 0) abanico(j, b.x, b.y + 18, anguloAl(j, b.x, b.y + 18), 3 + v * 2, 0.9, vel, 'pesada');
  // Ráfagas apuntadas desde los motores.
  if (b.t % 90 < 24 && b.t % 8 === 0) for (const [dx, dy] of motores) bala(j, b.x + dx, b.y + dy, anguloAl(j, b.x + dx, b.y + dy), vel * 1.1);
  // Con la mitad de la vida: anillos.
  if (furia && b.t % 150 === 75) for (let i = 0; i < 10 + v * 2; i++) bala(j, b.x, b.y, (i / (10 + v * 2)) * Math.PI * 2 + b.t, vel * 0.8, 'energia');
  // Jefes 3 y 4: espiral.
  if (v >= 3 && b.t % 360 > 240 && b.t % 6 === 0) { b.angulo += 0.5; for (let i = 0; i < (v === 4 ? 3 : 2); i++) bala(j, b.x, b.y + 6, b.angulo + i * (Math.PI * 2 / (v === 4 ? 3 : 2)), vel * 0.85, 'energia'); }
  // Desde el segundo jefe, de vez en cuando entra una escuadrilla de escolta.
  if (v >= 2 && b.t % 420 === 210) lanzarEvento(j, { tipo: 'escuadra', clase: 'caza', ruta: 'picada', n: 3 + v, x: 30 + j.rng() * (ANCHO - 60), lado: j.rng() < 0.5 ? -1 : 1, sep: 12 });
}