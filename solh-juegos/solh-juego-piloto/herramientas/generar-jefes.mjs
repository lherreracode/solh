// Etapa 14: escribe definition.json y animations.json para los cuatro jefes principales y el atlas compartido de componentes.
// Los PNG se pintan después con `herramientas/pintar-jefes.py`; los originales del ZIP se conservan sin modificar en `originals/`.
//   node herramientas/generar-jefes.mjs
import { mkdir, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
import { JEFES14, ESTADOS_JEFE } from '../ui/piloto/jefes.js';

const raiz = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui', 'piloto', 'sprites', 'bosses');
const CELDA = 224; // 112 px lógicos a escala 2; cabe la superfortaleza de 100 px con alas desplegadas.
const FUENTE = 'originals/poseidon.png | coloso.png | anubis.png | omega.png (referencias del ZIP: fondo y efectos incorporados; no son sprites definitivos)';

/** Cuadros por estado: oscilación mínima, nunca parpadeos agresivos; la destrucción y la transformación tienen más cuadros. */
const cuadros = {
  esperando: 1, advertencia: 2, entrada: 2, presentacion: 2, preparacion: 2, combate: 3, transicionFase: 2,
  transformacion: 3, danoCritico: 2, derrota: 2, destruccion: 4, recompensa: 1, finalizacionNivel: 2, eliminacion: 1,
};
/** Capas separadas además del PNG de estado (el dibujo compone escudo, núcleo y daño sobre la silueta). */
const CAPAS = ['casco', 'torretas', 'motores', 'nucleo', 'escudo', 'danos'];

async function json(ruta, datos) {
  await writeFile(ruta, JSON.stringify(datos, null, 2) + '\n');
}

for (const def of Object.values(JEFES14)) {
  const carpeta = join(raiz, def.id);
  await mkdir(carpeta, { recursive: true });
  const animaciones = Object.fromEntries(ESTADOS_JEFE.map(estado => [estado, {
    archivo: estado + '.png', fila: 0, cuadros: cuadros[estado], pasosPorCuadro: 8, ciclo: true,
  }]));
  for (const capa of CAPAS) animaciones['capa' + capa[0].toUpperCase() + capa.slice(1)] = {
    archivo: 'capa-' + capa + '.png', fila: 0, cuadros: capa === 'escudo' ? 2 : 1, pasosPorCuadro: 8, ciclo: true,
  };
  await json(join(carpeta, 'animations.json'), {
    version: 1, fuente: FUENTE, generadoPor: 'herramientas/generar-jefes.mjs + pintar-jefes.py',
    celda: CELDA, ancla: [CELDA / 2, CELDA / 2], escalaDesdeFuente: 2, escalaDibujo: 1,
    estados: ESTADOS_JEFE, capas: CAPAS, animaciones,
  });
  await json(join(carpeta, 'definition.json'), {
    version: 1, id: def.id, nombre: def.nombre, encuentro: def.encuentro, descripcion: def.descripcion,
    nivel: def.nivel, capitulo: def.capitulo, tipo: def.tipo, etapa14: true,
    tamano: { w: def.w, h: def.h }, aviso: def.aviso, movimiento: def.movimiento, velocidad: def.velocidad,
    anclas: def.anclas, estados: ESTADOS_JEFE, animaciones, capas: CAPAS,
    componentes: def.componentes.map(c => ({ ...c, hitbox: { dx: c.dx, dy: c.dy, w: c.w, h: c.h } })),
    puntosDebiles: def.puntosDebiles, fases: def.fases, transformaciones: def.transformaciones,
    escudo: def.escudo, eventos: def.eventos, musica: def.musica, sonidos: def.sonidos,
    efectos: def.efectos, recompensas: def.recompensas, aparicion: def.aparicion,
    finalizacion: def.finalizacion, destruccion: def.destruccion, fuente: FUENTE,
  });
}

// Piezas compartidas: la simulación lleva la vida, el blindaje y los puntos de cada una.
const shared = join(raiz, 'shared');
await mkdir(shared, { recursive: true });
const tipos = ['body', 'turrets', 'engines', 'components', 'core', 'shield'];
const animacionesShared = Object.fromEntries(tipos.map(t => [t, { archivo: t + '.png', fila: 0, cuadros: 2, pasosPorCuadro: 8, ciclo: true }]));
await json(join(shared, 'animations.json'), {
  version: 1, fuente: 'dibujo procedural de la etapa 14', generadoPor: 'herramientas/generar-jefes.mjs + pintar-jefes.py',
  celda: 32, ancla: [16, 16], escalaDibujo: 1, animaciones: animacionesShared,
});
await json(join(shared, 'definition.json'), {
  version: 1, id: 'shared', piezas: tipos, estados: ['intacto', 'blindado', 'danado', 'destruido'],
  nota: 'Piezas reutilizables por los cuatro jefes; el estado real lo guarda mundo.js en cada componente.',
});
console.log('Etapa 14: definiciones y animaciones escritas en ' + raiz);
