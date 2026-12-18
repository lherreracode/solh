// Coordenadas de la lista en el escritorio; no altera el rectángulo de la página.
export function medidasSugerencias(campo, ventana, cantidad) {
  if (!cantidad) return null;
  const x = Math.max(ventana.left + 12, Math.min(campo.left, ventana.right - 62));
  const y = campo.bottom + 6;
  const ancho = Math.min(680, ventana.right - x - 12);
  const alto = Math.min(236, cantidad * 46 + 12, ventana.bottom - y - 12);
  if (ancho < 50 || alto < 24) return null;
  return { x: Math.round(x), y: Math.round(y), ancho: Math.floor(ancho), alto: Math.floor(alto) };
}
