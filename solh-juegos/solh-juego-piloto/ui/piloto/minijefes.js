// Etapa 13: registro centralizado de los dieciséis minijefes. Son datos puros: la simulación (mundo.js) los consume y el dibujo lee los mismos
// identificadores para elegir sprite. Ningún minijefe está activo en la campaña original; hace falta la configuración experimental `minijefes: true`.
// Los niveles 5, 10, 15 y 20 conservan sus jefes principales y no reciben minijefe.

/** Los diez estados de la máquina; cada transición se hace una sola vez (mundo.js lleva el estado real). */
export const ESTADOS = [
  'esperando', 'entrada', 'presentacion', 'combate', 'transicionFase', 'danoCritico', 'derrota', 'destruccion', 'recompensa', 'eliminacion',
];

/** Fases propuestas en el pedido: dos (100–50 %, 50–0 %) o tres (100–70 %, 70–35 %, 35–0 %). */
const f2 = (a, b) => [
  { hasta: 0.5, ...a }, { hasta: 0, ...b },
];
const f3 = (a, b, c) => [
  { hasta: 0.7, ...a }, { hasta: 0.35, ...b }, { hasta: 0, ...c },
];

/** Un componente destructible: posición relativa al cuerpo, caja, vida, puntos, sprite, ancla y armamento asociado. */
const c = (id, nombre, dx, dy, w, h, hp, puntos, sprite, armamento) => ({
  id, nombre, dx, dy, w, h, hp, puntos, sprite, ancla: [Math.round(w / 2), Math.round(h / 2)],
  rot: 0, estado: 'intacto', armamento,
});

/**
 * `MINIJEFES13`: definiciones reutilizables para la etapa 13 y la 14. `patron` de cada fase es una lista de nombres que mundo.js ejecuta en orden;
 * `movimiento` es `seno` (vaivén), `linea` (ruta fija del escenario), `rapido` (vaivén amplio) o `inmersion` (sube y baja con aviso).
 */
export const MINIJEFES13 = {
  'm01-barracuda': {
    id: 'm01-barracuda', nombre: 'Barracuda', nivel: 1, capitulo: 'mar', tipo: 'lancha', etapa13: true,
    w: 56, h: 30, hp: 80, puntos: 7000, aviso: 22, movimiento: 'seno', velocidad: 0.9,
    anclas: { nariz: [0, 14], cola: [0, -12] },
    componentes: [c('torretaFrontal', 'Torreta frontal', 0, 6, 10, 10, 20, 1500, 'turrets', 'frontal'), c('torretaPosterior', 'Torreta posterior', 0, -8, 10, 10, 20, 1500, 'turrets', 'apuntado'), c('motorIzq', 'Motor izquierdo', -22, 2, 9, 10, 18, 1200, 'engines', 'alternado'), c('motorDer', 'Motor derecho', 22, 2, 9, 10, 18, 1200, 'engines', 'alternado')],
    fases: f2({ cadencia: 54, movimiento: 'seno', patrones: ['frontal', 'alternado'] }, { cadencia: 38, movimiento: 'rapido', patrones: ['doble', 'rafaga', 'abanico'] }),
    recompensas: { puntos: 7000, premio: 'P', componentes: 1500, rendimiento: true },
    efectos: ['humo', 'chispas', 'ondaExpansiva'], sonidos: ['presentacion', 'disparo', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 1', finalizacion: 'núcleo a 0 y componentes destruidos o dados por perdidos',
  },
  'm02-tiburon': {
    id: 'm02-tiburon', nombre: 'Tiburón de acero', nivel: 2, capitulo: 'mar', tipo: 'submarino', etapa13: true,
    w: 54, h: 28, hp: 90, puntos: 7500, aviso: 24, movimiento: 'inmersion', velocidad: 0.85,
    anclas: { nariz: [0, 13], torre: [0, -2] },
    componentes: [c('torreMando', 'Torre de mando', 0, -5, 12, 12, 24, 1500, 'turrets', 'apuntado'), c('compartimientoIzq', 'Compartimiento izquierdo', -18, 3, 10, 9, 18, 1200, 'components', 'lateral'), c('compartimientoDer', 'Compartimiento derecho', 18, 3, 10, 9, 18, 1200, 'components', 'lateral')],
    fases: f2({ cadencia: 58, movimiento: 'inmersion', patrones: ['energia', 'lateral'] }, { cadencia: 42, movimiento: 'rapido', patrones: ['energia', 'secuencial', 'abanico'] }),
    recompensas: { puntos: 7500, premio: 'P', componentes: 1200 },
    efectos: ['burbujas', 'ondaAcuatica'], sonidos: ['inmersion', 'presentacion', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 2; la inmersión avisa antes de cada salida', finalizacion: 'núcleo a 0',
  },
  'm03-manta': {
    id: 'm03-manta', nombre: 'Manta', nivel: 3, capitulo: 'mar', tipo: 'hidroavion', etapa13: true,
    w: 62, h: 30, hp: 100, puntos: 8000, aviso: 24, movimiento: 'seno', velocidad: 0.8,
    anclas: { nariz: [0, 14] },
    componentes: [c('fuselaje', 'Fuselaje', 0, 0, 12, 16, 28, 1800, 'body', 'frontal'), c('alaIzq', 'Ala izquierda', -22, 2, 14, 10, 18, 1200, 'components', 'lateral'), c('alaDer', 'Ala derecha', 22, 2, 14, 10, 18, 1200, 'components', 'lateral'), c('motor1', 'Motor 1', -16, 7, 8, 8, 14, 900, 'engines', 'alternado'), c('motor2', 'Motor 2', -6, 7, 8, 8, 14, 900, 'engines', 'alternado'), c('motor3', 'Motor 3', 6, 7, 8, 8, 14, 900, 'engines', 'alternado'), c('motor4', 'Motor 4', 16, 7, 8, 8, 14, 900, 'engines', 'alternado')],
    fases: f2({ cadencia: 56, movimiento: 'seno', patrones: ['abanico', 'alternado'] }, { cadencia: 40, movimiento: 'seno', patrones: ['abanico', 'frontal', 'rafaga'] }),
    recompensas: { puntos: 8000, premio: 'P', componentes: 900, rendimiento: true },
    efectos: ['humo', 'chispas'], sonidos: ['presentacion', 'disparo', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 3', finalizacion: 'núcleo a 0',
  },
  'm04-kraken': {
    id: 'm04-kraken', nombre: 'Kraken', nivel: 4, capitulo: 'mar', tipo: 'crucero', etapa13: true,
    w: 66, h: 34, hp: 120, puntos: 9000, aviso: 28, movimiento: 'seno', velocidad: 0.75,
    anclas: { nariz: [0, 16], canion: [0, 10] },
    componentes: [c('puente', 'Puente de mando', 0, -8, 14, 12, 28, 1800, 'body', 'apuntado'), c('torretaIzq', 'Torreta izquierda', -24, 4, 10, 10, 22, 1500, 'turrets', 'lateral'), c('torretaDer', 'Torreta derecha', 24, 4, 10, 10, 22, 1500, 'turrets', 'lateral'), c('canionPrincipal', 'Cañón principal', 0, 10, 12, 12, 30, 2000, 'turrets', 'pesado')],
    fases: f3({ cadencia: 60, movimiento: 'seno', patrones: ['cruzado', 'apuntado'] }, { cadencia: 48, movimiento: 'seno', patrones: ['circular', 'cruzado'] }, { cadencia: 36, movimiento: 'rapido', patrones: ['circular', 'pesado', 'abanico'] }),
    recompensas: { puntos: 9000, premio: 'V', componentes: 1800 },
    efectos: ['ondaAcuatica', 'humo', 'luz'], sonidos: ['presentacion', 'avisoPesado', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 4', finalizacion: 'núcleo a 0',
  },
  'm05-cobra': {
    id: 'm05-cobra', nombre: 'Cobra', nivel: 6, capitulo: 'selva', tipo: 'helicoptero', etapa13: true,
    w: 56, h: 30, hp: 95, puntos: 8000, aviso: 20, movimiento: 'rapido', velocidad: 1.1,
    anclas: { nariz: [0, 14] },
    componentes: [c('rotorPrincipal', 'Rotor principal', 0, -12, 26, 6, 20, 1500, 'components', 'ninguno'), c('rotorPosterior', 'Rotor posterior', 0, 14, 6, 8, 12, 900, 'components', 'ninguno'), c('armamentoIzq', 'Armamento lateral izquierdo', -20, 4, 9, 9, 18, 1200, 'turrets', 'rafaga'), c('armamentoDer', 'Armamento lateral derecho', 20, 4, 9, 9, 18, 1200, 'turrets', 'rafaga')],
    fases: f2({ cadencia: 46, movimiento: 'rapido', patrones: ['rafaga', 'apuntado'] }, { cadencia: 32, movimiento: 'rapido', patrones: ['rafaga', 'misiles', 'abanico'] }),
    recompensas: { puntos: 8000, premio: 'P', componentes: 1200 },
    efectos: ['rotor', 'humo'], sonidos: ['rotor', 'presentacion', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 6', finalizacion: 'núcleo a 0',
  },
  'm06-rinoceronte': {
    id: 'm06-rinoceronte', nombre: 'Rinoceronte', nivel: 7, capitulo: 'selva', tipo: 'tanque', etapa13: true,
    w: 58, h: 34, hp: 130, puntos: 9000, aviso: 28, movimiento: 'linea', velocidad: 0.7,
    anclas: { nariz: [0, 16] },
    componentes: [c('chasis', 'Chasis', 0, 0, 18, 20, 34, 2000, 'body', 'pesado'), c('orugaIzq', 'Oruga izquierda', -21, 0, 10, 26, 24, 1500, 'components', 'ninguno'), c('orugaDer', 'Oruga derecha', 21, 0, 10, 26, 24, 1500, 'components', 'ninguno'), c('torretaPrincipal', 'Torreta principal', 0, -6, 14, 12, 28, 1800, 'turrets', 'apuntado'), c('secundaria', 'Armamento secundario', 0, 10, 10, 8, 16, 1000, 'turrets', 'lateral')],
    fases: f2({ cadencia: 62, movimiento: 'linea', patrones: ['pesado', 'apuntado'] }, { cadencia: 44, movimiento: 'linea', patrones: ['pesado', 'defensivo', 'abanico'] }),
    recompensas: { puntos: 9000, premio: 'P', componentes: 1500 },
    efectos: ['polvo', 'chispas'], sonidos: ['presentacion', 'cañon', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 7; sigue los caminos del terreno', finalizacion: 'núcleo a 0',
  },
  'm07-cocodrilo': {
    id: 'm07-cocodrilo', nombre: 'Cocodrilo', nivel: 8, capitulo: 'selva', tipo: 'acorazado', etapa13: true,
    w: 64, h: 30, hp: 110, puntos: 8500, aviso: 26, movimiento: 'seno', velocidad: 0.8,
    anclas: { nariz: [0, 14] },
    componentes: [c('casco', 'Casco', 0, 0, 18, 18, 28, 1800, 'body', 'frontal'), c('puente', 'Puente', 0, -9, 12, 10, 20, 1300, 'body', 'apuntado'), c('motor', 'Motores', 0, 11, 14, 8, 20, 1300, 'engines', 'ninguno'), c('torretaIzq', 'Torreta izquierda', -22, 3, 10, 10, 18, 1200, 'turrets', 'lateral'), c('torretaDer', 'Torreta derecha', 22, 3, 10, 10, 18, 1200, 'turrets', 'lateral')],
    fases: f2({ cadencia: 56, movimiento: 'seno', patrones: ['lateral', 'abanico'] }, { cadencia: 40, movimiento: 'seno', patrones: ['onda', 'abanico', 'apuntado'] }),
    recompensas: { puntos: 8500, premio: 'P', componentes: 1300 },
    efectos: ['salpicaduras', 'ondaAcuatica'], sonidos: ['presentacion', 'disparo', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 8; compatible con las máscaras de agua', finalizacion: 'núcleo a 0',
  },
  'm08-escorpion': {
    id: 'm08-escorpion', nombre: 'Escorpión', nivel: 9, capitulo: 'selva', tipo: 'anfibia', etapa13: true,
    w: 60, h: 32, hp: 105, puntos: 8500, aviso: 26, movimiento: 'linea', velocidad: 0.75,
    anclas: { nariz: [0, 15] },
    componentes: [c('cuerpo', 'Cuerpo principal', 0, 0, 18, 18, 28, 1800, 'body', 'apuntado'), c('moduloIzq', 'Módulo lateral izquierdo', -20, 2, 12, 12, 20, 1300, 'components', 'lateral'), c('moduloDer', 'Módulo lateral derecho', 20, 2, 12, 12, 20, 1300, 'components', 'lateral'), c('torretaCentral', 'Torreta central', 0, 8, 12, 10, 22, 1400, 'turrets', 'fragmentada'), c('motores', 'Motores', 0, -10, 14, 8, 18, 1200, 'engines', 'ninguno')],
    fases: f2({ cadencia: 58, movimiento: 'linea', patrones: ['minas', 'alternado'] }, { cadencia: 42, movimiento: 'seno', patrones: ['fragmentada', 'minas', 'abanico'] }),
    recompensas: { puntos: 8500, premio: 'P', componentes: 1300 },
    efectos: ['humo', 'fragmentos'], sonidos: ['presentacion', 'disparo', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 9; se mueve sobre superficies compatibles', finalizacion: 'núcleo a 0',
  },
  'm09-titan': {
    id: 'm09-titan', nombre: 'Titán', nivel: 11, capitulo: 'desierto', tipo: 'tanque', etapa13: true,
    w: 68, h: 36, hp: 150, puntos: 11000, aviso: 30, movimiento: 'linea', velocidad: 0.65,
    anclas: { nariz: [0, 17] },
    componentes: [c('chasis', 'Chasis', 0, 0, 20, 22, 36, 2200, 'body', 'pesado'), c('orugaIzq', 'Oruga izquierda', -24, 0, 10, 28, 26, 1600, 'components', 'ninguno'), c('orugaDer', 'Oruga derecha', 24, 0, 10, 28, 26, 1600, 'components', 'ninguno'), c('canonIzq', 'Cañón izquierdo', -10, 10, 10, 12, 24, 1600, 'turrets', 'doble'), c('canonDer', 'Cañón derecho', 10, 10, 10, 12, 24, 1600, 'turrets', 'doble'), c('blindaje', 'Blindaje lateral', 0, -10, 22, 8, 26, 1600, 'body', 'ninguno')],
    fases: f2({ cadencia: 64, movimiento: 'linea', patrones: ['pesado', 'doble'] }, { cadencia: 44, movimiento: 'linea', patrones: ['cruzado', 'doble', 'abanico'] }),
    recompensas: { puntos: 11000, premio: 'V', componentes: 1600, rendimiento: true },
    efectos: ['polvo', 'chispas', 'blindajeDanado'], sonidos: ['presentacion', 'cañon', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 11', finalizacion: 'núcleo a 0',
  },
  'm10-fenix': {
    id: 'm10-fenix', nombre: 'Fénix', nivel: 12, capitulo: 'desierto', tipo: 'bombardero', etapa13: true,
    w: 62, h: 32, hp: 125, puntos: 10000, aviso: 24, movimiento: 'seno', velocidad: 0.95,
    anclas: { nariz: [0, 15] },
    componentes: [c('fuselaje', 'Fuselaje', 0, 0, 16, 18, 30, 2000, 'body', 'frontal'), c('alaIzq', 'Ala izquierda', -22, 2, 14, 10, 20, 1400, 'components', 'lateral'), c('alaDer', 'Ala derecha', 22, 2, 14, 10, 20, 1400, 'components', 'lateral'), c('motores', 'Motores', 0, 12, 18, 8, 22, 1500, 'engines', 'ninguno'), c('armamento', 'Compartimiento de armamento', 0, -8, 12, 10, 20, 1400, 'components', 'secuencial')],
    fases: f2({ cadencia: 52, movimiento: 'seno', patrones: ['energia', 'abanico'] }, { cadencia: 36, movimiento: 'rapido', patrones: ['secuencial', 'energia', 'rafaga'] }),
    recompensas: { puntos: 10000, premio: 'P', componentes: 1400 },
    efectos: ['humoNegro', 'alasDanadas', 'brillos'], sonidos: ['presentacion', 'plasma', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 12', finalizacion: 'núcleo a 0',
  },
  'm11-centinela': {
    id: 'm11-centinela', nombre: 'Centinela', nivel: 13, capitulo: 'desierto', tipo: 'tren', etapa13: true,
    w: 72, h: 30, hp: 140, puntos: 10500, aviso: 28, movimiento: 'linea', velocidad: 0.6,
    anclas: { nariz: [0, 14] },
    componentes: [c('locomotora', 'Locomotora', 0, 10, 16, 12, 28, 1800, 'body', 'frontal'), c('vagon1', 'Vagón 1', -20, -4, 16, 12, 22, 1500, 'components', 'lateral'), c('vagon2', 'Vagón 2', 0, -4, 16, 12, 22, 1500, 'components', 'apuntado'), c('vagon3', 'Vagón 3', 20, -4, 16, 12, 22, 1500, 'components', 'lateral'), c('defensas', 'Módulos defensivos', 0, 4, 14, 8, 20, 1300, 'turrets', 'coordinado')],
    fases: f2({ cadencia: 58, movimiento: 'linea', patrones: ['lateral', 'coordinado'] }, { cadencia: 40, movimiento: 'linea', patrones: ['coordinado', 'secuencial', 'abanico'] }),
    recompensas: { puntos: 10500, premio: 'P', componentes: 1500 },
    efectos: ['chispas', 'vapor'], sonidos: ['presentacion', 'disparo', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 13; recorre una vía propia, nunca dibujada en el fondo', finalizacion: 'núcleo a 0',
  },
  'm12-avispa': {
    id: 'm12-avispa', nombre: 'Avispa', nivel: 14, capitulo: 'desierto', tipo: 'experimental', etapa13: true,
    w: 50, h: 26, hp: 115, puntos: 9500, aviso: 18, movimiento: 'rapido', velocidad: 1.35,
    anclas: { nariz: [0, 12] },
    componentes: [c('fuselaje', 'Fuselaje', 0, 0, 12, 14, 26, 1700, 'body', 'apuntado'), c('alaIzq', 'Ala izquierda', -17, 2, 10, 9, 16, 1100, 'components', 'lateral'), c('alaDer', 'Ala derecha', 17, 2, 10, 9, 16, 1100, 'components', 'lateral'), c('energia', 'Armamento energético', 0, -8, 10, 8, 18, 1200, 'turrets', 'energia')],
    fases: f2({ cadencia: 42, movimiento: 'rapido', patrones: ['rafaga', 'apuntado'] }, { cadencia: 30, movimiento: 'rapido', patrones: ['alternado', 'energia', 'rafaga'] }),
    recompensas: { puntos: 9500, premio: 'P', componentes: 1100 },
    efectos: ['estelas', 'chispas'], sonidos: ['presentacion', 'disparo', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 14; los ataques se dibujan por encima de la tormenta', finalizacion: 'núcleo a 0',
  },
  'm13-fantasma': {
    id: 'm13-fantasma', nombre: 'Fantasma', nivel: 16, capitulo: 'noche', tipo: 'furtivo', etapa13: true,
    w: 54, h: 28, hp: 130, puntos: 10500, aviso: 22, movimiento: 'rapido', velocidad: 1.15,
    anclas: { nariz: [0, 13] },
    componentes: [c('fuselaje', 'Fuselaje oscuro', 0, 0, 14, 16, 30, 1900, 'body', 'apuntado'), c('alaIzq', 'Ala izquierda', -19, 2, 12, 9, 20, 1400, 'components', 'lateral'), c('alaDer', 'Ala derecha', 19, 2, 12, 9, 20, 1400, 'components', 'lateral'), c('motores', 'Motores', 0, 10, 14, 8, 18, 1200, 'engines', 'ninguno'), c('armamento', 'Armamento energético', 0, -8, 10, 8, 20, 1400, 'turrets', 'energia')],
    fases: f2({ cadencia: 44, movimiento: 'rapido', patrones: ['energia', 'apuntado'] }, { cadencia: 30, movimiento: 'rapido', patrones: ['rafaga', 'lateral', 'energia'] }),
    recompensas: { puntos: 10500, premio: 'V', componentes: 1400 },
    efectos: ['ocultacionTemporal', 'brillos'], sonidos: ['presentacion', 'plasma', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 16; la ocultación dura menos de 60 pasos y nunca impide ver los disparos', finalizacion: 'núcleo a 0',
  },
  'm14-leviatan': {
    id: 'm14-leviatan', nombre: 'Leviatán', nivel: 17, capitulo: 'noche', tipo: 'destructor', etapa13: true,
    w: 70, h: 36, hp: 160, puntos: 12000, aviso: 30, movimiento: 'seno', velocidad: 0.7,
    anclas: { nariz: [0, 16] },
    componentes: [c('casco', 'Casco', 0, 0, 20, 24, 36, 2200, 'body', 'frontal'), c('puente', 'Puente', 0, -10, 14, 12, 26, 1700, 'body', 'apuntado'), c('torretaIzq', 'Torreta izquierda', -24, 4, 11, 11, 24, 1600, 'turrets', 'lateral'), c('torretaDer', 'Torreta derecha', 24, 4, 11, 11, 24, 1600, 'turrets', 'lateral'), c('plataforma', 'Plataforma de armamento', 0, 10, 16, 10, 26, 1700, 'turrets', 'circular'), c('motores', 'Motores', 0, 16, 16, 8, 20, 1300, 'engines', 'ninguno')],
    fases: f3({ cadencia: 60, movimiento: 'seno', patrones: ['cruzado', 'apuntado'] }, { cadencia: 46, movimiento: 'seno', patrones: ['circular', 'coordinado'] }, { cadencia: 34, movimiento: 'rapido', patrones: ['circular', 'cruzado', 'rafaga'] }),
    recompensas: { puntos: 12000, premio: 'V', componentes: 1700 },
    efectos: ['explosionAcuatica', 'luz', 'humo'], sonidos: ['presentacion', 'avisoPesado', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 17', finalizacion: 'núcleo a 0',
  },
  'm15-tormenta': {
    id: 'm15-tormenta', nombre: 'Tormenta', nivel: 18, capitulo: 'noche', tipo: 'energia', etapa13: true,
    w: 56, h: 30, hp: 140, puntos: 11000, aviso: 26, movimiento: 'seno', velocidad: 1.05,
    anclas: { nariz: [0, 14] },
    componentes: [c('fuselaje', 'Fuselaje', 0, 0, 14, 16, 30, 1900, 'body', 'apuntado'), c('generadorIzq', 'Generador izquierdo', -18, 2, 11, 11, 24, 1600, 'components', 'energia'), c('generadorDer', 'Generador derecho', 18, 2, 11, 11, 24, 1600, 'components', 'energia'), c('motores', 'Motores', 0, 11, 14, 8, 20, 1300, 'engines', 'ninguno'), c('emisor', 'Emisor de láser', 0, -8, 10, 8, 22, 1500, 'turrets', 'laser')],
    fases: f2({ cadencia: 54, movimiento: 'seno', patrones: ['onda', 'energia'] }, { cadencia: 38, movimiento: 'rapido', patrones: ['laser', 'plasma', 'abanico'] }),
    recompensas: { puntos: 11000, premio: 'V', componentes: 1600 },
    efectos: ['electricidad', 'luz', 'onda'], sonidos: ['presentacion', 'laser', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 18; el láser avisa 45 pasos y respeta efectos reducidos', finalizacion: 'núcleo a 0',
  },
  'm16-nemesis': {
    id: 'm16-nemesis', nombre: 'Némesis', nivel: 19, capitulo: 'noche', tipo: 'fortaleza', etapa13: true,
    w: 76, h: 40, hp: 200, puntos: 15000, aviso: 32, movimiento: 'seno', velocidad: 0.6,
    anclas: { nariz: [0, 18], nucleo: [0, 0] },
    componentes: [c('fuselaje', 'Fuselaje principal', 0, 0, 22, 24, 40, 2400, 'body', 'frontal'), c('alaIzq', 'Ala izquierda', -26, 2, 16, 12, 26, 1800, 'components', 'lateral'), c('alaDer', 'Ala derecha', 26, 2, 16, 12, 26, 1800, 'components', 'lateral'), c('motor1', 'Motor 1', -22, 12, 9, 9, 18, 1200, 'engines', 'alternado'), c('motor2', 'Motor 2', -13, 12, 9, 9, 18, 1200, 'engines', 'alternado'), c('motor3', 'Motor 3', 13, 12, 9, 9, 18, 1200, 'engines', 'alternado'), c('motor4', 'Motor 4', 22, 12, 9, 9, 18, 1200, 'engines', 'alternado'), c('torretas', 'Torretas', 0, -12, 16, 10, 30, 2000, 'turrets', 'coordinado'), c('nucleo', 'Núcleo central', 0, 6, 12, 12, 34, 2200, 'components', 'laser')],
    fases: f3({ cadencia: 60, movimiento: 'seno', patrones: ['doble', 'apuntado'] }, { cadencia: 44, movimiento: 'seno', patrones: ['abanico', 'circular', 'coordinado'] }, { cadencia: 32, movimiento: 'rapido', patrones: ['laser', 'circular', 'abanico', 'rafaga'] }),
    recompensas: { puntos: 15000, premio: 'V', componentes: 1800, rendimiento: true },
    efectos: ['luz', 'humo', 'ondaExpansiva'], sonidos: ['presentacion', 'laser', 'avisoPesado', 'destruccion'],
    aparicion: 'al terminar el scroll del nivel 19', finalizacion: 'núcleo a 0; es el encuentro más exigente sin superar al jefe final',
  },
};

/** Niveles con minijefe de la etapa 13 (los que no tienen jefe principal). */
export const NIVEL_A_MINIJEFE = Object.fromEntries(Object.values(MINIJEFES13).map(d => [d.nivel, d.id]));

/** El minijefe experimental asignado a un nivel, o null en 5/10/15/20 y fuera de 1–19. */
export function minijefe13De(n) {
  return NIVEL_A_MINIJEFE[n] ?? null;
}

// Etapa 14: los jefes principales reutilizan las mismas fábricas de componentes y fases; no hay una segunda definición de estos tipos.
export { c as componente, f2 as fases2, f3 as fases3 };

/** Índice de fase a partir de la fracción de vida total restante (0 es la primera). */
export function faseDe(b, def) {
  const fraccion = Math.max(0, b.hp / b.hpMax);
  const i = def.fases.findIndex(f => fraccion > f.hasta);
  return i < 0 ? def.fases.length - 1 : i;
}
