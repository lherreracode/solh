// Descubrimiento inicial de aplicaciones: complementos instalados, programas de Linux y si es el USB en vivo. Las tres consultas no dependen una de otra, así que
// van juntas; si una falla, esa categoría queda vacía y las demás se muestran igual. El resultado sale en orden fijo (no por quién responda primero).
export function descubrirApps(api) {
  return Promise.all([
    api('/api/apps').then(r => r.apps ?? []).catch(() => []),
    api('/api/apps-linux').then(r => r.apps ?? []).catch(() => []),
    api('/api/instalador/estado').then(r => Boolean(r.vivo)).catch(() => false),
  ]).then(([complementos, appsLinux, vivo]) => ({ complementos, appsLinux, vivo }));
}
