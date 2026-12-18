// LH Piloto: registro central de las seis aeronaves (etapa 15), sus armas y sus habilidades especiales.
// Solo datos y funciones puras: el bucle principal no cambia para añadir un avión. Los tiempos están en pasos de simulación (1/60 s).
// LH-01 Classic conserva los valores reales de la versión 1.0; los demás se equilibran con esos mismos números, no con escalas 1-10.

const boca = (dx, ang = 0, dy = -8) => ({ dx, dy, ang });

/** Habilidades: `duracion` y `recarga` en pasos; `cargas: 0` = recarga por tiempo, sin cargas limitadas. */
export const HABILIDADES = {
  descarga: {
    id: 'descarga', nombre: 'Descarga eléctrica', avion: 'lh-thunder', duracion: 150, recarga: 1500, cargas: 0,
    dano: 2, radio: 64, limiteJefe: 2, sonido: 'avion:descarga', animacion: 'habilidad',
    descripcion: 'Onda de alcance corto que daña a los enemigos cercanos; nunca destruye a un jefe de golpe.',
    cancelacion: ['muerte'], compatible: ['premios'], modificadores: { dano: 2, radio: 64 },
  },
  camuflaje: {
    id: 'camuflaje', nombre: 'Camuflaje', avion: 'lh-ghost', duracion: 240, recarga: 1800, cargas: 0,
    sonido: 'avion:camuflaje', animacion: 'habilidad',
    descripcion: 'Los ataques apuntados dejan de adquirir al jugador; las balas ya lanzadas conservan sus colisiones.',
    cancelacion: ['muerte'], compatible: ['rizo', 'premios'], modificadores: { adquisicion: 0 },
  },
  aceleracion: {
    id: 'aceleracion', nombre: 'Aceleración extrema', avion: 'lh-viper', duracion: 300, recarga: 1500, cargas: 0,
    sonido: 'avion:aceleracion', animacion: 'habilidad',
    descripcion: 'Aumenta la velocidad y la cadencia sin cambiar la hitbox ni los límites del escenario.',
    cancelacion: ['muerte'], compatible: ['hipervelocidad', 'premios'], modificadores: { velocidad: 1.45, cadencia: 1.6 },
  },
  renacimiento: {
    id: 'renacimiento', nombre: 'Escudo de renacimiento', avion: 'lh-phoenix', duracion: 480, recarga: 2400, cargas: 0,
    sonido: 'avion:escudo:activar', animacion: 'habilidad',
    descripcion: 'Absorbe un impacto sin dar vidas extra; durante un rizo no se gasta.',
    cancelacion: ['muerte', 'impacto'], compatible: ['rizo', 'escudo', 'premios'], modificadores: { impactos: 1 },
  },
  plasma: {
    id: 'plasma', nombre: 'Cañón de plasma', avion: 'lh-omega', duracion: 240, recarga: 2700, cargas: 0,
    danoJefe: 2, sonido: 'avion:plasma', animacion: 'habilidad',
    descripcion: 'Triple cañón energético temporal con daño limitado contra jefes.',
    cancelacion: ['muerte'], compatible: ['premios'], modificadores: { danoJefe: 2 },
  },
};

/**
 * Registro de aeronaves. `vel` (px/paso), `acel` (px/paso² de inercia visual de la animación), `manejo` (grados de giro visual),
 * `cadenciaFactor` (>1 dispara más rápido), `danoFactor` (multiplicador real del proyectil), `defensa` (solo se expresa mediante la habilidad).
 * `desbloqueo` es una condición evaluada por `desbloqueos.js`; la de Classic es siempre verdadera.
 */
export const AVIONES15 = {
  'lh-classic': {
    id: 'lh-classic', color: '#f2c400', nombre: 'LH-01 Classic', sprite: 'lh-classic', celda: 64, ancla: [32, 32],
    descripcion: 'El avión amarillo y negro original: equilibrado, con hélice, escoltas y rizo clásico.',
    tamano: { w: 18, h: 22 }, hitbox: { w: 8, h: 8 }, vel: 1.7, acel: 0, manejo: 14,
    cadenciaFactor: 1, danoFactor: 1, potencia: 4, ataque: 7, defensa: 1,
    armaPrincipal: 'simple', armaSecundaria: null, habilidad: null, recarga: 0,
    motores: 'helice', sonidos: ['disparo', 'rizo'], efectos: ['estela-clasica'], estado: 'habilitado',
    desbloqueo: { tipo: 'inicio' },
  },
  'lh-thunder': {
    id: 'lh-thunder', color: '#2e8fe6', nombre: 'LH-02 Thunder', sprite: 'lh-thunder', celda: 64, ancla: [32, 32],
    descripcion: 'Caza bimotor azul eléctrico y plateado: más fuego, menos velocidad, motores independientes.',
    tamano: { w: 22, h: 24 }, hitbox: { w: 10, h: 9 }, vel: 1.52, acel: 0.08, manejo: 11,
    cadenciaFactor: 0.92, danoFactor: 1.1, potencia: 4, ataque: 9, defensa: 1,
    armaPrincipal: 'doble', armaSecundaria: 'canon', habilidad: HABILIDADES.descarga, recarga: 1500,
    motores: 'turbinas', sonidos: ['disparo', 'canon', 'avion:descarga', 'avion:recarga'], efectos: ['electricidad', 'estela-doble'], estado: 'habilitado',
    desbloqueo: { tipo: 'jefe', id: 'b01-poseidon', nivel: 5 },
  },
  'lh-ghost': {
    id: 'lh-ghost', color: '#8a5bd6', nombre: 'LH-03 Ghost', sprite: 'lh-ghost', celda: 64, ancla: [32, 32],
    descripcion: 'Aeronave furtiva negra y violeta: muy rápida y maniobrera, pero de disparo ligero.',
    tamano: { w: 20, h: 23 }, hitbox: { w: 8, h: 9 }, vel: 2.02, acel: 0.12, manejo: 18,
    cadenciaFactor: 0.78, danoFactor: 0.8, potencia: 4, ataque: 6, defensa: 1,
    armaPrincipal: 'simple', armaSecundaria: 'pulsos', habilidad: HABILIDADES.camuflaje, recarga: 1800,
    motores: 'energia', sonidos: ['disparo', 'avion:camuflaje', 'avion:recarga'], efectos: ['camuflaje', 'estela-fantasma'], estado: 'habilitado',
    desbloqueo: { tipo: 'jefe', id: 'b02-coloso', nivel: 10 },
  },
  'lh-viper': {
    id: 'lh-viper', color: '#29c97d', nombre: 'LH-04 Viper', sprite: 'lh-viper', celda: 64, ancla: [32, 32],
    descripcion: 'Interceptor verde esmeralda y negro: cadencia alta y aceleración extrema.',
    tamano: { w: 19, h: 25 }, hitbox: { w: 8, h: 9 }, vel: 1.92, acel: 0.14, manejo: 17,
    cadenciaFactor: 1.35, danoFactor: 0.85, potencia: 4, ataque: 8, defensa: 1,
    armaPrincipal: 'simple', armaSecundaria: null, habilidad: HABILIDADES.aceleracion, recarga: 1500,
    motores: 'turbinas', sonidos: ['disparo', 'avion:aceleracion', 'avion:recarga'], efectos: ['estela-viper'], estado: 'habilitado',
    desbloqueo: { tipo: 'jefe', id: 'b03-anubis', nivel: 15 },
  },
  'lh-phoenix': {
    id: 'lh-phoenix', color: '#f07a26', nombre: 'LH-05 Phoenix', sprite: 'lh-phoenix', celda: 64, ancla: [32, 32],
    descripcion: 'Experimental rojo, naranja y dorado: armamento energético y escudo de renacimiento.',
    tamano: { w: 23, h: 24 }, hitbox: { w: 10, h: 9 }, vel: 1.7, acel: 0.06, manejo: 13,
    cadenciaFactor: 0.88, danoFactor: 1.15, potencia: 4, ataque: 8, defensa: 2,
    armaPrincipal: 'plasma', armaSecundaria: null, habilidad: HABILIDADES.renacimiento, recarga: 2400,
    motores: 'energia', sonidos: ['plasma', 'avion:escudo', 'avion:recarga'], efectos: ['fuego', 'escudo-renacimiento'], estado: 'habilitado',
    desbloqueo: { tipo: 'jefe', id: 'b04-omega', nivel: 20 },
  },
  'lh-omega': {
    id: 'lh-omega', color: '#e5b83f', nombre: 'LH-06 Omega', sprite: 'lh-omega', celda: 64, ancla: [32, 32],
    descripcion: 'Avanzado negro y dorado con iluminación roja: armamento múltiple y cañón de plasma.',
    tamano: { w: 24, h: 25 }, hitbox: { w: 10, h: 10 }, vel: 1.84, acel: 0.1, manejo: 16,
    cadenciaFactor: 0.95, danoFactor: 1.2, potencia: 4, ataque: 10, defensa: 1,
    armaPrincipal: 'plasma', armaSecundaria: 'misiles', habilidad: HABILIDADES.plasma, recarga: 2700,
    motores: 'experimentales', sonidos: ['plasma', 'misil', 'avion:plasma', 'avion:recarga'], efectos: ['plasma', 'estela-omega'], estado: 'habilitado',
    desbloqueo: { tipo: 'campaña', sinContinuaciones: true, sinAsistencias: true },
  },
};

export const IDS_AVIONES = Object.keys(AVIONES15);
export const avionDe = id => AVIONES15[id] ?? AVIONES15['lh-classic'];

/**
 * Tablas de potencia por avión. Los grupos del nivel 1 son el arma principal y los siguientes llevan contador propio.
 * Classic NO tiene entrada propia: sigue usando exactamente `POTENCIAS.original` de armas.js.
 */
export const POTENCIAS_AVION = {
  'lh-thunder': [
    [{ arma: 'doble' }],
    [{ arma: 'doble', bocas: [boca(-5), boca(0), boca(5)] }],
    [{ arma: 'doble', bocas: [boca(-5), boca(0), boca(5)] }, { arma: 'canon', cadencia: 30 }],
    [{ arma: 'doble', bocas: [boca(-6), boca(-2), boca(2), boca(6)] }, { arma: 'canon', cadencia: 26 }],
  ],
  'lh-ghost': [
    [{ arma: 'simple' }],
    [{ arma: 'doble' }],
    [{ arma: 'doble', bocas: [boca(-4), boca(0), boca(4)] }],
    [{ arma: 'pulsos', bocas: [boca(-4, -0.1), boca(0), boca(4, 0.1)] }],
  ],
  'lh-viper': [
    [{ arma: 'simple' }],
    [{ arma: 'doble' }],
    [{ arma: 'doble', bocas: [boca(-4), boca(0), boca(4)] }],
    [{ arma: 'doble', bocas: [boca(-5), boca(-2), boca(2), boca(5)] }],
  ],
  'lh-phoenix': [
    [{ arma: 'plasma', bocas: [boca(0)] }],
    [{ arma: 'plasma', bocas: [boca(-3), boca(3)] }],
    [{ arma: 'plasma', bocas: [boca(-4), boca(0), boca(4)] }],
    [{ arma: 'plasma', bocas: [boca(-5, -0.1), boca(0), boca(5, 0.1)] }, { arma: 'misiles', cadencia: 40 }],
  ],
  'lh-omega': [
    [{ arma: 'plasma', bocas: [boca(-3), boca(3)] }],
    [{ arma: 'plasma', bocas: [boca(-4), boca(0), boca(4)] }],
    [{ arma: 'plasma', bocas: [boca(-5, -0.1), boca(0), boca(5, 0.1)] }, { arma: 'misiles', cadencia: 44 }],
    [{ arma: 'plasma', bocas: [boca(-6, -0.16), boca(-2), boca(2), boca(6, 0.16)] }, { arma: 'misiles', cadencia: 36 }],
  ],
};

/** Estado temporal de una habilidad. Las cargas (0 = por tiempo) y la recarga solo avanzan durante la simulación. */
export function crearEstadoHabilidad(defAvion) {
  const H = defAvion?.habilidad;
  return H ? { id: H.id, activa: 0, recarga: 0, cargas: H.cargas ?? 0, usos: 0 } : null;
}

/**
 * Avanza los contadores y, si se pidió activación y está disponible, inicia la habilidad.
 * Devuelve 'activada' cuando empieza (para sonar y dibujar), `null` en cualquier otro caso. No conoce el DOM.
 */
export function pasoHabilidad(estado, defAvion, activar = false) {
  if (!estado || !defAvion?.habilidad) return null;
  if (estado.activa > 0) estado.activa--;
  if (estado.recarga > 0) estado.recarga--;
  const H = defAvion.habilidad;
  if (!activar || estado.activa || estado.recarga) return null;
  if (H.cargas && estado.cargas <= 0) return null;
  estado.activa = H.duracion;
  estado.recarga = H.recarga;
  if (H.cargas) estado.cargas--;
  estado.usos++;
  return 'activada';
}

/** ¿Está la habilidad lista para activarse? (para el HUD y las pruebas). */
export const habilidadLista = (estado, defAvion) => !!estado && !!defAvion?.habilidad && !estado.activa && !estado.recarga && (!defAvion.habilidad.cargas || estado.cargas > 0);

/** Información compacta que consume el HUD; Classic devuelve null para no cambiar su pantalla. */
export function hudDe(j) {
  const def = j.avion15, H = def?.habilidad, S = j.hab;
  if (!H || !S) return null;
  return {
    id: def.id, nombre: def.nombre, habilidad: H.nombre,
    activa: S.activa, recarga: S.recarga, duracion: H.duracion, recargaTotal: H.recarga,
    lista: habilidadLista(S, def), escudo: j.jugador?.escudoHab ?? 0, camuflaje: j.jugador?.camuflaje ?? 0,
  };
}
