import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { fotogramaSuperficie } from '/apps/piloto/piloto/dibujoSuperficie.js';
import { crearJuego } from '/apps/piloto/piloto/mundo.js';
import { ESTADOS_SUBMARINO, SUPERFICIE, cabe, submarinoVulnerable } from '/apps/piloto/piloto/superficie.js';
import { cargarEscenarios, cargarSuperficie } from '/apps/piloto/piloto/sprites.js';

const base = new URL('/apps/piloto/piloto/sprites/', location.origin);
const [superficie, mar, noche] = await Promise.all([
  cargarSuperficie(new URL('enemies/', base)),
  cargarEscenarios(new URL('scenarios/maritime/', base)),
  cargarEscenarios(new URL('scenarios/night/', base), [16, 17, 18, 19, 20],
    ['water', 'waves', 'foam', 'clouds', 'rain', 'lightning', 'reflections', 'lights', 'buildings', 'hangars', 'radar', 'platforms', 'decorations'], 'noche_'),
]);
const hojas = { superficie, escenarios: { fondos: { ...mar.fondos, ...noche.fondos }, comunes: { ...mar.comunes, ...noche.comunes } } };
const tipos = ['lancha', 'torpedera', 'corbeta', 'submarino', 'destructor', 'crucero'];
const nombres = new Map(Object.entries(SUPERFICIE).filter(([, s]) => s.categoria === 'agua'));
const casos = ['día', 'noche', 'tormenta', 'babor', 'estribor', 'impacto babor', 'impacto estribor', 'impacto centro',
  'daño', 'crítico', 'propulsión', 'destrucción', 'hundimiento'];
const obj = (tipo, extras = {}) => {
  const sup = nombres.get(tipo), x = 120, y = 200;
  return { tipo, sup, x, y, px: x, py: y, w: sup.w, h: sup.h, hp: sup.hp, hpMax: sup.hp,
    rumbo: Math.PI / 2, angs: sup.torretas.map(() => Math.PI / 2), t: 0,
    ...(tipo === 'submarino' ? { sub: { estado: 'superficie', t: 0 } } : {}), ...extras };
};
const firmasNuevas = new Set();
let validados = 0;
function contarNuevo(d, px) {
  if (!d.archivo?.startsWith('ampliacion-')) return;
  const firma = Array.from(px).join(',');
  if (firmasNuevas.has(firma)) throw Error('Cuadro de ampliación duplicado');
  firmasNuevas.add(firma);
}
for (const tipo of tipos) {
  const barco = obj(tipo), hoja = superficie[barco.sup.hoja];
  if (!hoja) throw Error('No cargó el atlas de ' + tipo);
  const A = hoja.def.animaciones;
  for (const [anim, d] of Object.entries(A)) for (const i of d.usar) {
    const c = hoja.lienzo(anim, i), px = c.getContext('2d').getImageData(0, 0, c.width, c.height).data;
    let visibles = 0, minX = c.width, maxX = -1, minY = c.height, maxY = -1;
    for (let k = 3; k < px.length; k += 4) {
      if (px[k] === 255) {
        visibles++;
        const x = (k >> 2) % c.width, y = Math.floor((k >> 2) / c.width);
        minX = Math.min(minX, x); maxX = Math.max(maxX, x);
        minY = Math.min(minY, y); maxY = Math.max(maxY, y);
      }
      else if (px[k] !== 0) throw Error(tipo + '/' + anim + '/' + i + ': alfa parcial');
    }
    if (!visibles) throw Error(tipo + '/' + anim + '/' + i + ': cuadro vacío o fuera de atlas');
    contarNuevo(d, px);
    if (tipo !== 'destructor' && ['normal','izquierda','derecha','dano'].includes(anim) &&
        (Math.abs((minX + maxX + 1) / 2 - c.width / 2) > 3 || Math.abs((minY + maxY + 1) / 2 - c.height / 2) > 3)) {
      throw Error(tipo + '/' + anim + '/' + i + ': silueta descentrada');
    }
    const e = { ...barco };
    let impacto = null;
    switch (anim) {
      case 'izquierda': e.px = e.x + .5; break;
      case 'derecha': e.px = e.x - .5; break;
      case 'giro': e.px = e.x + (i + .5) / 4; break;
      case 'dano': e.hp = i ? 1 : Math.round(e.hpMax * .4); break;
      case 'impactoBabor': impacto = { x: e.x - e.w / 3 }; break;
      case 'impactoEstribor': impacto = { x: e.x + e.w / 3 }; break;
      case 'impactoCentro': impacto = { x: e.x }; break;
      case 'critico': case 'propulsion': e.hp = 1; break;
      case 'preparando': e.sub = {estado: anim, t: Math.ceil(i*ESTADOS_SUBMARINO.preparando.dura / d.usar.length)}; break;
      case 'preparandoInmersion': e.sub = {estado: 'atacando', t: ESTADOS_SUBMARINO.atacando.dura - 24 + i*8}; break;
      case 'disparo': e.disparoT = 6; break;
      case 'emergiendo': case 'sumergiendose':
        e.sub = { estado: anim, t: Math.ceil(i * ESTADOS_SUBMARINO[anim].dura / d.usar.length) }; break;
    }
    e.t = i * (d.pasosPorCuadro ?? 4);
    if (anim === 'critico') e.t = 30;
    if (anim === 'dano' && i) e.t = 70;
    if (anim !== 'destruccion' && anim !== 'hundimiento') {
      const f = fotogramaSuperficie(e, A, impacto);
      if (f.anim !== anim || f.cuadro !== i) throw Error(tipo + '/' + anim + '/' + i + ': selector eligió ' + JSON.stringify(f));
    } else {
      const nombres = [];
      const control = { ...hoja, lienzo(n, k) { nombres.push([n,k]); return hoja.lienzo(n,k); } };
      const c = document.createElement('canvas'); c.width = 480; c.height = 640;
      const pintor = crearPintor(c.getContext('2d'), { escala: 2, hojas: { superficie: { [barco.sup.hoja]: control } } });
      const j = crearJuego({ nivel: 3, semilla: 21 });
      j.restos.push({ ...barco, naval: true, t: i*d.pasosPorCuadro + 1 + (anim === 'hundimiento' ? 30 : 0) });
      pintor.partida(j, { alfa: 1, pasos: 1 });
      if (!nombres.some(([n,k]) => n === anim && k === i)) throw Error(tipo + '/destruccion/' + i + ': el pintor no usó la celda');
    }
    validados++;
  }
  if (tipo === 'destructor') {
    const babor = fotogramaSuperficie({ ...barco, px: barco.x + .5 }, A);
    const estribor = fotogramaSuperficie({ ...barco, px: barco.x - .5 }, A);
    if (babor.espejo || babor.anim !== 'giro' ||
        (A.derecha ? estribor.espejo || estribor.anim !== 'derecha' : !estribor.espejo || babor.cuadro !== estribor.cuadro)) {
      throw Error('Giro del destructor incorrecto');
    }
  }
}
const fx = superficie.efectosMaritimos;
if (fx) for (const [anim,d] of Object.entries(fx.def.animaciones)) {
  const c = fx.lienzo(anim, 0), px = c.getContext('2d').getImageData(0, 0, c.width, c.height).data;
  if (!px.some((v,i) => i % 4 === 3 && v === 255)) throw Error(anim + ': efecto vacío');
  contarNuevo(d, px);
  validados++;
}
if (fx) {
  const usados = new Set();
  const control = { ...fx, lienzo(anim, i) { usados.add(anim); return fx.lienzo(anim, i); } };
  const c = document.createElement('canvas'); c.width = 480; c.height = 640;
  const pintor = crearPintor(c.getContext('2d'), { escala: 2, hojas: {
    superficie: { ...superficie, efectosMaritimos: control },
  } });
  const j = crearJuego({ nivel: 3, semilla: 21 });
  j.enemigos.push(obj('lancha'), obj('submarino', {sub: {estado: 'preparando', t: 20}}));
  j.restos.push({ ...obj('crucero'), naval: true, t: 80 });
  pintor.partida(j, { alfa: 1, pasos: 1 });
  for (const anim of Object.keys(fx.def.animaciones)) {
    if (!usados.has(anim)) throw Error('El pintor no usó el efecto marítimo: ' + anim);
  }
}
if (firmasNuevas.size !== 83 || validados !== 142) throw Error('Inventario incompleto: ' + validados + ' activos y ' + firmasNuevas.size + ' nuevos');

for (const [estado, esperado] of [['emergiendo', [false, true]], ['sumergiendose', [true, false]]]) {
  const mitad = ESTADOS_SUBMARINO[estado].dura / 2;
  for (const [i, t] of [mitad - 1, mitad].entries()) {
    if (submarinoVulnerable({ sub: { estado, t } }) !== esperado[i]) throw Error('Umbral de vulnerabilidad alterado');
  }
}

const capturas = {};
for (const tipo of tipos) {
  const estados = tipo === 'submarino' ? [...casos, 'sumergido', 'periscopio', 'emergencia', 'superficie', 'ataque', 'preparar inmersión', 'inmersión'] : casos;
  const c = document.createElement('canvas'); c.width = 480; c.height = 640;
  const lienzoCaptura = c.getContext('2d', { willReadFrequently: true });
  // Galería para revisar arte: cuatro estados por fila, con un recorte alrededor del casco.
  // La captura anterior comprimía trece estados en una sola tira y reducía demasiado las naves.
  const columnas = 4, celdaW = 168, celdaH = 184, margen = 8;
  const fila = document.createElement('canvas');
  fila.width = columnas * celdaW + margen;
  fila.height = Math.ceil(estados.length / columnas) * celdaH + 30;
  fila.style.display = 'block';
  const g = fila.getContext('2d');
  g.fillStyle = '#121e2d'; g.fillRect(0, 0, fila.width, fila.height);
  g.font = 'bold 14px sans-serif'; g.fillStyle = '#f9d584'; g.fillText(nombres.get(tipo).nombre, 8, 18);
  const pintor = crearPintor(lienzoCaptura, { escala: 2, hojas });
  for (const [i, estado] of estados.entries()) {
    const nivel = estado === 'día' ? 3 : estado === 'noche' ? 16 : 19;
    const j = crearJuego({ nivel, semilla: 21 }); j.cartelT = 0;
    j.scroll = j.scrollPrev = Math.round(j.mapa.largo * .68);
    j.t = i * 21 + 300;
    const e = obj(tipo, { t: j.t });
    const xs = [120, 100, 140, 80, 160, 60, 180, 50, 190];
    const punto = [200, 175, 225, 150, 250].flatMap(y => xs.map(x => [x,y]))
      .find(([x,y]) => cabe(j, e.sup, x, y));
    if (!punto) throw Error(tipo + ': falta agua para la captura del nivel ' + nivel);
    e.x = e.px = punto[0]; e.y = e.py = punto[1];
    if (estado === 'babor') e.px += .5;
    if (estado === 'estribor') e.px -= .5;
    if (estado === 'daño') e.hp = Math.round(e.hpMax * .4);
    if (estado === 'crítico' || estado === 'propulsión') { e.hp = 1; e.t = estado === 'crítico' ? 30 : 18; }
    if (estado.startsWith('impacto ')) {
      const lado = estado.endsWith('babor') ? -1 : estado.endsWith('estribor') ? 1 : 0;
      e.flash = 3;
      j.impactos.push({ entidad: e, x: e.x + lado * e.w / 3, y: e.y, t: 1, n: 1 });
    }
    const sub = { sumergido: ['sumergido',40], periscopio: ['preparando',50], emergencia: ['emergiendo',15],
      superficie: ['superficie',20], ataque: ['atacando',40], 'preparar inmersión': ['atacando',96], inmersión: ['sumergiendose',20] }[estado];
    if (sub) e.sub = { estado: sub[0], t: sub[1] };
    if (estado === 'destrucción' || estado === 'hundimiento') j.restos.push({ ...e, naval: true, t: estado === 'destrucción' ? 6 : 76 });
    else j.enemigos.push(e);
    pintor.partida(j, { alfa: 1, pasos: 1 });
    if (estado.startsWith('impacto ')) {
      const lado = estado.endsWith('babor') ? -1 : estado.endsWith('estribor') ? 1 : 0;
      const hx = Math.round((e.x + lado * e.w / 3) * 2), hy = Math.round(e.y * 2);
      const x0 = Math.max(0, hx - 12), y0 = Math.max(0, hy - 12);
      const px = lienzoCaptura.getImageData(x0, y0, 25, 25).data;
      let chispas = 0;
      for (let k = 0; k < px.length; k += 4) if (px[k] > 190 && px[k + 1] > 65 && px[k + 1] < 190 && px[k + 2] < 110 && px[k + 3] > 0) chispas++;
      if (chispas < 4) throw Error(tipo + '/' + estado + ': el destello localizado no se ve');
    }
    if (estado === 'propulsión') {
      const mx = Math.round(e.x * 2), my = Math.round((e.y - e.sup.h / 2) * 2);
      const px = lienzoCaptura.getImageData(Math.max(0, mx - 8), Math.max(0, my - 18), 17, 29).data;
      let llama = 0;
      for (let k = 0; k < px.length; k += 4) if (px[k] > 190 && px[k + 1] > 65 && px[k + 1] < 190 && px[k + 2] < 110 && px[k + 3] > 0) llama++;
      if (llama < 4) throw Error(tipo + ': falta la señal visual de propulsión averiada');
    }
    const columna = i % columnas, filaEstado = Math.floor(i / columnas);
    const x = margen + columna * celdaW, y = 28 + filaEstado * celdaH;
    const altoRecorte = Math.max(64, Math.ceil(e.sup.h * 4.25));
    const anchoRecorte = altoRecorte * (156 / 132);
    g.fillStyle = '#18283b'; g.fillRect(x, y, 160, 178);
    g.drawImage(c, e.x * 2 - anchoRecorte / 2, e.y * 2 - altoRecorte / 2,
      anchoRecorte, altoRecorte, x + 2, y + 2, 156, 132);
    g.font = '12px sans-serif'; g.fillStyle = '#d4e7ff'; g.fillText(estado, x + 6, y + 151);
  }
  fila.id = tipo;
  document.querySelector('main').append(fila);
  capturas['correccion02-' + tipo] = fila.toDataURL();
}
await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe: 'OK: ' + validados + ' cuadros activos, 83 nuevos distintos; seis embarcaciones, efectos, giros y umbrales del submarino verificados.', capturas }) });
