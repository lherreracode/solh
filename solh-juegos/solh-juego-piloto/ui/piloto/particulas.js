// LH Piloto: las partículas de las etapas 1 a 6 ahora son parte del motor central de efectos (efectos.js, etapa 7). Este módulo queda por
// compatibilidad: `crearParticulas(perfil)` es el mismo motor, con la misma API (explosion, fragmentos, humo, impacto, estela, avanzar, dibujar).
export { crearEfectos as crearParticulas, PERFILES, PERFILES_GRAFICOS } from './efectos.js';
