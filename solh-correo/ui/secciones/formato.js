// Correo: formatos y datos que no dependen de la ventana (marcas IMAP, direcciones, fechas, servidores conocidos).
import { horaHs } from '../../../dom.js';

export const pausa = ms => new Promise(r => setTimeout(r, ms));
// Valor centinela para la bandeja unificada: no es una cuenta, cruza las bandejas de todas.
export const TODAS = '@todas';

// Las marcas IMAP se guardan como «\Seen \Flagged»; el espacio inicial evita falsos positivos.
export const marcas = f => (f || '').split(/\s+/).filter(Boolean);
export const visto = f => marcas(f).includes('\\Seen');
export const marcado = f => marcas(f).includes('\\Flagged');

export const correoDe = v => {
  const m = /<([^>]+)>/.exec(v || '');
  return (m ? m[1] : (v || '')).trim();
};

export const nombreDe = v => {
  const s = (v || '').trim();
  const m = /^(.*?)<[^>]+>\s*$/.exec(s);
  if (m && m[1].trim()) return m[1].trim().replace(/^"|"$/g, '');
  return correoDe(s) || s;
};

export const fmtLista = ms => {
  if (!ms) return '';
  const d = new Date(ms);
  const hoy = new Date();
  if (d.toDateString() === hoy.toDateString()) return horaHs(d);
  const opciones = { day: '2-digit', month: 'short' };
  if (d.getFullYear() !== hoy.getFullYear()) opciones.year = 'numeric';
  return d.toLocaleDateString('es', opciones);
};

export const fmtCompleta = ms => (ms ? new Date(ms).toLocaleString('es', {
  weekday: 'long', day: 'numeric', month: 'long', year: 'numeric', hour: '2-digit', minute: '2-digit',
}) + ' hs' : '');

export const iconoCarpeta = c => {
  const f = (c.flags || '').toLowerCase();
  const n = (c.nombre || '').toUpperCase();
  if (f.includes('\\inbox') || n === 'INBOX') return 'bandeja';
  if (f.includes('\\sent')) return 'enviar';
  if (f.includes('\\drafts')) return 'redactar';
  if (f.includes('\\trash')) return 'papelera';
  if (f.includes('\\archive')) return 'archivar';
  if (f.includes('\\junk') || f.includes('\\spam')) return 'candado';
  return 'carpeta';
};

export const TLS = [
  ['implicito', 'Cifrado TLS (recomendado)'],
  ['starttls', 'STARTTLS'],
  ['ninguno', 'Sin cifrar (solo local)'],
];

// Sugerencias de servidores para los proveedores más comunes; se aplican solo si el campo está vacío.
export const SERVIDORES = {
  'gmail.com': ['imap.gmail.com', 'smtp.gmail.com'],
  'googlemail.com': ['imap.gmail.com', 'smtp.gmail.com'],
  'outlook.com': ['outlook.office365.com', 'smtp.office365.com'],
  'hotmail.com': ['outlook.office365.com', 'smtp.office365.com'],
  'live.com': ['outlook.office365.com', 'smtp.office365.com'],
  'yahoo.com': ['imap.mail.yahoo.com', 'smtp.mail.yahoo.com'],
  'protonmail.com': ['127.0.0.1', '127.0.0.1'],
};

export const leerArchivo = archivo => new Promise((resolver, rechazar) => {
  const lector = new FileReader();
  lector.onload = () => {
    const texto = String(lector.result || '');
    resolver({
      nombre: archivo.name,
      tipo: archivo.type || 'application/octet-stream',
      datos: texto.slice(texto.indexOf(',') + 1),
      tamano: archivo.size,
    });
  };
  lector.onerror = () => rechazar(new Error(`No se pudo leer «${archivo.name}».`));
  lector.readAsDataURL(archivo);
});
