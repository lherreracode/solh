// Las anotaciones usan píxeles de la imagen original, no de la ventana.
export function puntoImagen(x, y, caja, ancho, alto) {
  const escala = Math.min(caja.width / ancho, caja.height / alto);
  if (!Number.isFinite(escala) || escala <= 0) return null;
  const px = (x - caja.left - (caja.width - ancho * escala) / 2) / escala;
  const py = (y - caja.top - (caja.height - alto * escala) / 2) / escala;
  return px < 0 || py < 0 || px > ancho || py > alto ? null : { x: px, y: py };
}

export function dibujarFlecha(ctx, { desde, hasta }, grosor) {
  const angulo = Math.atan2(hasta.y - desde.y, hasta.x - desde.x);
  const punta = grosor * 5;
  ctx.save();
  ctx.lineWidth = grosor;
  ctx.strokeStyle = '#ff453a';
  ctx.lineCap = ctx.lineJoin = 'round';
  const trazar = () => {
    ctx.beginPath();
    ctx.moveTo(desde.x, desde.y);
    ctx.lineTo(hasta.x, hasta.y);
    for (const lado of [-1, 1]) {
      ctx.moveTo(hasta.x, hasta.y);
      ctx.lineTo(hasta.x - punta * Math.cos(angulo + lado * Math.PI / 6), hasta.y - punta * Math.sin(angulo + lado * Math.PI / 6));
    }
    ctx.stroke();
  };
  // Contorno blanco para distinguir la flecha sobre fondos oscuros y rojos.
  ctx.strokeStyle = '#ffffff';
  ctx.lineWidth = grosor + Math.max(2, grosor / 2);
  trazar();
  ctx.strokeStyle = '#ff453a';
  ctx.lineWidth = grosor;
  trazar();
  ctx.restore();
}
