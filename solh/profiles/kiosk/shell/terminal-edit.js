// OSC 778/779 are local conveniences, not authenticated command channels.
// Never execute their payloads: reuse the normal Editor and Files routes.
export function proyectoDesdeOsc(message) {
  return rutaDesdeOsc(message, 'solh-edit;');
}

export function carpetaDesdeOsc(message) {
  return rutaDesdeOsc(message, 'solh-arch;');
}

function rutaDesdeOsc(message, prefix) {
  if (typeof message !== 'string' || message.length > 5500 || !message.startsWith(prefix)) return null;
  const encoded = message.slice(prefix.length);
  if (!encoded || encoded.length % 4 || !/^[A-Za-z0-9+/]*={0,2}$/.test(encoded)) return null;
  try {
    const bytes = Uint8Array.from(atob(encoded), c => c.charCodeAt(0));
    const path = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
    if (!path.startsWith('/') || path.startsWith('//') || bytes.length > 4096 || /[\x00-\x1f\x7f-\x9f]/.test(path)) return null;
    return path;
  } catch {
    return null;
  }
}
