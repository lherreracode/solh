// Clima de una ciudad elegida a mano (Open-Meteo). SOLH no usa la ubicación ni la IP: solo se consulta la ciudad elegida.
import { almacen } from './dom.js';

const PRONOSTICO = 'https://api.open-meteo.com/v1/forecast';
const GEOCODIFICACION = 'https://geocoding-api.open-meteo.com/v1/search';
const ACTUALIZAR_CADA = 15 * 60 * 1000;
const HORAS_VISIBLES = 24;

const clima = { lugar: null, datos: null, ts: 0, error: null, cargando: false };
const oyentes = new Set();
const avisar = () => oyentes.forEach(f => f());
export const estado = () => clima;
export const alCambiar = f => { oyentes.add(f); return () => oyentes.delete(f); };

function guardar() {
  almacen.guardar('clima', JSON.stringify({ lugar: clima.lugar, datos: clima.datos, ts: clima.ts }));
}

/** Código WMO → texto e icono. */
export function describir(codigo, esDia = true) {
  const sol = esDia ? 'w-sol' : 'w-luna';
  if (codigo === 0) return { texto: esDia ? 'Despejado' : 'Despejado', icono: sol };
  if (codigo === 1) return { texto: 'Mayormente despejado', icono: esDia ? 'w-parcial' : 'w-luna' };
  if (codigo === 2) return { texto: 'Parcialmente nublado', icono: 'w-parcial' };
  if (codigo === 3) return { texto: 'Nublado', icono: 'w-nube' };
  if (codigo === 45 || codigo === 48) return { texto: 'Niebla', icono: 'w-niebla' };
  if (codigo >= 51 && codigo <= 57) return { texto: 'Llovizna', icono: 'w-lluvia' };
  if (codigo >= 61 && codigo <= 67) return { texto: 'Lluvia', icono: 'w-lluvia' };
  if ((codigo >= 71 && codigo <= 77) || codigo === 85 || codigo === 86) return { texto: 'Nieve', icono: 'w-nieve' };
  if (codigo >= 80 && codigo <= 82) return { texto: 'Chubascos', icono: 'w-lluvia' };
  if (codigo >= 95) return { texto: 'Tormenta', icono: 'w-tormenta' };
  return { texto: 'Sin descripción', icono: 'w-nube' };
}

/** Versión a color (`ca-w-*`) de un icono del clima (`w-*`). */
export const iconoColor = icono => 'ca-' + icono;

export function fondoActual(icono, esDia, viento) {
  switch (icono) {
    case 'w-tormenta': return 'tormenta';
    case 'w-lluvia': return 'lluvia';
    case 'w-nieve': return 'nieve';
    case 'w-niebla': return 'niebla';
  }
  if (Number.isFinite(viento) && viento >= 40) return 'viento';
  if (icono === 'w-sol') return 'sol';
  if (icono === 'w-luna') return 'luna';
  if (icono === 'w-parcial' && esDia) return 'parcial';
  return 'nubes';
}

async function pedir(url, ms = 8000) {
  const control = new AbortController();
  const plazo = setTimeout(() => control.abort(), ms);
  try {
    const r = await fetch(url, { signal: control.signal, cache: 'no-store' });
    if (!r.ok) throw new Error('El servicio del clima respondió ' + r.status);
    return await r.json();
  } finally { clearTimeout(plazo); }
}

export async function buscar(texto) {
  const url = new URL(GEOCODIFICACION);
  url.search = new URLSearchParams({ name: texto, count: '6', language: 'es', format: 'json' });
  const j = await pedir(url);
  return (j.results ?? []).map(r => ({ nombre: r.name, region: r.admin1 ?? null, pais: r.country ?? null, latitud: r.latitude, longitud: r.longitude }));
}

export async function actualizar() {
  if (!clima.lugar || clima.cargando) return;
  const { latitud, longitud } = clima.lugar;
  const lugar = clima.lugar;
  clima.cargando = true;
  avisar();
  try {
    const url = new URL(PRONOSTICO);
    url.search = new URLSearchParams({
      latitude: latitud, longitude: longitud, timezone: 'auto',
      current: 'temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day',
      hourly: 'temperature_2m,weather_code,precipitation_probability,is_day',
      daily: 'weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset',
      forecast_days: '7',
    });
    const j = await pedir(url);
    const c = j.current;
    if (!c || typeof c.temperature_2m !== 'number') throw new Error('Respuesta del clima sin datos.');
    if (clima.lugar !== lugar) return; // se cambió de ciudad mientras tanto
    const horas = j.hourly;
    const dias = j.daily;
    const horaActual = c.time?.slice(0, 13);
    const inicio = horas?.time?.findIndex(t => t.slice(0, 13) >= horaActual) ?? -1;
    clima.datos = {
      temperatura: c.temperature_2m, sensacion: c.apparent_temperature, humedad: c.relative_humidity_2m,
      viento: c.wind_speed_10m, codigo: c.weather_code, esDia: c.is_day === 1,
      fecha: c.time?.slice(0, 10), horaActual,
      horas: inicio < 0 ? [] : horas.time.slice(inicio, inicio + HORAS_VISIBLES).map((hora, i) => {
        const n = inicio + i;
        return { hora, temperatura: horas.temperature_2m?.[n], codigo: horas.weather_code?.[n],
          lluvia: horas.precipitation_probability?.[n], esDia: horas.is_day?.[n] === 1 };
      }),
      dias: (dias?.time ?? []).map((fecha, i) => ({
        fecha, maxima: dias.temperature_2m_max?.[i], minima: dias.temperature_2m_min?.[i],
        codigo: dias.weather_code?.[i], lluvia: dias.precipitation_probability_max?.[i],
        amanecer: dias.sunrise?.[i], atardecer: dias.sunset?.[i],
      })),
    };
    clima.ts = Date.now();
    clima.error = null;
    guardar();
  } catch (e) {
    // Se conserva el último dato bueno, con su antigüedad.
    if (clima.lugar === lugar) clima.error = e.name === 'AbortError' ? 'El servicio del clima no respondió a tiempo.' : (navigator.onLine ? 'No se pudo consultar el clima.' : 'Sin conexión a internet.');
  } finally {
    clima.cargando = false;
    if (clima.lugar && clima.lugar !== lugar) actualizar();
    else avisar();
  }
}

export function elegir(lugar) {
  clima.lugar = lugar;
  clima.datos = null;
  clima.ts = 0;
  clima.error = null;
  guardar();
  avisar();
  actualizar();
}

export function olvidar() {
  clima.lugar = null; clima.datos = null; clima.ts = 0; clima.error = null;
  guardar();
  avisar();
}

export function iniciarClima() {
  try {
    const g = JSON.parse(almacen.leer('clima', 'null'));
    if (g?.lugar && Number.isFinite(g.lugar.latitud) && Number.isFinite(g.lugar.longitud)) { clima.lugar = g.lugar; clima.datos = g.datos ?? null; clima.ts = g.ts ?? 0; }
  } catch { /* datos guardados dañados: se ignoran */ }
  const tocaActualizar = () => clima.lugar && document.visibilityState === 'visible' && Date.now() - clima.ts > ACTUALIZAR_CADA - 5000;
  if (clima.lugar) actualizar();
  setInterval(() => { if (tocaActualizar()) actualizar(); }, 60 * 1000);
  addEventListener('online', () => { if (clima.lugar) actualizar(); });
  avisar();
}
