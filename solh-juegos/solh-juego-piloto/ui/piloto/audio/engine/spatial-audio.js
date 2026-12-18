// Paneo estéreo simplificado: la posición horizontal lógica (0..240) se convierte en -1..1 y se limita.
// Es decorativo: ninguna información imprescindible depende del oído ni del lado.
export function crearAudioEspacial(opciones = {}) {
  const ancho = Math.max(1, Number(opciones.ancho ?? 240));
  const limite = Math.min(1, Math.max(0, Number(opciones.limite ?? 0.65)));

  function panDe(x) {
    const v = Number(x);
    const pos = Number.isFinite(v) ? Math.min(ancho, Math.max(0, v)) : ancho / 2;
    return Math.max(-limite, Math.min(limite, (pos / ancho) * 2 - 1));
  }

  /** Conecta una fuente al destino y devuelve el nodo final; sin StereoPanner se conecta directamente. */
  function aplicar(ctx, fuente, destino, x) {
    const pan = panDe(x);
    let nodo = fuente;
    if (ctx?.createStereoPanner) {
      const panner = ctx.createStereoPanner();
      if (panner?.pan) panner.pan.value = pan;
      fuente.connect(panner);
      nodo = panner;
    }
    if (nodo && destino) nodo.connect(destino);
    return { nodo, pan };
  }

  return { ancho, limite, panDe, aplicar };
}
