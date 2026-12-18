// Formato del Gestor de sitios de FileZilla. Las contraseñas viajan en base64 y se guardan en solhd.
const protocolos = new Map([['0', 'ftp-auto'], ['1', 'sftp'], ['4', 'ftps'], ['6', 'ftp']]);
const codigos = { ftp: '6', 'ftp-auto': '0', sftp: '1', ftps: '4' };
const opciones = {
  Type: '0', PasvMode: 'MODE_DEFAULT', EncodingType: 'Auto', CustomEncoding: '',
  BypassProxy: '0', Comments: '', LocalDir: '', RemoteDir: '',
  SyncBrowsing: '0', DirectoryComparison: '0', MaximumMultipleConnections: '',
};
export const maximoXml = 1024 * 1024;

function rutaUnix(valor) {
  if (!valor) return '.';
  const cabecera = /^(?:0|1) 0/.exec(valor);
  if (!cabecera || valor.length > 2048) throw new Error();
  let resto = Array.from(valor.slice(cabecera[0].length));
  const partes = [];
  while (resto.length) {
    const longitud = /^ ([1-9]\d*) /.exec(resto.join(''));
    if (!longitud) throw new Error();
    const inicio = longitud[0].length;
    const fin = inicio + Number(longitud[1]);
    const parte = resto.slice(inicio, fin).join('');
    if (fin > resto.length || parte.includes('/') || /[\r\n\0]/.test(parte)) throw new Error();
    partes.push(parte);
    resto = resto.slice(fin);
  }
  return '/' + partes.join('/');
}

function rutaFileZilla(ruta) {
  if (!ruta?.startsWith('/')) return '';
  return '1 0' + ruta.split('/').filter(Boolean).map(p => ` ${Array.from(p).length} ${p}`).join('');
}

function leerSitio(nodo) {
  const elemento = etiqueta => nodo.getElementsByTagName(etiqueta)[0];
  const campo = etiqueta => elemento(etiqueta)?.textContent ?? '';
  const codigo = campo('Protocol');
  const protocolo = protocolos.get(codigo);
  const servidor = campo('Host').trim();
  const puerto = Number(campo('Port'));
  const usuario = campo('User');
  const ingreso = campo('Logontype');
  const pass = elemento('Pass');
  let clave = pass?.textContent ?? '';
  if (clave && pass.getAttribute('encoding') !== 'base64') throw new Error();
  clave = clave.replace(/\s/g, '');
  if (clave) clave = btoa(atob(clave));
  if (!protocolo || !servidor || /[\s/\0]/.test(servidor) || !Number.isInteger(puerto) || puerto < 1 || puerto > 65535
      || /[\r\n\0]/.test(usuario) || (protocolo === 'sftp' && !usuario)
      || !['0', '1', '2'].includes(ingreso) || (ingreso !== '1' && pass)) throw new Error();

  const ajustes = Object.fromEntries(Object.keys(opciones).filter(k => elemento(k)).map(k => [k, campo(k)]));
  const perfil = {
    id: crypto.randomUUID(), nombre: campo('Name') || servidor,
    protocolo, servidor, puerto, usuario, ruta: rutaUnix(ajustes.RemoteDir),
    filezilla: { ingreso, ajustes },
  };
  if (clave) perfil.claveGuardada = true;
  else if (ingreso !== '2') perfil.sinClave = true;
  return { perfil, clave };
}

export function leerFileZilla(xml) {
  if (/<!DOCTYPE/i.test(xml)) throw new Error('El XML de FileZilla no debe contener un DOCTYPE.');
  const doc = new DOMParser().parseFromString(xml, 'application/xml');
  const raiz = doc.documentElement;
  const servidores = raiz.tagName === 'FileZilla3' && [...raiz.children].find(n => n.tagName === 'Servers');
  if (!servidores || doc.getElementsByTagName('parsererror').length) {
    throw new Error('Elegí sitemanager.xml o un XML exportado desde el Gestor de sitios de FileZilla.');
  }
  const sitios = [];
  let omitidos = 0;
  for (const nodo of servidores.getElementsByTagName('Server')) {
    try { sitios.push(leerSitio(nodo)); } catch { omitidos++; }
  }
  return { sitios, omitidos };
}

export function escribirFileZilla(perfiles, claves) {
  const doc = document.implementation.createDocument(null, 'FileZilla3');
  const agregar = (padre, etiqueta, texto) => {
    const nodo = padre.appendChild(doc.createElement(etiqueta));
    if (texto !== undefined) nodo.textContent = texto;
    return nodo;
  };
  const lista = agregar(doc.documentElement, 'Servers');
  for (const p of perfiles) {
    const nodo = agregar(lista, 'Server');
    const codigo = codigos[p.protocolo];
    const ajustes = p.filezilla?.ajustes ?? {};
    const campos = { Host: p.servidor, Port: p.puerto, Protocol: codigo, Type: ajustes.Type ?? opciones.Type };
    if (p.usuario) campos.User = p.usuario;
    for (const [k, v] of Object.entries(campos)) agregar(nodo, k, v);
    if (p.claveGuardada) agregar(nodo, 'Pass', claves[p.id]).setAttribute('encoding', 'base64');
    const ingreso = p.claveGuardada ? '1' : p.sinClave
      ? (p.filezilla?.ingreso === '0' || !p.usuario ? '0' : '1') : '2';
    agregar(nodo, 'Logontype', ingreso);
    for (const k of ['PasvMode', 'EncodingType', 'CustomEncoding', 'BypassProxy']) {
      if (k === 'PasvMode' && p.protocolo === 'sftp' && !(k in ajustes)) continue;
      if (ajustes[k] || opciones[k]) agregar(nodo, k, ajustes[k] ?? opciones[k]);
    }
    agregar(nodo, 'Name', p.nombre);
    const extras = { ...ajustes, RemoteDir: ajustes.RemoteDir ?? rutaFileZilla(p.ruta) };
    for (const k of ['Comments', 'LocalDir', 'RemoteDir', 'SyncBrowsing', 'DirectoryComparison', 'MaximumMultipleConnections']) {
      if (extras[k] || opciones[k]) agregar(nodo, k, extras[k] ?? opciones[k]);
    }
  }
  return '<?xml version="1.0" encoding="UTF-8"?>\n' + new XMLSerializer().serializeToString(doc) + '\n';
}
