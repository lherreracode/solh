// escenarios: parte de escenarios.js (ver ese archivo). Comparte funciones con él por import/export.
import { C, NOMBRES, generarNivel } from './niveles.js';
import { CELDA } from './constantes.js';
import { CAPAS, CAPAS_DESIERTO, CAPAS_NOCHE } from './escenariosClima.js';

const ZONAS = [
  [{ desde: 0, hasta: 700, nombre: 'Inicio tranquilo' }, { hasta: 1500, nombre: 'Mar abierto' }, { hasta: 2400, nombre: 'Zona de navegación' }, { hasta: 3200, nombre: 'Sector de combate intenso' }, { hasta: 4200, nombre: 'Transición hacia el archipiélago' }],
  [{ desde: 0, hasta: 600, nombre: 'Canal de entrada' }, { hasta: 1600, nombre: 'Islas pequeñas' }, { hasta: 2600, nombre: 'Canales entre islas' }, { hasta: 3400, nombre: 'Archipiélago denso' }, { hasta: 4200, nombre: 'Transición hacia el arrecife' }],
  [{ desde: 0, hasta: 700, nombre: 'Aguas turquesas' }, { hasta: 1600, nombre: 'Bancos de arena' }, { hasta: 2500, nombre: 'Arrecife coralino' }, { hasta: 3300, nombre: 'Restos sumergidos' }, { hasta: 4200, nombre: 'Transición hacia la bahía' }],
  [{ desde: 0, hasta: 700, nombre: 'Canal de acceso' }, { hasta: 1600, nombre: 'Muelles y depósitos' }, { hasta: 2500, nombre: 'Grúas y plataformas' }, { hasta: 3300, nombre: 'Rompeolas' }, { hasta: 4200, nombre: 'Transición hacia la fortaleza' }],
  [{ desde: 0, hasta: 700, nombre: 'Aproximación' }, { hasta: 1600, nombre: 'Canales artificiales' }, { hasta: 2500, nombre: 'Plataformas y puentes' }, { hasta: 3300, nombre: 'Islas fortificadas' }, { hasta: 4200, nombre: 'Área final de enfrentamiento' }],
];
const ZONAS_JUNGLA = [
  [{ desde: 0, hasta: 650, nombre: 'Costa de llegada' }, { hasta: 1500, nombre: 'Playas y palmeras' }, { hasta: 2400, nombre: 'Desembocadura' }, { hasta: 3300, nombre: 'Sendero costero' }, { hasta: 4200, nombre: 'Transición hacia la selva' }],
  [{ desde: 0, hasta: 650, nombre: 'Borde del bosque' }, { hasta: 1500, nombre: 'Copas altas' }, { hasta: 2400, nombre: 'Claros y ruinas' }, { hasta: 3300, nombre: 'Vegetación densa' }, { hasta: 4200, nombre: 'Transición hacia el río' }],
  [{ desde: 0, hasta: 650, nombre: 'Cauce principal' }, { hasta: 1500, nombre: 'Afluentes' }, { hasta: 2400, nombre: 'Cascadas' }, { hasta: 3300, nombre: 'Islas y puentes' }, { hasta: 4200, nombre: 'Transición hacia el manglar' }],
  [{ desde: 0, hasta: 650, nombre: 'Canales de marea' }, { hasta: 1500, nombre: 'Raíces y barro' }, { hasta: 2400, nombre: 'Islas de manglar' }, { hasta: 3300, nombre: 'Pasarelas' }, { hasta: 4200, nombre: 'Transición hacia la base' }],
  [{ desde: 0, hasta: 650, nombre: 'Aproximación camuflada' }, { hasta: 1500, nombre: 'Accesos y caminos' }, { hasta: 2400, nombre: 'Perímetro' }, { hasta: 3300, nombre: 'Hangares y plataformas' }, { hasta: 4200, nombre: 'Área final de enfrentamiento' }],
];

const ZONAS_DESIERTO = [
  [{ desde: 0, hasta: 650, nombre: 'Entrada al desierto' }, { hasta: 1500, nombre: 'Grandes extensiones de arena' }, { hasta: 2400, nombre: 'Formaciones rocosas' }, { hasta: 3300, nombre: 'Caminos y puestos militares' }, { hasta: 4200, nombre: 'Transición hacia el oasis' }],
  [{ desde: 0, hasta: 650, nombre: 'Dunas circundantes' }, { hasta: 1500, nombre: 'Palmeras y vegetación' }, { hasta: 2400, nombre: 'Lagunas y pozos' }, { hasta: 3300, nombre: 'Pueblo, adobe y ruinas' }, { hasta: 4200, nombre: 'Transición hacia los cañones' }],
  [{ desde: 0, hasta: 650, nombre: 'Borde del cañón' }, { hasta: 1500, nombre: 'Desfiladero profundo' }, { hasta: 2400, nombre: 'Puentes y caminos sinuosos' }, { hasta: 3300, nombre: 'Mesetas e instalaciones excavadas' }, { hasta: 4200, nombre: 'Transición hacia la tormenta' }],
  [{ desde: 0, hasta: 650, nombre: 'Calma tensa' }, { hasta: 1500, nombre: 'Viento creciente' }, { hasta: 2400, nombre: 'Tormenta moderada' }, { hasta: 3300, nombre: 'Tormenta intensa' }, { hasta: 4200, nombre: 'Disminución hacia la fortaleza' }],
  [{ desde: 0, hasta: 650, nombre: 'Desierto exterior' }, { hasta: 1500, nombre: 'Puestos periféricos' }, { hasta: 2400, nombre: 'Instalaciones industriales' }, { hasta: 3300, nombre: 'Fortaleza principal' }, { hasta: 4200, nombre: 'Área final de enfrentamiento' }],
];

const ZONAS_NOCHE = [
  [{ desde: 0, hasta: 650, nombre: 'Entrada al océano nocturno' }, { hasta: 1500, nombre: 'Mar abierto' }, { hasta: 2400, nombre: 'Islas y faros' }, { hasta: 3300, nombre: 'Instalaciones costeras' }, { hasta: 4200, nombre: 'Formación de nubes' }],
  [{ desde: 0, hasta: 650, nombre: 'Calma antes de la tormenta' }, { hasta: 1500, nombre: 'Lluvia ligera' }, { hasta: 2400, nombre: 'Oleaje y lluvia moderada' }, { hasta: 3300, nombre: 'Tormenta intensa' }, { hasta: 4200, nombre: 'Disminución progresiva' }],
  [{ desde: 0, hasta: 650, nombre: 'Océano en calma' }, { hasta: 1500, nombre: 'Torres e instalaciones' }, { hasta: 2400, nombre: 'Actividad eléctrica' }, { hasta: 3300, nombre: 'Plataformas iluminadas' }, { hasta: 4200, nombre: 'Hacia el último frente' }],
  [{ desde: 0, hasta: 650, nombre: 'Instalaciones periféricas' }, { hasta: 1500, nombre: 'Complejo industrial' }, { hasta: 2400, nombre: 'Base aérea' }, { hasta: 3300, nombre: 'Zona defensiva' }, { hasta: 4200, nombre: 'Acceso a la fortaleza final' }],
  [{ desde: 0, hasta: 650, nombre: 'Aproximación marítima' }, { hasta: 1500, nombre: 'Defensas exteriores' }, { hasta: 2400, nombre: 'Plataformas militares' }, { hasta: 3300, nombre: 'Complejo central' }, { hasta: 4200, nombre: 'Arena del jefe final' }],
];

const base = (n, id, paleta, elementos, zonas, extra = {}) => ({
  id, nombre: NOMBRES[n - 1], capitulo: 1, nivel: n, semilla: 900 + n,
  paleta, texturas: { fondo: 'background.png', agua: 'shared/water.png', olas: 'shared/waves.png', espuma: 'shared/foam.png', nubes: 'shared/clouds.png' },
  segmentos: [640], velocidad: 1, capas: CAPAS, zonas: zonas.map((z, i) => ({ ...z, desde: z.desde ?? zonas[i - 1]?.hasta ?? 0 })),
  decoraciones: elementos, mascaras: { agua: [C.HONDO, C.BAJO], costa: [C.ARENA], tierra: [C.TIERRA, C.DENSO], arrecife: [C.BAJO, C.ARENA] },
  puntos: { embarcaciones: [C.HONDO, C.BAJO], vehiculos: [C.TIERRA, C.DENSO], torretas: [C.ARENA, C.TIERRA, C.DENSO] },
  eventos: ['olas', 'espuma', 'reflejos', 'nubes'], iluminacion: { sombra: 0.22, reflejo: 0.14, niebla: 0.05 },
  animaciones: { ola: 96, reflejo: 180, espuma: 72, nube: 240 }, transiciones: { siguiente: n < 5 ? n + 1 : null, estilo: n < 5 ? ['archipielago', 'arrecife', 'bahia', 'fortaleza'][n - 1] : 'jefe', duracion: 90 },
  rendimiento: { maxDecoraciones: 36, maxOndas: 28, superficies: 2, precarga: [640] },
  ...extra,
});

const baseJungla = (n, id, paleta, elementos, zonas, extra = {}) => {
  const d = base(n, id, paleta, elementos, zonas);
  d.capitulo = 2;
  d.semilla = 1000 + n;
  d.texturas = { ...d.texturas, agua: 'shared/river.png', olas: 'shared/vegetation.png', espuma: 'shared/waterfalls.png', nubes: 'shared/mangrove.png' };
  d.mascas = ['selva', 'caminos', 'puentes', 'pantanos', 'plataformas', 'instalaciones', 'restringidas'];
  d.mascaras = { ...d.mascaras, selva: [C.DENSO], caminos: [C.ARENA], puentes: [C.ARENA, C.TIERRA], pantanos: [C.BAJO], plataformas: [C.TIERRA], instalaciones: [C.TIERRA, C.DENSO], restringidas: [C.HONDO] };
  d.puntos = { embarcaciones: [C.HONDO, C.BAJO], vehiculos: [C.TIERRA, C.DENSO, C.ARENA], torretas: [C.ARENA, C.TIERRA, C.DENSO] };
  d.eventos = ['corriente', 'hojas', 'cascadas', 'niebla', 'luz'];
  d.iluminacion = { sombra: 0.28, reflejo: 0.1, niebla: 0.12 };
  d.animaciones = { ola: 96, reflejo: 180, espuma: 72, nube: 240, hoja: 132, cascada: 48 };
  d.rendimiento = { maxDecoraciones: 44, maxOndas: 32, superficies: 3, precarga: [640, 1280, 2560] };
  d.transiciones = { ...d.transiciones, siguiente: n < 10 ? n + 1 : null, estilo: ['costa-verde', 'selva-espesa', 'rio-ancho', 'manglar', 'fortaleza-selva'][n - 6] };
  return { ...d, ...extra };
};

/**
 * Capítulo 3 (desierto, niveles 11 a 15). Reutiliza el mismo motor: cambia la paleta, las texturas, las capas, las máscaras y el gestor de tormenta.
 * Los segmentos son de 1280 px porque las láminas originales son tiras verticales: así se conserva su proporción sin deformarlas.
 */
const baseDesierto = (n, id, paleta, elementos, zonas, extra = {}) => {
  const d = base(n, id, paleta, elementos, zonas);
  d.capitulo = 3;
  d.semilla = 2000 + n;
  d.capas = CAPAS_DESIERTO;
  // Alto físico del fondo derivado de las láminas originales. El nivel 14 usa la lámina AI del complemento
  // (469×1004 escalada a 480×1027, misma proporción); los demás conservan las tiras de 294×839 escaladas a 480×1370.
  d.altoSegmento = n === 14 ? 1027 : 1370;
  d.texturas = {
    fondo: 'background.png', arena: 'shared/sand.png', dunas: 'shared/dunes.png', rocas: 'shared/rocks.png',
    acantilados: 'shared/cliffs.png', caminos: 'shared/roads.png', oasis: 'shared/oasis.png', palmeras: 'shared/palms.png',
    ruinas: 'shared/ruins.png', puentes: 'shared/bridges.png', edificios: 'shared/buildings.png',
    polvo: 'shared/dust.png', tormenta: 'shared/storm.png', decoraciones: 'shared/decorations.png',
  };
  d.mascas = ['arena', 'tierra', 'caminos', 'agua', 'rocas', 'acantilados', 'puentes', 'plataformas', 'instalaciones', 'restringidas'];
  d.mascaras = {
    arena: [C.ARENA], tierra: [C.TIERRA], caminos: [C.ARENA], agua: [C.BAJO, C.HONDO],
    rocas: [C.DENSO], acantilados: [C.DENSO], puentes: [C.ARENA, C.TIERRA],
    plataformas: [C.TIERRA], instalaciones: [C.TIERRA, C.DENSO], restringidas: [C.HONDO],
  };
  d.puntos = { embarcaciones: [C.BAJO, C.HONDO], vehiculos: [C.ARENA, C.TIERRA, C.DENSO], torretas: [C.ARENA, C.TIERRA, C.DENSO] };
  d.eventos = ['arena', 'polvo', 'viento', 'calor', 'luces'];
  d.iluminacion = { sombra: 0.3, reflejo: 0.16, niebla: 0.08, calor: 0.06 };
  d.animaciones = { arena: 180, duna: 240, palmera: 132, agua: 96, polvo: 48, tormenta: 36, luz: 96 };
  // El complemento de la etapa 11 añade polvo ya dibujado en el fondo del nivel 14: se baja el presupuesto
  // procedural de 90 a 62 motas y su opacidad de 0,28 a 0,18. La capa sigue siendo independiente y decorativa.
  d.rendimiento = { maxDecoraciones: 40, maxOndas: 24, superficies: 3, precarga: [640, 1280, 2560], maxParticulasPolvo: n === 14 ? 62 : 90 };
  d.tormenta = {
    activa: n === 14, intensidadMax: n === 14 ? 1 : 0.22, direccion: -1,
    maxParticulas: n === 14 ? 62 : 34, opacidad: n === 14 ? 0.15 : 0.08,
    polvoOpacidad: n === 14 ? 0.18 : 0.28, velocidad: 1.2, duracion: generarNivel(n).largo, accesible: true,
  };
  d.transiciones = { siguiente: n < 15 ? n + 1 : null, estilo: ['oasis', 'canones', 'tormenta', 'fortaleza', 'jefe'][n - 11], duracion: 90 };
  return { ...d, ...extra };
};

/** Altura exacta de cada fondo nocturno al escalar la tira original a 480 px de ancho sin deformar. */
const ALTAS_NOCHE = { 16: 1515, 17: 1510, 18: 1520, 19: 1520, 20: 1505 };

/**
 * Capítulo 4 (noche, niveles 16 a 20). Reutiliza el mismo motor: paleta fría, fuentes de luz, reflectores,
 * lluvia y rayos decorativos. La aleatoriedad ambiental sale de `hash()`, nunca del generador de la partida.
 */
const baseNoche = (n, id, paleta, elementos, zonas, extra = {}) => {
  const d = base(n, id, paleta, elementos, zonas);
  d.capitulo = 4;
  d.semilla = 3000 + n;
  d.capas = CAPAS_NOCHE;
  d.altoSegmento = ALTAS_NOCHE[n];
  d.texturas = {
    fondo: 'background.png', agua: 'shared/water.png', olas: 'shared/waves.png', espuma: 'shared/foam.png',
    nubes: 'shared/clouds.png', lluvia: 'shared/rain.png', rayos: 'shared/lightning.png',
    reflejos: 'shared/reflections.png', luces: 'shared/lights.png', edificios: 'shared/buildings.png',
    hangares: 'shared/hangars.png', radar: 'shared/radar.png', plataformas: 'shared/platforms.png',
    decoraciones: 'shared/decorations.png',
  };
  d.mascas = ['agua', 'tierra', 'costa', 'caminos', 'puentes', 'muelles', 'plataformas', 'pistas', 'instalaciones', 'restringidas'];
  d.mascaras = {
    agua: [C.HONDO, C.BAJO], costa: [C.ARENA], tierra: [C.TIERRA, C.DENSO], caminos: [C.ARENA],
    puentes: [C.ARENA, C.TIERRA], muelles: [C.BAJO, C.ARENA], plataformas: [C.TIERRA],
    pistas: [C.ARENA, C.TIERRA], instalaciones: [C.TIERRA, C.DENSO], restringidas: [C.HONDO],
  };
  d.puntos = { embarcaciones: [C.HONDO, C.BAJO], vehiculos: [C.TIERRA, C.DENSO, C.ARENA], torretas: [C.ARENA, C.TIERRA, C.DENSO] };
  d.eventos = ['olas', 'espuma', 'reflejos', 'nubes', 'luces', ...(n >= 17 ? ['lluvia'] : []), ...(n === 18 ? ['rayos'] : [])];
  d.iluminacion = { sombra: 0.42, reflejo: 0.24, niebla: 0.14, ambiental: 0.38 };
  d.animaciones = { ola: 96, reflejo: 180, espuma: 72, nube: 240, lluvia: 12, rayo: 36, luz: 96, reflector: 180 };
  const maxGotas = n === 18 ? 130 : n === 19 ? 90 : n === 20 ? 70 : 160;
  d.rendimiento = { maxDecoraciones: 40, maxOndas: 28, superficies: 3, precarga: [640, 1280, 2560], maxGotas, maxLuces: 14, maxReflejos: 8 };
  d.clima = {
    activa: n >= 17, duracion: generarNivel(n).largo, direccion: -1,
    maxGotas,
    frecuenciaRayos: 300, reflejos: n === 16 ? 0.9 : n === 17 ? 0.35 : n === 18 ? 0.6 : n === 19 ? 0.5 : 0.75,
    rayos: { activos: n === 18, intensidad: 0.24, ramificaciones: 3, reflejo: 0.3 },
    fuentes: n <= 17 ? [
      { tipo: 'faro', cantidad: 2, radio: 68, color: '#ffe0a0', intensidad: 0.5, animacion: 'pulso' },
      { tipo: 'navegacion', cantidad: 3, radio: 30, color: '#7ad7ff', intensidad: 0.34, animacion: 'parpadeo' },
      { tipo: 'edificio', cantidad: 2, radio: 44, color: '#ffb46a', intensidad: 0.32, animacion: 'fijo' },
    ] : n === 18 ? [
      { tipo: 'torre', cantidad: 3, radio: 52, color: '#9a8cff', intensidad: 0.44, animacion: 'pulso' },
      { tipo: 'plataforma', cantidad: 2, radio: 40, color: '#7ad7ff', intensidad: 0.3, animacion: 'fijo' },
      { tipo: 'rayo', cantidad: 1, radio: 120, color: '#c7c2ff', intensidad: 0.22, animacion: 'destello' },
    ] : n === 19 ? [
      { tipo: 'pista', cantidad: 2, radio: 54, color: '#ffd48a', intensidad: 0.45, animacion: 'fijo' },
      { tipo: 'hangar', cantidad: 2, radio: 46, color: '#ffb46a', intensidad: 0.34, animacion: 'pulso' },
      { tipo: 'advertencia', cantidad: 3, radio: 34, color: '#ff5a58', intensidad: 0.5, animacion: 'parpadeo' },
    ] : [
      { tipo: 'plataforma', cantidad: 3, radio: 58, color: '#7ad7ff', intensidad: 0.46, animacion: 'pulso' },
      { tipo: 'hangar', cantidad: 2, radio: 52, color: '#ffb46a', intensidad: 0.38, animacion: 'fijo' },
      { tipo: 'advertencia', cantidad: 3, radio: 36, color: '#ff5a58', intensidad: 0.52, animacion: 'parpadeo' },
    ],
    reflectores: n <= 16 ? 0 : n === 17 ? 1 : n === 18 ? 1 : n === 19 ? 3 : 4,
  };
  d.transiciones = { siguiente: n < 20 ? n + 1 : null, estilo: ['mar-nocturno', 'tormenta', 'rayos', 'ultimo-frente', 'jefe'][n - 16], duracion: 90 };
  return { ...d, ...extra };
};

export const ESCENARIOS = {
  1: base(1, 'mar-abierto', { profundo: '#0d3c72', medio: '#1767a8', superficial: '#2b8fc4', espuma: '#c6ecff', arena: '#e8d6a0', vegetacion: '#4f9d4b', sombra: '#071d3a', luz: '#fff4cc' }, ['roca', 'boya', 'estela', 'nube'], ZONAS[0]),
  2: base(2, 'archipielago', { profundo: '#0b4c7e', medio: '#1e9fb6', superficial: '#67d7d2', espuma: '#e6fffb', arena: '#f2dfa8', vegetacion: '#2e8a45', sombra: '#062b3c', luz: '#fff6d0' }, ['palmera', 'roca', 'muelle', 'boya', 'gaviota', 'nube'], ZONAS[1]),
  3: base(3, 'arrecife', { profundo: '#0a587e', medio: '#1ba5b5', superficial: '#79e0d4', espuma: '#f0fffb', arena: '#efdca5', vegetacion: '#3d9c8d', sombra: '#07303a', luz: '#fff6cf' }, ['coral', 'roca', 'arena', 'resto', 'boya', 'nube'], ZONAS[2]),
  4: base(4, 'bahia-gaviotas', { profundo: '#123f62', medio: '#247a94', superficial: '#4ea7b5', espuma: '#d9f2f4', arena: '#cfc39c', vegetacion: '#4b7c50', sombra: '#081a2b', luz: '#ffdca8' }, ['muelle', 'grua', 'deposito', 'contenedor', 'faro', 'gaviota', 'nube'], ZONAS[3]),
  5: base(5, 'fortaleza-mar', { profundo: '#0b2747', medio: '#164a70', superficial: '#2f7d9a', espuma: '#b9dbe6', arena: '#a9a68a', vegetacion: '#3f6749', sombra: '#040f22', luz: '#ffd88a' }, ['plataforma', 'bunker', 'muro', 'puente', 'pista', 'deposito', 'luz', 'nube'], ZONAS[4], { transiciones: { siguiente: 6, estilo: 'costa-verde', duracion: 90 } }),
  6: baseJungla(6, 'costa-verde', { profundo: '#0c5f78', medio: '#1b9b9a', superficial: '#6fd4bd', espuma: '#e4fff0', arena: '#e6cf9b', vegetacion: '#2f8b47', sombra: '#082b2c', luz: '#fff2b8' }, ['palmera', 'roca', 'manglar', 'vegetacion', 'muelle', 'estela', 'nube'], ZONAS_JUNGLA[0]),
  7: baseJungla(7, 'selva-espesa', { profundo: '#0a3b2c', medio: '#1d6b43', superficial: '#53a85f', espuma: '#d9f4c8', arena: '#b8a070', vegetacion: '#397d38', sombra: '#041d17', luz: '#eaffb0' }, ['arbol', 'vegetacion', 'camino', 'ruina', 'roca', 'nube'], ZONAS_JUNGLA[1]),
  8: baseJungla(8, 'rio-ancho', { profundo: '#0a4f72', medio: '#248cae', superficial: '#67c5d5', espuma: '#eaffff', arena: '#c7b489', vegetacion: '#3c8f55', sombra: '#062637', luz: '#f0ffd0' }, ['cascada', 'roca', 'puente', 'vegetacion', 'muelle', 'arbol', 'nube'], ZONAS_JUNGLA[2]),
  9: baseJungla(9, 'manglar', { profundo: '#0a3a36', medio: '#175f55', superficial: '#3f9a82', espuma: '#b8e6cc', arena: '#8c8b64', vegetacion: '#2e6d4a', sombra: '#031e1c', luz: '#d8f6b4' }, ['manglar', 'vegetacion', 'camino', 'roca', 'luz', 'nube'], ZONAS_JUNGLA[3]),
  10: baseJungla(10, 'fortaleza-selva', { profundo: '#263a2c', medio: '#4d6440', superficial: '#82925c', espuma: '#d9e6c0', arena: '#a29b72', vegetacion: '#3f7041', sombra: '#101c15', luz: '#ffcc7a' }, ['plataforma', 'hangar', 'pista', 'luz', 'boya', 'vegetacion', 'nube'], ZONAS_JUNGLA[4], { transiciones: { siguiente: null, estilo: 'jefe', duracion: 90 } }),
  11: baseDesierto(11, 'dunas', { profundo: '#8a5a2b', medio: '#c98f4a', superficial: '#e8c27a', espuma: '#fff0c0', arena: '#e8c27a', vegetacion: '#7a8a3a', sombra: '#5a3418', luz: '#ffe6a8' }, ['duna', 'roca', 'camino', 'palmera', 'resto', 'puesto', 'deposito', 'nube'], ZONAS_DESIERTO[0]),
  12: baseDesierto(12, 'oasis', { profundo: '#1d6f7a', medio: '#3fb0b0', superficial: '#8fe0d0', espuma: '#f0fff8', arena: '#e6c98c', vegetacion: '#4f9d4b', sombra: '#6a4420', luz: '#fff2b8' }, ['palmera', 'oasis', 'ruina', 'edificio', 'pozo', 'camino', 'roca', 'nube'], ZONAS_DESIERTO[1]),
  13: baseDesierto(13, 'canones', { profundo: '#7a2f1a', medio: '#b4552a', superficial: '#d98a4a', espuma: '#ffd0a0', arena: '#d9a05e', vegetacion: '#8a7a3a', sombra: '#3a1408', luz: '#ffcc88' }, ['acantilado', 'roca', 'meseta', 'puente', 'camino', 'instalacion', 'torre', 'nube'], ZONAS_DESIERTO[2]),
  14: baseDesierto(14, 'tormenta-arena', { profundo: '#4a2a1a', medio: '#7a4a2a', superficial: '#a06a3a', espuma: '#d9b080', arena: '#b0804a', vegetacion: '#6a5a2a', sombra: '#2a1408', luz: '#ffb060' }, ['duna', 'roca', 'camino', 'resto', 'deposito', 'ruina', 'torre', 'polvo'], ZONAS_DESIERTO[3]),
  15: baseDesierto(15, 'fortaleza-desierto', { profundo: '#3a3a3a', medio: '#5a5a52', superficial: '#8a8a7a', espuma: '#d9d9c0', arena: '#c9a86a', vegetacion: '#5a6a3a', sombra: '#181818', luz: '#ffcc7a' }, ['pista', 'muro', 'torre', 'hangar', 'edificio', 'deposito', 'radar', 'contenedor', 'luz', 'nube'], ZONAS_DESIERTO[4]),
  16: baseNoche(16, 'mar-nocturno', { profundo: '#050a24', medio: '#101f47', superficial: '#28406e', espuma: '#9fc6e8', arena: '#3d4a63', vegetacion: '#264054', sombra: '#020610', luz: '#cfe4ff' }, ['roca', 'boya', 'faro', 'muelle', 'luz', 'nube'], ZONAS_NOCHE[0]),
  17: baseNoche(17, 'tormenta', { profundo: '#060a1c', medio: '#142337', superficial: '#30465a', espuma: '#b6cad6', arena: '#39424c', vegetacion: '#203040', sombra: '#01040c', luz: '#dbe8f0' }, ['roca', 'plataforma', 'luz', 'nube', 'reflector'], ZONAS_NOCHE[1]),
  18: baseNoche(18, 'rayos', { profundo: '#070620', medio: '#1a1b46', superficial: '#37315f', espuma: '#c4b8f0', arena: '#3b3a55', vegetacion: '#232546', sombra: '#02020e', luz: '#d6ccff' }, ['roca', 'torre', 'radar', 'plataforma', 'luz', 'nube'], ZONAS_NOCHE[2]),
  19: baseNoche(19, 'ultimo-frente', { profundo: '#080b1c', medio: '#182034', superficial: '#354054', espuma: '#b7c4d4', arena: '#444a55', vegetacion: '#27303c', sombra: '#02040a', luz: '#ffd9a0' }, ['hangar', 'edificio', 'pista', 'radar', 'torre', 'puente', 'luz', 'reflector', 'nube'], ZONAS_NOCHE[3]),
  20: baseNoche(20, 'gran-escuadra', { profundo: '#050718', medio: '#141a38', superficial: '#2e3a63', espuma: '#c0cdf0', arena: '#3d4560', vegetacion: '#222c48', sombra: '#010309', luz: '#bcd4ff' }, ['plataforma', 'hangar', 'edificio', 'pista', 'radar', 'torre', 'puente', 'luz', 'reflector', 'nube'], ZONAS_NOCHE[4]),
};
for (let n = 1; n <= 20; n++) ESCENARIOS[n].zonas.forEach((z, i) => { if (i) z.desde = ESCENARIOS[n].zonas[i - 1].hasta; });

export const escenarioDe = n => ESCENARIOS[n] ?? null;

export function mascaraDe(mapa, x, y) {
  if (!mapa || y < 0 || y >= mapa.filas * CELDA) return null;
  const col = Math.floor(x / CELDA), fila = Math.floor(y / CELDA);
  if (col < 0 || col >= mapa.columnas) return null;
  return mapa.celdas[fila * mapa.columnas + col];
}

export function puntoValido(mapa, x, y, tipo) {
  const def = escenarioDe(mapa.n), clase = mascaraDe(mapa, x, y);
  if (!def || clase === null) return false;
  const permitidas = def.puntos[tipo] ?? [];
  return permitidas.includes(clase);
}

export const TIPOS_DE = {
  1: { [C.HONDO]: ['roca', 'boya'], [C.BAJO]: ['estela', 'roca'], [C.ARENA]: ['roca'], [C.TIERRA]: ['roca'], [C.DENSO]: ['roca'] },
  2: { [C.HONDO]: ['boya'], [C.BAJO]: ['boya'], [C.ARENA]: ['palmera', 'roca'], [C.TIERRA]: ['palmera'], [C.DENSO]: ['palmera'] },
  3: { [C.HONDO]: ['roca'], [C.BAJO]: ['coral', 'resto'], [C.ARENA]: ['arena', 'coral'], [C.TIERRA]: ['roca'], [C.DENSO]: ['coral'] },
  4: { [C.HONDO]: ['boya'], [C.BAJO]: ['boya'], [C.ARENA]: ['muelle', 'contenedor'], [C.TIERRA]: ['deposito', 'grua'], [C.DENSO]: ['faro'] },
  5: { [C.HONDO]: ['boya'], [C.BAJO]: ['plataforma'], [C.ARENA]: ['muro', 'luz'], [C.TIERRA]: ['bunker', 'pista'], [C.DENSO]: ['deposito', 'puente'] },
  6: { [C.HONDO]: ['estela'], [C.BAJO]: ['manglar', 'roca'], [C.ARENA]: ['manglar', 'palmera'], [C.TIERRA]: ['vegetacion', 'muelle'], [C.DENSO]: ['palmera'] },
  7: { [C.HONDO]: ['roca'], [C.BAJO]: ['roca'], [C.ARENA]: ['camino', 'ruina'], [C.TIERRA]: ['arbol', 'camino'], [C.DENSO]: ['arbol', 'vegetacion'] },
  8: { [C.HONDO]: ['cascada'], [C.BAJO]: ['cascada', 'puente'], [C.ARENA]: ['puente', 'vegetacion'], [C.TIERRA]: ['arbol', 'muelle'], [C.DENSO]: ['vegetacion'] },
  9: { [C.HONDO]: ['manglar'], [C.BAJO]: ['manglar', 'roca'], [C.ARENA]: ['camino', 'luz'], [C.TIERRA]: ['manglar', 'camino'], [C.DENSO]: ['vegetacion'] },
  10: { [C.HONDO]: ['boya'], [C.BAJO]: ['plataforma'], [C.ARENA]: ['luz', 'plataforma'], [C.TIERRA]: ['pista', 'hangar'], [C.DENSO]: ['hangar', 'vegetacion'] },
  11: { [C.HONDO]: ['roca'], [C.BAJO]: ['roca'], [C.ARENA]: ['duna', 'camino', 'resto'], [C.TIERRA]: ['puesto', 'deposito'], [C.DENSO]: ['roca'] },
  12: { [C.HONDO]: ['oasis'], [C.BAJO]: ['oasis', 'puente'], [C.ARENA]: ['palmera', 'camino', 'ruina'], [C.TIERRA]: ['edificio', 'pozo'], [C.DENSO]: ['palmera', 'ruina'] },
  13: { [C.HONDO]: ['acantilado'], [C.BAJO]: ['acantilado', 'puente'], [C.ARENA]: ['camino', 'roca'], [C.TIERRA]: ['meseta', 'instalacion'], [C.DENSO]: ['torre', 'roca'] },
  14: { [C.HONDO]: ['roca'], [C.BAJO]: ['roca'], [C.ARENA]: ['duna', 'resto', 'camino'], [C.TIERRA]: ['deposito', 'ruina'], [C.DENSO]: ['torre', 'roca'] },
  15: { [C.HONDO]: ['plataforma'], [C.BAJO]: ['plataforma', 'puente'], [C.ARENA]: ['pista', 'luz'], [C.TIERRA]: ['hangar', 'edificio', 'radar'], [C.DENSO]: ['muro', 'torre', 'contenedor'] },
  16: { [C.HONDO]: ['roca', 'boya'], [C.BAJO]: ['boya', 'plataforma'], [C.ARENA]: ['faro', 'luz'], [C.TIERRA]: ['muelle', 'edificio'], [C.DENSO]: ['roca', 'faro'] },
  17: { [C.HONDO]: ['roca'], [C.BAJO]: ['plataforma', 'boya'], [C.ARENA]: ['plataforma', 'luz'], [C.TIERRA]: ['edificio', 'reflector'], [C.DENSO]: ['torre', 'plataforma'] },
  18: { [C.HONDO]: ['roca'], [C.BAJO]: ['plataforma'], [C.ARENA]: ['torre', 'luz'], [C.TIERRA]: ['radar', 'edificio'], [C.DENSO]: ['torre', 'antena'] },
  19: { [C.HONDO]: ['plataforma'], [C.BAJO]: ['plataforma', 'puente'], [C.ARENA]: ['pista', 'luz'], [C.TIERRA]: ['hangar', 'edificio', 'radar'], [C.DENSO]: ['torre', 'reflector', 'antena'] },
  20: { [C.HONDO]: ['plataforma'], [C.BAJO]: ['plataforma', 'puente'], [C.ARENA]: ['pista', 'luz'], [C.TIERRA]: ['hangar', 'edificio', 'radar'], [C.DENSO]: ['torre', 'reflector', 'plataforma'] },
};

export const IMAGEN_DE = {
  palmera: 'palms', roca: 'rocks', coral: 'rocks', resto: 'rocks', nube: 'clouds',
  arbol: 'trees', vegetacion: 'vegetation', camino: 'roads', puente: 'bridges',
  ruina: 'ruins', edificio: 'buildings', manglar: 'mangrove', cascada: 'waterfalls',
  plataforma: 'buildings', muelle: 'bridges', deposito: 'buildings', bunker: 'buildings',
  pista: 'roads', muro: 'buildings', grua: 'buildings', contenedor: 'buildings',
  faro: 'buildings', luz: 'decorations', boya: 'decorations', estela: 'decorations', arena: 'decorations',
};

/** Baldosas del capítulo 3. Se mantienen separadas para no cambiar el arte de los capítulos 1 y 2. */
export const IMAGEN_DESIERTO = {
  duna: 'desierto_dunes', roca: 'desierto_rocks', camino: 'desierto_roads', palmera: 'desierto_palms',
  oasis: 'desierto_oasis', pozo: 'desierto_oasis', ruina: 'desierto_ruins', resto: 'desierto_ruins',
  puente: 'desierto_bridges', edificio: 'desierto_buildings', deposito: 'desierto_buildings', puesto: 'desierto_buildings',
  instalacion: 'desierto_buildings', torre: 'desierto_buildings', hangar: 'desierto_buildings', radar: 'desierto_buildings',
  muro: 'desierto_buildings', contenedor: 'desierto_buildings', pista: 'desierto_roads', plataforma: 'desierto_buildings',
  acantilado: 'desierto_cliffs', meseta: 'desierto_cliffs', luz: 'desierto_decorations', polvo: 'desierto_dust', nube: 'desierto_storm',
};

/** Baldosas del capítulo 4. Prefijo propio para no reemplazar el arte de los otros capítulos. */
export const IMAGEN_NOCHE = {
  roca: 'noche_decorations', boya: 'noche_decorations', faro: 'noche_buildings', muelle: 'noche_platforms',
  plataforma: 'noche_platforms', edificio: 'noche_buildings', hangar: 'noche_hangars', radar: 'noche_radar',
  torre: 'noche_radar', antena: 'noche_radar', pista: 'noche_decorations', puente: 'noche_platforms',
  reflector: 'noche_lights', luz: 'noche_lights', nube: 'noche_clouds',
};