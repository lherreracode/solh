// Bloqueo de sesión: el bloqueo real lo hace `solh-sesion bloquear` (ext-session-lock + PAM) lanzado por solhd; aquí solo se pide y se avisa si falla.
import { api } from './api.js';
import { $ } from './dom.js';

let temporizador;
export async function bloquearSesion() {
  const aviso = $('#aviso-bloqueo');
  clearTimeout(temporizador);
  aviso.hidden = true;
  try {
    await api('/api/sesion/bloquear', { metodo: 'POST' });
  } catch (error) {
    aviso.textContent = error.message;
    aviso.hidden = false;
    temporizador = setTimeout(() => { aviso.hidden = true; }, 8000);
  }
}

export function iniciarBloqueo() {
  $('#btn-bloquear').addEventListener('click', bloquearSesion);
}
