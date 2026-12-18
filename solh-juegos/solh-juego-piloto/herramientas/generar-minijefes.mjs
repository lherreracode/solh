// Etapa 13: escribe definition.json y animations.json para los dieciséis minijefes y el atlas compartido de componentes.
// Los PNG se pintan después con `herramientas/pintar-minijefes.py`; los originales del ZIP no se tocan.
//   node herramientas/generar-minijefes.mjs
import { mkdir, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
import { MINIJEFES13, ESTADOS } from '../ui/piloto/minijefes.js';

const raiz = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui', 'piloto', 'sprites', 'minibosses');
const CELDA = 160; // 80 px lógicos a escala 2; cabe el minijefe más ancho (76).
const FUENTE = 'originals/referencias/minijefe-XX.png (recortes de referencia: fondo y efectos incorporados; no son sprites definitivos)';

/** Los estados con dos cuadros tienen una oscilación mínima (hélice/energía); el resto es un cuadro fijo. */
const cuadros = { esperando: 1, entrada: 2, presentacion: 2, combate: 2, transicionFase: 2, danoCritico: 2, derrota: 2, destruccion: 3, recompensa: 1, eliminacion: 1 };

async function json(ruta, datos) {
  await writeFile(ruta, JSON.stringify(datos, null, 2) + '\n');
}

for (const def of Object.values(MINIJEFES13)) {
  const carpeta = join(raiz, def.id);
  await mkdir(carpeta, { recursive: true });
  const animaciones = Object.fromEntries(ESTADOS.map(estado => [estado, {
    archivo: estado + '.png', fila: 0, cuadros: cuadros[estado], pasosPorCuadro: 8, ciclo: true,
  }]));
  await json(join(carpeta, 'animations.json'), {
    version: 1, fuente: FUENTE, generadoPor: 'herramientas/generar-minijefes.mjs + pintar-minijefes.py',
    celda: CELDA, ancla: [CELDA / 2, CELDA / 2], escalaDesdeFuente: 2, escalaDibujo: 1, animaciones,
  });
  await json(join(carpeta, 'definition.json'), {
    version: 1, id: def.id, nombre: def.nombre, nivel: def.nivel, capitulo: def.capitulo, tipo: def.tipo,
    etapa13: true, tamano: { w: def.w, h: def.h }, aviso: def.aviso, movimiento: def.movimiento,
    anclas: def.anclas, estados: ESTADOS, animaciones,
    componentes: def.componentes.map(c => ({ ...c, hitbox: { dx: c.dx, dy: c.dy, w: c.w, h: c.h } })),
    fases: def.fases, recompensas: def.recompensas, efectos: def.efectos, sonidos: def.sonidos,
    aparicion: def.aparicion, finalizacion: def.finalizacion, fuente: FUENTE,
  });
}

// Componentes reutilizables: el atlas compartido solo aporta formas; la simulación lleva la vida y los puntos de cada uno.
const shared = join(raiz, 'shared');
await mkdir(shared, { recursive: true });
const tipos = ['body', 'turrets', 'engines', 'components'];
const animacionesShared = Object.fromEntries(tipos.map(t => [t, { archivo: t + '.png', fila: 0, cuadros: 2, pasosPorCuadro: 8, ciclo: true }]));
await json(join(shared, 'animations.json'), {
  version: 1, fuente: 'dibujo procedural de la etapa 13', generadoPor: 'herramientas/generar-minijefes.mjs + pintar-minijefes.py',
  celda: 32, ancla: [16, 16], escalaDibujo: 1, animaciones: animacionesShared,
});
await json(join(shared, 'definition.json'), {
  version: 1, id: 'shared', piezas: tipos, estados: ['intacto', 'danado', 'destruido'],
  nota: 'Piezas reutilizables por todos los minijefes; el estado real lo guarda mundo.js en cada componente.',
});
console.log('Etapa 13: definiciones y animaciones escritas en ' + raiz);
