// Los seis modos de juego en navegador real, con el motor y la interfaz verdaderos (el dibujo se sustituye por un doble, el sonido por uno mudo):
// cada modo se elige con su tarjeta de la pantalla de modos, se juega un rato y se comprueba lo que el modo promete. No guarda capturas ni archivos.
//   node pruebas/navegador.mjs modos
import { montarInterfaz } from '/apps/piloto/piloto/interfaz/index.js';
import { CLAVE_ESTADO } from '/apps/piloto/piloto/interfaz/estado.js';
import { crearJuego, paso as pasoReal } from '/apps/piloto/piloto/mundo.js';

const contenedor = document.querySelector('#lienzo-prueba');
contenedor.style.position = 'relative';
const espera = ms => new Promise(r => setTimeout(r, ms));
const comprobaciones = [];
const comprobar = (nombre, ok, detalle = '') => comprobaciones.push({ nombre, ok: !!ok, detalle });
const memoria = new Map();
const almacen = { getItem: k => memoria.get(k) ?? null, setItem: (k, v) => memoria.set(k, String(v)), removeItem: k => memoria.delete(k) };
let juegoActual = null;
const ui = montarInterfaz(contenedor, {
  almacen,
  crearJuego: conf => (juegoActual = crearJuego(conf)),
  paso: pasoReal,
  crearPintor: () => ({ partida() {} }),
  crearSonido: () => ({ activar() {}, reproducir() {}, get mudo() { return true; } }),
  semilla: 5,
});
const hud = () => document.querySelector('[data-tipo="modo"]')?.textContent ?? null;
const tarjeta = nombre => [...document.querySelectorAll('.lh-interfaz button')].find(b => b.textContent.includes(nombre));
// `ui.estado` es la foto del arranque; lo que importa es lo guardado.
const iniciadas = () => JSON.parse(memoria.get(CLAVE_ESTADO) ?? '{}').estadisticas?.partidasIniciadas ?? 0;
const aModos = async () => { ui.ir('modo'); await espera(150); };

ui.ir('menu'); await espera(100);
const textoMenu = document.querySelector('.lh-interfaz').textContent;
comprobar('el menú no dice que haya modos sin implementar', !/no implementad/i.test(textoMenu), textoMenu.slice(0, 80));

await aModos();
const pantallaModos = document.querySelector('.lh-interfaz').textContent;
comprobar('seis tarjetas de modo, ninguna «No implementado»', ['Campaña', 'Arcade', 'Supervivencia', 'Boss Rush', 'Contrarreloj', 'Entrenamiento'].every(n => pantallaModos.includes(n)) && !/No implementado/.test(pantallaModos));

// Boss Rush: la tarjeta empieza directo en el jefe 1.
tarjeta('Boss Rush').click(); await espera(500);
comprobar('Boss Rush empieza en el nivel 5 contra el jefe', ui.pantalla === 'hud' && juegoActual?.nivel === 5 && juegoActual.jefeAparecio, `${ui.pantalla} n${juegoActual?.nivel}`);
comprobar('Boss Rush muestra «Jefe 1 de 4»', hud() === 'Jefe 1 de 4', hud());
ui.salirPartida(); await espera(100);

// Los demás piden el nivel en el mapa; aquí se arranca con la API.
for (const [nombre, id, esperado] of [['Arcade', 'arcade', 'Arcade 1/20'], ['Supervivencia', 'supervivencia', 'Una vida'], ['Contrarreloj', 'contrarreloj', /^Tiempo 2:[34]\d$/], ['Entrenamiento', 'entrenamiento', 'Entrenamiento']]) {
  await aModos();
  tarjeta(nombre).click(); await espera(150);
  const iniciadasAntes = iniciadas();
  comprobar(`${nombre}: la tarjeta lleva al mapa`, ui.pantalla === 'mapa', ui.pantalla);
  ui.empezar(1); await espera(600);
  const texto = hud();
  comprobar(`${nombre}: indicador del marcador`, esperado instanceof RegExp ? esperado.test(texto) : texto === esperado, texto);
  if (id === 'supervivencia') comprobar('Supervivencia: una vida', juegoActual.vidas === 1, juegoActual.vidas);
  if (id === 'entrenamiento') {
    comprobar('Entrenamiento: sin daño', juegoActual.dios === true);
    comprobar('Entrenamiento no cuenta como partida iniciada', iniciadas() === iniciadasAntes, `${iniciadasAntes} → ${iniciadas()}`);
  } else comprobar(`${nombre} sí cuenta como partida iniciada`, iniciadas() === iniciadasAntes + 1, `${iniciadasAntes} → ${iniciadas()}`);
  if (id === 'contrarreloj') comprobar('Contrarreloj: la cuenta atrás baja', juegoActual.t > 0 && juegoActual.t < 150 * 60);
  ui.salirPartida(); await espera(100);
}

// Boss Rush de punta a punta: al caer el primer jefe la partida sigue sola con el segundo, sin pantalla de resultados.
await aModos();
tarjeta('Boss Rush').click(); await espera(300);
juegoActual.dios = true; juegoActual.potencia = 4; ui.sesion.entrada.fuego = true;
let llegoAlSegundo = false;
for (let t = 0; t < 400 && !llegoAlSegundo; t++) {
  if (juegoActual.jefe && juegoActual.nivel === 5) juegoActual.jefe.hp = Math.min(juegoActual.jefe.hp, 1);
  llegoAlSegundo = juegoActual.nivel === 10;
  await espera(50);
}
comprobar('Boss Rush pasa del jefe 1 al jefe 2 sin detenerse', llegoAlSegundo && ui.pantalla === 'hud', `n${juegoActual.nivel} ${ui.pantalla}`);
await espera(300);
comprobar('Boss Rush muestra «Jefe 2 de 4»', hud() === 'Jefe 2 de 4', hud());
comprobar('Boss Rush conserva los puntos entre jefes', juegoActual.puntos > 0, juegoActual.puntos);
ui.salirPartida(); await espera(100);

// Contrarreloj: al agotarse el tiempo, fin de la partida.
await aModos();
tarjeta('Contrarreloj').click(); await espera(150);
ui.empezar(1); await espera(300);
juegoActual.t = 150 * 60 - 3; await espera(400);
comprobar('Contrarreloj termina al agotarse el tiempo', ui.pantalla === 'gameover', ui.pantalla);
ui.salirPartida(); await espera(100);

// Entrenamiento no deja récord ni estadísticas de partida.
const recordsAntes = JSON.parse(memoria.get(CLAVE_ESTADO) ?? '{}').recordes?.length ?? 0;
await aModos();
tarjeta('Entrenamiento').click(); await espera(150);
ui.empezar(1); await espera(300);
juegoActual.puntos = 5000; juegoActual.fase = 'fin'; await espera(400);
comprobar('Entrenamiento: al terminar no guarda récord', (JSON.parse(memoria.get(CLAVE_ESTADO) ?? '{}').recordes?.length ?? 0) === recordsAntes && ui.pantalla === 'gameover', ui.pantalla);
ui.salirPartida(); await espera(100);

// Campaña no cambia: indicador vacío.
await aModos();
tarjeta('Campaña').click(); await espera(150);
ui.empezar(1); await espera(400);
comprobar('Campaña: indicador de modo vacío', hud() === '', hud());
ui.salirPartida(); ui.desmontar();

const errores = comprobaciones.filter(x => !x.ok).map(x => x.nombre + (x.detalle !== '' ? ` (${x.detalle})` : ''));
const informeFinal = errores.length ? `ERROR: ${errores.length} fallidas: ${errores.join('; ')}` : `OK: ${comprobaciones.length} comprobaciones de los seis modos.`;
document.querySelector('#estado').textContent = informeFinal;
await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe: informeFinal }) });
