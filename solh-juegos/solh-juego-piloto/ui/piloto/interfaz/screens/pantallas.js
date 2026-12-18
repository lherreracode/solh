// Las 18 pantallas de la etapa 16. Cada pantalla es HTML real; el Canvas solo se usa para previsualizaciones.
// Los textos y las cifras salen del estado persistido o del juego real; lo que el motor no registra se marca «—».
import { PANTALLAS, CAPITULOS, NIVELES, MODOS, MEDALLAS, LOGROS, CATEGORIAS_MEDALLAS, AVIONES15, IDS_AVIONES, JEFES14, TEMAS } from '../datos.js';
import { h, boton, panel, tarjeta, indicador, barra, medalla, icono, selector, controlConfiguracion, pestanas, navegacion, vistaCanvas } from '../components/componentes.js';
import { nivelEstado, avionDesbloqueado, condicionAvion, resumenResultado, resumenEstadisticas, formatoPrecision, precisionDe } from '../progreso.js';
import { cargarHoja } from '../../sprites.js';
import { MINIJEFES13 } from '../../minijefes.js';
import { exportarEstado, importarEstado, borrarEstado } from '../estado.js';

const rutaAvion = id => new URL(`../../sprites/player/${AVIONES15[id]?.sprite ?? 'lh-classic'}/`, import.meta.url);
const urlOriginal = nombre => new URL(`../../sprites/interface/originals/${nombre}`, import.meta.url).href;

/** Dibuja una aeronave real de la hoja del juego en un Canvas con proporción fija. */
function vistaAvion(id, { escala = 2 } = {}) {
  const v = vistaCanvas({ ancho: 240, alto: 135, escala, clase: 'lh-vista--avion' });
  cargarHoja(rutaAvion(id)).then(hoja => {
    if (!hoja) return;
    const cuadro = hoja.lienzo('normal', hoja.def.animaciones.normal.usar?.[0] ?? 0);
    const tam = 112;
    v.ctx.drawImage(cuadro, (240 - tam) / 2, (135 - tam) / 2, tam, tam);
  });
  v.marco.setAttribute('role', 'img');
  v.marco.setAttribute('aria-label', `Vista previa de ${AVIONES15[id]?.nombre ?? id}`);
  return v.marco;
}

/** Previsualización de un nivel: colores reales del tema y geometría sencilla; nunca sustituye al motor. */
function vistaNivel(n) {
  const v = vistaCanvas({ ancho: 240, alto: 120, escala: 2 });
  const tema = TEMAS[Math.min(3, Math.floor((n - 1) / 5))];
  const c = v.ctx;
  c.fillStyle = tema.colores[0][0]; c.fillRect(0, 0, 240, 74);
  c.fillStyle = tema.colores[1][0]; c.fillRect(0, 74, 240, 46);
  c.fillStyle = tema.brillo; c.globalAlpha = .35;
  for (let i = 0; i < 6; i++) c.fillRect((i * 47 + n * 11) % 240, 16 + (i % 3) * 12, 26, 3);
  c.globalAlpha = 1;
  c.fillStyle = '#E9B83E'; c.font = 'bold 16px system-ui'; c.fillText(String(n).padStart(2, '0'), 10, 24);
  v.marco.setAttribute('role', 'img');
  v.marco.setAttribute('aria-label', `Vista previa del nivel ${n}: ${NIVELES[n - 1].nombre}`);
  return v.marco;
}

function cabecera(ctx, titulo, subtitulo = '', { volver = true, icono: ico = null } = {}) {
  const n = h('header', { class: 'lh-cabecera' });
  const marca = h('div', { class: 'lh-marca' });
  if (ico) marca.append(icono(ico, 26));
  const texto = h('div', {}, h('h1', { class: 'lh-titulo', texto: titulo, tabIndex: -1, dataset: { autofocus: true } }));
  if (subtitulo) texto.append(h('small', { texto: subtitulo }));
  marca.append(texto);
  n.append(marca);
  if (volver) n.append(boton({ etiqueta: 'Volver', icono: 'atras', variante: 'secundario' }, () => ctx.volver()));
  return n;
}

function pie(ctx, botones = []) {
  return h('footer', { class: 'lh-fila' }, ...botones);
}

function pantalla(ctx, id, titulo, subtitulo, contenido, { tipo = null, opciones = {} } = {}) {
  const n = h('section', {
    class: 'lh-pantalla', dataset: { tipo: tipo ?? id, pantalla: id }, role: 'region',
    aria: { label: titulo }, tabIndex: -1,
  });
  n.append(cabecera(ctx, titulo, subtitulo, opciones));
  n.append(...[].concat(contenido).filter(Boolean));
  return n;
}

/** Navegación común de los menús: aparece en todas las pantallas no lúdicas. */
function migas(ctx, id) {
  const items = [
    { id: 'menu', nombre: 'Menú' }, { id: 'hangar', nombre: 'Hangar' }, { id: 'mapa', nombre: 'Mapa' },
    { id: 'medallas', nombre: 'Medallas' }, { id: 'records', nombre: 'Récords' }, { id: 'logros', nombre: 'Logros' },
    { id: 'estadisticas', nombre: 'Estadísticas' }, { id: 'configuracion', nombre: 'Ajustes' },
  ];
  return navegacion(items, id, destino => ctx.ir(destino));
}

const P = {};

// 01 — Splash: solo presentación y carga; no inicia ninguna simulación.
P.splash = ctx => {
  const n = h('section', { class: 'lh-pantalla lh-splash', dataset: { tipo: 'splash', pantalla: 'splash' }, role: 'region', aria: { label: 'Presentación' } });
  n.append(vistaAvion('lh-classic'));
  n.append(h('h1', { class: 'lh-titulo', texto: 'LH Piloto 2.0', tabIndex: -1, dataset: { autofocus: true } }));
  n.append(h('p', { texto: 'La travesía continúa. veinte misiones, seis aeronaves y un solo cielo.' }));
  const b = barra({ etiqueta: 'Preparando interfaz', valor: 100, max: 100, texto: 'Listo' });
  b.classList.add('lh-splash__carga');
  n.append(b);
  n.append(boton({ etiqueta: 'Entrar en el menú', variante: 'principal', icono: 'avion' }, () => ctx.ir('menu')));
  n.append(h('small', { texto: 'Pulsa Entrar para comenzar.' }));
  return n;
};

// 02 — Menú principal.
P.menu = ctx => {
  const e = ctx.estado;
  const entrada = [
    { id: 'modo', etiqueta: 'Nueva partida', icono: 'avion', principal: true },
    { id: 'mapa', etiqueta: 'Mapa de campaña', icono: 'diana' },
    { id: 'hangar', etiqueta: 'Hangar', icono: 'tropa' },
    { id: 'jefes', etiqueta: 'Jefes', icono: 'jefe' },
    { id: 'medallas', etiqueta: 'Medallas', icono: 'medalla' },
    { id: 'records', etiqueta: 'Récords', icono: 'reloj' },
    { id: 'logros', etiqueta: 'Logros', icono: 'estrella' },
    { id: 'estadisticas', etiqueta: 'Estadísticas', icono: 'ojo' },
    { id: 'configuracion', etiqueta: 'Configuración', icono: 'engranaje' },
  ];
  const accesos = entrada.map(x => {
    const b = boton({ etiqueta: x.etiqueta, variante: x.principal ? 'principal' : 'menu', icono: x.icono }, () => ctx.ir(x.id));
    if (!x.principal) b.classList.add('lh-menu-mosaico__item');
    return b;
  });
  const continuar = boton({ etiqueta: 'Continuar campaña', variante: 'secundario' }, () => {
    ctx.elegirModo('campaña');
    ctx.empezar(Math.min(20, e.progreso.nivelMax));
  });
  const opciones = h('nav', { class: 'lh-menu-opciones', aria: { label: 'Opciones del menú' } },
    h('div', { class: 'lh-menu-jugar' }, accesos[0], continuar),
    h('div', { class: 'lh-menu-mosaico' }, ...accesos.slice(1)));
  const lateral = panel('Estado del piloto',
    indicador(`Nivel máximo: ${e.progreso.nivelMax}`, { icono: 'diana' }),
    indicador(`Aeronave: ${AVIONES15[e.flota.seleccionado]?.nombre ?? 'LH-01 Classic'}`, { icono: 'avion' }),
    indicador(`${(e.progreso.completados ?? []).length} de 20 misiones`, { icono: 'medalla' }),
    h('p', { class: 'lh-texto-suave', texto: 'Seis modos: Campaña, Arcade, Supervivencia, Boss Rush, Contrarreloj y Entrenamiento.' }));
  return pantalla(ctx, 'menu', 'LH Piloto', 'Menú principal', [
    h('div', { class: 'lh-menu-fondo', aria: { hidden: true } }),
    h('div', { class: 'lh-menu' }, opciones, h('aside', { class: 'lh-bloque' }, portada(e), lateral)),
  ], { opciones: { volver: false } });
};

/** Portada del menú: el fondo real de la próxima misión de la campaña, con la aeronave elegida encima. */
function portada(e) {
  const n = Math.max(1, Math.min(20, e.progreso.nivelMax));
  const carpeta = n <= 5 ? 'maritime' : n <= 10 ? 'jungle' : n <= 15 ? 'desert' : 'night';
  const fondo = new URL(`../../sprites/scenarios/${carpeta}/level-${String(n).padStart(2, '0')}/background.png`, import.meta.url).href;
  const nivel = NIVELES[n - 1];
  return h('figure', { class: 'lh-portada', style: { backgroundImage: `url("${fondo}")` } },
    vistaAvion(e.flota.seleccionado),
    h('figcaption', {},
      h('small', { texto: `Próxima misión · Capítulo ${nivel.capitulo}` }),
      h('strong', { texto: `${String(n).padStart(2, '0')} · ${nivel.nombre}` })));
}

// 03 — Hangar: seis aeronaves reales, con sprite real y condiciones reales.
P.hangar = ctx => {
  const aviones = IDS_AVIONES.map(id => {
    const def = AVIONES15[id], disp = avionDesbloqueado(id, ctx.estado.flota);
    const cond = condicionAvion(id, ctx.estado.flota, ctx.estado.progreso);
    const tar = tarjeta({
      titulo: def.nombre, texto: def.descripcion,
      seleccionada: ctx.estado.flota.seleccionado === id, bloqueada: !disp,
      insignia: h('span', { texto: disp ? 'Disponible' : `Bloqueada · ${cond.texto}` }),
      aria: { label: `${def.nombre}. ${disp ? 'Disponible' : cond.texto}` },
    }, () => disp ? ctx.seleccionarAvion(id) : ctx.ir('bloqueados', { avion: id }));
    const vista = vistaAvion(id);
    vista.setAttribute('aria-hidden', 'true');
    tar.prepend(vista);
    return tar;
  });
  const seleccionado = ctx.estado.flota.seleccionado in AVIONES15 ? ctx.estado.flota.seleccionado : 'lh-classic';
  const def = AVIONES15[seleccionado];
  const ficha = panel(def.nombre,
    vistaAvion(seleccionado),
    h('p', { texto: def.descripcion }),
    barra({ etiqueta: 'Velocidad', valor: def.vel, max: 2.1 }),
    barra({ etiqueta: 'Ataque', valor: def.ataque, max: 10 }),
    barra({ etiqueta: 'Manejo', valor: def.manejo, max: 18 }),
    barra({ etiqueta: 'Defensa', valor: def.defensa, max: 2 }),
    indicador(def.habilidad ? `Habilidad: ${def.habilidad.nombre}` : 'Sin habilidad especial', { icono: 'estrella' }),
    boton({ etiqueta: 'Usar esta aeronave', variante: 'principal', deshabilitado: !avionDesbloqueado(seleccionado, ctx.estado.flota) }, () => ctx.seleccionarAvion(seleccionado)));
  return pantalla(ctx, 'hangar', 'Hangar', 'Seis aeronaves. Sin compras: se desbloquean jugando.', [
    migas(ctx, 'hangar'),
    h('div', { class: 'lh-rejilla-dos' }, h('div', { class: 'lh-rejilla' }, ...aviones), h('aside', { class: 'lh-lateral' }, ficha)),
  ]);
};

// 04 — Bloqueados: condiciones reales y progreso, sin atajos de desbloqueo.
P.bloqueados = ctx => {
  const tarjetas = IDS_AVIONES.filter(id => !avionDesbloqueado(id, ctx.estado.flota)).map(id => {
    const def = AVIONES15[id], cond = condicionAvion(id, ctx.estado.flota, ctx.estado.progreso);
    return panel(def.nombre,
      h('div', { class: 'lh-fila' }, icono('candado', 20), h('strong', { texto: cond.texto })),
      barra({ etiqueta: 'Progreso de desbloqueo', valor: cond.progreso, max: 100 }),
      h('small', { texto: def.descripcion }));
  });
  const nivelesBloqueados = NIVELES.filter(n => nivelEstado(n.n, ctx.estado.progreso) === 'bloqueado');
  return pantalla(ctx, 'bloqueados', 'Contenido bloqueado', 'Desbloqueos por progreso real; nunca mediante compras.', [
    tarjetas.length ? h('div', { class: 'lh-rejilla' }, ...tarjetas) : indicador('Todas las aeronaves están desbloqueadas.', { icono: 'medalla' }),
    panel('Misiones pendientes', h('p', { texto: `${nivelesBloqueados.length} de 20 niveles siguen bloqueados.` }),
      h('div', { class: 'lh-fila' }, ...nivelesBloqueados.slice(0, 6).map(n =>
        indicador(`${n.n}. ${n.nombre}`, { icono: 'candado' })))),
  ]);
};

// 05 — Modos: seis modos con partida real. Boss Rush empieza directo; los demás piden el nivel en el mapa.
P.modo = ctx => {
  const tarjetas = MODOS.map(m => tarjeta({
    titulo: m.nombre, texto: m.descripcion, bloqueada: !m.implementado,
    insignia: indicador(ctx.sesion.modo === m.id ? 'Elegido' : m.implementado ? 'Disponible' : 'No disponible', { icono: m.implementado ? 'avion' : 'candado' }),
    aria: { label: `${m.nombre}. ${m.implementado ? 'Disponible' : 'No disponible'}` },
  }, () => {
    if (!ctx.elegirModo(m.id)) { ctx.avisar(`${m.nombre} no está disponible.`, { tipo: 'info' }); return; }
    if (m.id === 'boss-rush') ctx.empezar(); else ctx.ir('mapa');
  }));
  return pantalla(ctx, 'modo', 'Selecciona modo', 'Elige cómo jugar. Cada modo guarda sus propios récords.', [
    h('div', { class: 'lh-rejilla' }, ...tarjetas),
  ]);
};

// 06 — Mapa de campaña: veinte niveles y cuatro capítulos reales.
P.mapa = ctx => {
  const capitulos = CAPITULOS.map(cap => {
    const botones = cap.niveles.map(n => {
      const def = NIVELES[n - 1], estado = nivelEstado(n, ctx.estado.progreso);
      const b = h('button', {
        type: 'button', class: 'lh-nivel', dataset: { estado },
        aria: { label: `Nivel ${n}: ${def.nombre}. ${estado}`, disabled: estado === 'bloqueado' },
      }, h('span', { class: 'lh-nivel__num', texto: String(n).padStart(2, '0') }),
        h('span', { class: 'lh-nivel__nombre', texto: def.nombre }),
        icono(estado === 'completado' ? 'medalla' : estado === 'bloqueado' ? 'candado' : 'avion', 13));
      if (estado !== 'bloqueado') b.addEventListener('click', () => ctx.ir('mision', { nivel: n }));
      return b;
    });
    return panel(`Capítulo ${cap.id} · ${cap.nombre}`, ...botones);
  });
  return pantalla(ctx, 'mapa', 'Mapa de campaña', 'Los niveles se desbloquean al completar el anterior.', [
    migas(ctx, 'mapa'),
    h('div', { class: 'lh-mapa' }, ...capitulos),
  ]);
};

// 07 — Misión: previa del nivel, enemigos del guion y jefe/minijefe reales.
P.mision = ctx => {
  const n = Math.max(1, Math.min(20, Number(ctx.datos.nivel) || ctx.sesion.nivel || 1));
  const def = NIVELES[n - 1];
  const enemigos = ctx.enemigosPrevistos(n);
  const lista = enemigos.length
    ? h('ul', {}, ...enemigos.map(x => h('li', { texto: `${x.cantidad} × ${x.tipo}` })))
    : h('p', { class: 'lh-texto-suave', texto: 'El guion de este nivel usa el generador determinista.' });
  const jefe = def.jefe
    ? panel('Jefe principal', indicador(def.nombreJefe, { icono: 'jefe' }), h('p', { texto: `Fase final del capítulo ${def.capitulo}.` }),
      boton({ etiqueta: 'Ver ficha del jefe', variante: 'secundario' }, () => ctx.ir('jefes', { nivel: n })))
    : (def.minijefe || def.minijefe13)
      ? panel('Minijefe', indicador(ctx.minijefeDeNivel(n) ?? 'Desconocido', { icono: 'tropa' }),
        h('small', { texto: def.minijefe13 ? 'Minijefe nuevo de la 2.0 (con ?clasico no aparece).' : 'Minijefe de la campaña original.' }))
      : panel('Sin jefe', h('p', { texto: 'Este nivel termina al completar el recorrido.' }));
  return pantalla(ctx, 'mision', `Misión ${n}: ${def.nombre}`, `Capítulo ${def.capitulo} · ${def.tema}`, [
    h('div', { class: 'lh-rejilla-dos' },
      panel('Objetivos', h('ul', {}, ...ctx.objetivosDe(n).map(x => h('li', { texto: x }))),
        h('p', { texto: 'Aeronave seleccionada: ' + AVIONES15[ctx.estado.flota.seleccionado]?.nombre }),
        boton({ etiqueta: 'Comenzar misión', variante: 'principal', icono: 'avion' }, () => ctx.empezar(n)),
        boton({ etiqueta: 'Volver al mapa', variante: 'secundario' }, () => ctx.ir('mapa'))),
      h('aside', { class: 'lh-lateral' }, vistaNivel(n), panel('Enemigos previstos', lista), jefe)),
  ], { opciones: { volver: false } });
};

// 08 — HUD: marcadores HTML sobre el Canvas; se actualizan sin reconstruir toda la pantalla.
P.hud = ctx => {
  const n = h('section', { class: 'lh-pantalla', dataset: { tipo: 'hud', pantalla: 'hud' }, role: 'region', aria: { label: 'Indicadores de vuelo' } });
  n.append(h('h1', {
    class: 'lh-sr', texto: 'Indicadores de vuelo', tabIndex: -1, dataset: { autofocus: true },
    style: { position: 'absolute', width: '1px', height: '1px', overflow: 'hidden', clipPath: 'inset(50%)', whiteSpace: 'nowrap' },
  }));
  n.append(h('div', { class: 'lh-capa', aria: { hidden: true } }, ctx.sesion.marco));
  // Puntos, vidas, nivel, rizos y habilidad ya los dibuja el lienzo: aquí quedan para lectores de pantalla, sin repetirlos a la vista.
  const lector = h('div', { class: 'lh-solo-lector' },
    indicador('Puntos 0', { tipo: 'puntos' }),
    indicador('Vidas 3', { tipo: 'vidas' }),
    indicador('Nivel 1', { tipo: 'nivel' }),
    indicador('Rizos 3', { tipo: 'rizos' }),
    indicador('Escudo inactivo', { tipo: 'escudo' }),
    indicador('Habilidad —', { tipo: 'hab' }));
  const arriba = h('div', { class: 'lh-hud__fila' },
    h('div', { class: 'lh-hud__col' }),
    h('div', { class: 'lh-hud__col' },
      indicador('', { tipo: 'fase' }),
      indicador('', { tipo: 'modo' }),
      boton({ etiqueta: 'Pausa', icono: 'pausa', variante: 'icono', aria: { label: 'Pausar partida' } }, () => ctx.ir('pausa'))));
  const abajo = h('div', { class: 'lh-hud__abajo' });
  n.append(h('div', { class: 'lh-hud' }, lector, arriba, abajo));
  return n;
};

// 09 — Jefes: galería real y, durante el combate, barra de componentes.
P.jefes = ctx => {
  const jefes = Object.values(JEFES14).map(j => panel(j.nombre,
    indicador(j.encuentro, { icono: 'jefe' }),
    h('p', { class: 'lh-texto-suave', texto: `Nivel ${j.nivel} · ${Object.keys(j.fases ?? {}).length} fases` }),
    barra({ etiqueta: 'Vida', valor: ctx.sesion.jefe?.id === j.id ? (ctx.sesion.jefe.hp ?? 0) : 0, max: j.hp ?? 100 })));
  const minis = Object.values(MINIJEFES13).slice(0, 6).map(m => indicador(`${m.nombre} · nivel ${m.nivel}`, { icono: 'tropa' }));
  return pantalla(ctx, 'jefes', 'Jefes y minijefes', 'Datos reales de las etapas 13 y 14.', [
    h('div', { class: 'lh-rejilla' }, ...jefes),
    panel('Minijefes opt-in', h('div', { class: 'lh-fila' }, ...minis),
      h('small', { texto: 'Los minijefes nuevos aparecen siempre, salvo en el modo clásico (?clasico).' })),
  ]);
};

// 10 — Pausa: la simulación ya está detenida por el navegador al entrar aquí.
P.pausa = ctx => pantalla(ctx, 'pausa', 'Partida en pausa', 'La simulación está detenida; no avanza ningún paso.', [
  panel(ctx.sesion.juego ? `Nivel ${ctx.sesion.juego.nivel} · ${ctx.sesion.juego.fase}` : 'Sin partida activa',
    h('p', { texto: 'Puedes reanudar, reiniciar el nivel o volver al menú principal.' })),
  h('div', { class: 'lh-fila' },
    boton({ etiqueta: 'Reanudar', variante: 'principal', icono: 'avion' }, () => ctx.reanudar()),
    boton({ etiqueta: 'Reiniciar nivel', variante: 'secundario' }, () => ctx.empezar(ctx.sesion.nivel)),
    boton({ etiqueta: 'Configuración', variante: 'secundario', icono: 'engranaje' }, () => ctx.ir('configuracion')),
    boton({ etiqueta: 'Salir al menú', variante: 'peligro' }, () => ctx.salirPartida())),
], { tipo: 'pausa' });

// 11 — Resultados: datos del motor y precisiones ausentes marcadas como «—».
P.resultados = ctx => {
  const r = ctx.sesion.ultimoResultado ?? {};
  const filas = resumenResultado(r);
  const tabla = h('table', { class: 'lh-tabla' }, h('caption', { texto: 'Resultado de la misión' }),
    h('thead', {}, h('tr', {}, h('th', { texto: 'Dato' }), h('th', { texto: 'Valor' }))),
    h('tbody', {}, ...filas.map(([k, v]) => h('tr', {}, h('th', { texto: k, scope: 'row' }), h('td', { texto: String(v) })))));
  const ganadas = MEDALLAS.filter(m => (ctx.estado.medallas[r.nivel] ?? []).includes(m.id));
  return pantalla(ctx, 'resultados', r.fase === 'victoria' ? 'Misión completada' : 'Fin de la misión', `Nivel ${r.nivel ?? 1} · ${r.avion ?? 'lh-classic'}`, [
    h('div', { class: 'lh-rejilla-dos' },
      panel('Resumen', tabla, ctx.sesion.nuevoRecord ? indicador('Nuevo récord', { icono: 'estrella' }) : null),
      h('aside', { class: 'lh-lateral' }, panel('Medallas obtenidas',
        ganadas.length ? h('div', { class: 'lh-fila' }, ...ganadas.map(m => medalla(m.id, m.nombre, m.categoria, true))) : h('p', { texto: 'Ninguna medalla en esta misión.' })))),
    h('div', { class: 'lh-fila' },
      boton({ etiqueta: 'Repetir nivel', variante: 'secundario' }, () => ctx.empezar(r.nivel ?? 1)),
      boton({ etiqueta: 'Siguiente nivel', variante: 'principal', icono: 'avion', deshabilitado: !ctx.siguienteNivel(r.nivel) }, () => ctx.empezar(ctx.siguienteNivel(r.nivel))),
      boton({ etiqueta: 'Menú principal' }, () => ctx.salirPartida())),
  ]);
};

// 12 — Medallas por nivel y categoría.
P.medallas = ctx => {
  const categorias = h('div', { class: 'lh-fila' }, ...CATEGORIAS_MEDALLAS.map(c => medalla(c.id, c.nombre, c.id, true)));
  const filas = NIVELES.map(n => {
    const ganadas = ctx.estado.medallas[n.n] ?? [];
    return h('tr', {}, h('th', { texto: `${n.n}. ${n.nombre}`, scope: 'row' }),
      h('td', {}, ...MEDALLAS.map(m => medalla(m.id, m.nombre, m.categoria, ganadas.includes(m.id)))));
  });
  return pantalla(ctx, 'medallas', 'Medallas', 'Cuatro categorías; sus condiciones se evalúan con datos reales de cada misión.', [
    migas(ctx, 'medallas'), categorias,
    h('div', { class: 'lh-desplazable' }, h('table', { class: 'lh-tabla' },
      h('thead', {}, h('tr', {}, h('th', { texto: 'Nivel' }), h('th', { texto: 'Medallas' }))), h('tbody', {}, ...filas))),
    panel('Condiciones', ...MEDALLAS.map(m => h('p', { texto: `${m.nombre}: ${m.descripcion}` }))),
  ]);
};

// 13 — Derrota.
P.gameover = ctx => {
  const r = ctx.sesion.ultimoResultado ?? {};
  return pantalla(ctx, 'gameover', 'Partida terminada', 'Vidas agotadas en el nivel ' + (r.nivel ?? 1), [
    panel('Resumen', h('p', { texto: `Puntos: ${r.puntos ?? 0} · Enemigos: ${r.derribados ?? 0} · Precisión: ${formatoPrecision(r.precision)}` })),
    h('div', { class: 'lh-fila' },
      boton({ etiqueta: 'Reintentar', variante: 'principal', icono: 'avion' }, () => ctx.empezar(r.nivel ?? 1)),
      boton({ etiqueta: 'Menú principal', variante: 'secundario' }, () => ctx.salirPartida())),
  ], { tipo: 'gameover' });
};

// 14 — Victoria de campaña.
P.victoria = ctx => {
  const r = ctx.sesion.ultimoResultado ?? {};
  return pantalla(ctx, 'victoria', 'Campaña completada', 'Los veinte niveles y sus cuatro jefes han caído.', [
    vistaAvion(ctx.estado.flota.seleccionado),
    panel('Balance final', h('p', { texto: `Puntos: ${r.puntos ?? 0} · Enemigos: ${r.derribados ?? 0} · Vidas: ${r.vidas ?? 0}` }),
      indicador(`${(ctx.estado.progreso.completados ?? []).length} de 20 misiones`, { icono: 'medalla' })),
    h('div', { class: 'lh-fila' },
      boton({ etiqueta: 'Ver récords', variante: 'secundario' }, () => ctx.ir('records')),
      boton({ etiqueta: 'Menú principal', variante: 'principal' }, () => ctx.salirPartida())),
  ], { tipo: 'victoria' });
};

// 15 — Récords: fecha, nivel, avión, modo y dificultad reales.
P.records = ctx => {
  const rs = [...ctx.estado.recordes].sort((a, b) => b.puntos - a.puntos).slice(0, 40);
  const tabla = h('table', { class: 'lh-tabla' },
    h('caption', { texto: 'Récords guardados' }),
    h('thead', {}, h('tr', {}, ...['Puntos', 'Nivel', 'Aeronave', 'Modo', 'Dificultad', 'Fecha'].map(x => h('th', { texto: x })))),
    h('tbody', {}, ...(rs.length ? rs.map(r => h('tr', {},
      h('td', { texto: r.puntos.toLocaleString('es') }), h('td', { texto: String(r.nivel) }),
      h('td', { texto: AVIONES15[r.avion]?.nombre ?? r.avion }), h('td', { texto: r.modo }),
      h('td', { texto: r.dificultad }), h('td', { texto: r.fecha.slice(0, 10) }))) :
      [h('tr', {}, h('td', { texto: 'Sin récords todavía.', colspan: 6 }))])));
  return pantalla(ctx, 'records', 'Récords', 'Una entrada por partida: nivel, aeronave, modo, fecha y dificultad.', [migas(ctx, 'records'), h('div', { class: 'lh-desplazable' }, tabla)]);
};

// 16 — Logros: id, descripción, condición, progreso, icono y fecha.
P.logros = ctx => {
  const tarjetas = LOGROS.map(l => {
    const x = ctx.estado.logros[l.id] ?? { progreso: 0, fecha: null };
    return panel(l.nombre,
      h('div', { class: 'lh-fila' }, icono(l.icono ?? 'estrella', 20), h('small', { texto: l.id })),
      h('p', { texto: l.descripcion }),
      barra({ etiqueta: 'Progreso', valor: Math.round((x.progreso ?? 0) * 100), max: 100 }),
      indicador(x.fecha ? `Obtenido el ${x.fecha.slice(0, 10)}` : 'Pendiente', { icono: x.fecha ? 'medalla' : 'candado' }));
  });
  return pantalla(ctx, 'logros', 'Logros', 'Se evalúan con eventos y contadores reales del motor.', [migas(ctx, 'logros'), h('div', { class: 'lh-rejilla' }, ...tarjetas)]);
};

// 17 — Estadísticas: solo datos reales; lo no registrado aparece como «—».
P.estadisticas = ctx => {
  const filas = resumenEstadisticas(ctx.estado, ctx.sesion.ultimoResultado);
  return pantalla(ctx, 'estadisticas', 'Estadísticas', 'Precisión «—» cuando el motor no registra disparos e impactos.', [
    migas(ctx, 'estadisticas'),
    panel('Trayectoria', h('table', { class: 'lh-tabla' },
      h('thead', {}, h('tr', {}, h('th', { texto: 'Dato' }), h('th', { texto: 'Valor' }))),
      h('tbody', {}, ...filas.map(f => h('tr', {}, h('th', { texto: f.etiqueta, scope: 'row' }), h('td', { texto: String(f.valor) })))))),
    h('small', { texto: 'El motor de LH Piloto registra derribos, puntos, vidas, nivel, fase y bonificación; no contabiliza disparos ni impactos por diseño.' }),
  ]);
};

// 18 — Configuración: pestañas, guardado, exportar/importar y borrado con confirmación.
P.configuracion = ctx => {
  const e = ctx.estado, a = e.ajustes;
  const id = n => 'lh-ajuste-' + n;
  const cambio = (grupo, clave, valor) => ctx.cambiarAjuste(grupo, clave, valor);
  const graficos = panel('Gráficos',
    controlConfiguracion({ etiqueta: 'Modo', tipo: 'select', id: id('modo'), valor: a.graficos.modo, opciones: [{ valor: 'clasico', etiqueta: 'Clásico' }, { valor: 'mejorado', etiqueta: 'Mejorado' }], onChange: v => cambio('graficos', 'modo', v) }),
    controlConfiguracion({ etiqueta: 'Escala', tipo: 'select', id: id('escala'), valor: String(a.graficos.escala), opciones: [{ valor: '1', etiqueta: '1× (240×320)' }, { valor: '2', etiqueta: '2× (480×640)' }], onChange: v => cambio('graficos', 'escala', Number(v)) }),
    controlConfiguracion({ etiqueta: 'Calidad', tipo: 'select', id: id('calidad'), valor: a.graficos.calidad, opciones: ['bajo', 'medio', 'alto', 'ultra'].map(v => ({ valor: v, etiqueta: v })), onChange: v => cambio('graficos', 'calidad', v) }),
    ...['particulas', 'sombras', 'iluminacion', 'reflejos', 'lluvia', 'tormentas', 'vibracion', 'fps'].map(k =>
      controlConfiguracion({ etiqueta: k, tipo: 'bool', id: id(k), valor: a.graficos[k], onChange: v => cambio('graficos', k, v) })));
  const audio = panel('Audio',
    ...['general', 'musica', 'efectos', 'ambiente', 'interfaz'].map(k =>
      controlConfiguracion({ etiqueta: k, tipo: 'range', id: id('audio-' + k), valor: a.audio[k], onChange: v => cambio('audio', k, v) })),
    controlConfiguracion({ etiqueta: 'Silenciado', tipo: 'bool', id: id('mudo'), valor: a.audio.mudo, onChange: v => cambio('audio', 'mudo', v) }));
  const controles = panel('Controles',
    ...Object.entries(a.controles).map(([k, v]) => controlConfiguracion({ etiqueta: `${k} (pulsa una tecla)`, tipo: 'tecla', id: id('tecla-' + k), valor: v, onChange: x => cambio('controles', k, x) })),
    boton({ etiqueta: 'Restaurar controles originales', variante: 'secundario' }, () => ctx.restaurarControles()));
  const accesibilidad = panel('Accesibilidad',
    ...Object.entries(a.accesibilidad).map(([k, v]) => controlConfiguracion({ etiqueta: k, tipo: 'bool', id: id('acces-' + k), valor: v, onChange: x => cambio('accesibilidad', k, x) })));
  const archivo = h('input', { type: 'file', accept: 'application/json,.json', id: id('importar') });
  const datos = panel('Progreso',
    h('p', { class: 'lh-texto-suave', texto: 'Esquema v1. La exportación es JSON local; la importación valida y fusiona sin ejecutar datos.' }),
    h('div', { class: 'lh-fila' },
      boton({ etiqueta: 'Exportar', icono: 'guardar' }, () => ctx.exportar()),
      h('label', { class: 'lh-selector', for: archivo.id }, document.createTextNode('Importar progreso'), archivo),
      boton({ etiqueta: 'Importar', variante: 'secundario' }, async () => {
        const f = archivo.files?.[0];
        if (f) ctx.importar(await f.text());
        else ctx.avisar('Selecciona un archivo primero.', { tipo: 'error' });
      }),
      boton({ etiqueta: 'Borrar progreso', variante: 'peligro' }, () => ctx.borrar())));
  const contenedor = h('div', {});
  const items = [{ id: 'graficos', nombre: 'Gráficos' }, { id: 'audio', nombre: 'Audio' }, { id: 'controles', nombre: 'Controles' }, { id: 'accesibilidad', nombre: 'Accesibilidad' }, { id: 'datos', nombre: 'Datos' }];
  const secciones = { graficos, audio, controles, accesibilidad, datos };
  function mostrar(which) {
    contenedor.replaceChildren(secciones[which]);
    for (const item of items) contenedor.querySelector(`#lh-panel-${item.id}`)?.setAttribute('hidden', '');
  }
  const n = pantalla(ctx, 'configuracion', 'Configuración', 'Los cambios se guardan en el esquema v1 de la interfaz.', [
    migas(ctx, 'configuracion'),
    pestanas({ items, activa: 'graficos', onCambiar: mostrar }),
    contenedor,
  ]);
  for (const item of items) {
    secciones[item.id].id = `lh-panel-${item.id}`;
    secciones[item.id].setAttribute('role', 'tabpanel');
    secciones[item.id].setAttribute('aria-labelledby', `lh-pestana-${item.id}`);
  }
  mostrar('graficos');
  return n;
};

export const PANTALLAS_RENDER = Object.freeze(P);
export const IDS_RENDERIZADOS = Object.keys(P);
export { PANTALLAS, vistaAvion, vistaNivel, exportarEstado, importarEstado, borrarEstado, precisionDe };
