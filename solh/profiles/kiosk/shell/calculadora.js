import { api } from './api.js';
import { h } from './dom.js';

const MAX_HISTORIAL = 30;

export function montar(contenedor) {
  const historial = []; // [{ expresion, resultado }], el cálculo más reciente va primero

  const campo = h('input', {
    type: 'text', 'aria-label': 'Expresión', placeholder: '0', maxlength: 256,
    autocomplete: 'off', spellcheck: 'false', inputmode: 'none',
  });
  const aviso = h('div', { class: 'calculadora-aviso', role: 'status' });
  const teclas = h('div', { class: 'calculadora-teclas' });
  const listaHistorial = h('div', { class: 'calc-historial-lista' });
  const limpiar = h('button', {
    type: 'button', class: 'calc-historial-limpiar', texto: 'Limpiar', title: 'Borrar el historial',
    onclick: () => { historial.length = 0; pintarHistorial(); campo.focus(); },
  });
  const panelHistorial = h('aside', { class: 'calc-historial', 'aria-label': 'Historial de cálculos' },
    h('div', { class: 'calc-historial-titulo' }, h('h3', { texto: 'Historial' }), limpiar),
    listaHistorial);
  const anterior = h('div', { class: 'calc-anterior' });
  let grados = true, inversas = false;
  const formulario = h('form', { class: 'calculadora', onsubmit: resolver }, anterior, campo, aviso, teclas);
  const contenido = h('div', { class: 'calculadora-contenedor' }, formulario, panelHistorial);

  let revision = 0;
  let resuelto = false;

  function pintarHistorial() {
    if (!historial.length) {
      listaHistorial.replaceChildren(h('p', { class: 'calc-historial-vacio', texto: 'Sin cálculos todavía.' }));
      return;
    }
    listaHistorial.replaceChildren(...historial.map(entrada => h('button', {
      type: 'button', class: 'calc-historial-fila', title: 'Clic para usar este resultado',
      onclick: () => {
        anterior.textContent = entrada.expresion + ' =';
        campo.value = entrada.resultado;
        campo.setSelectionRange(campo.value.length, campo.value.length);
        revision++;
        resuelto = true;
        aviso.textContent = '';
        campo.focus();
      },
    },
      h('span', { class: 'calc-historial-exp', texto: entrada.expresion }),
      h('span', { class: 'calc-historial-res', texto: '= ' + entrada.resultado }),
    )));
  }

  function editar() {
    anterior.textContent = '';
    revision++;
    resuelto = false;
    aviso.textContent = '';
  }

  function pulsar(tecla) {
    const inicio = campo.selectionStart;
    const fin = campo.selectionEnd;
    const reemplazar = resuelto && /^[\d,.πe]$/.test(tecla);
    editar();
    if (tecla === 'C' || reemplazar) campo.value = tecla === 'C' ? '' : tecla;
    else if (tecla === '⌫') campo.setRangeText('', inicio === fin ? Math.max(0, inicio - 1) : inicio, fin, 'end');
    else if (campo.value.length - (fin - inicio) + tecla.length <= campo.maxLength) campo.setRangeText(tecla, inicio, fin, 'end');
    campo.focus();
  }

  async function resolver(evento) {
    evento.preventDefault();
    if (!campo.value.trim()) {
      campo.focus();
      return;
    }
    const expresion = campo.value.trim();
    const actual = ++revision;
    aviso.textContent = '';
    campo.focus();
    try {
      const { resultado } = await api('/api/calculadora', { params: { expresion, angulo: grados ? 'grados' : 'radianes' } });
      if (actual !== revision) return;
      campo.value = resultado.replace('.', ',');
      campo.setSelectionRange(campo.value.length, campo.value.length);
      resuelto = true;
      // El resultado queda en el input; el aviso se reserva para los errores.
      aviso.textContent = '';
      anterior.textContent = expresion + ' =';
      historial.unshift({ expresion, resultado: campo.value });
      if (historial.length > MAX_HISTORIAL) historial.length = MAX_HISTORIAL;
      pintarHistorial();
    } catch (error) {
      if (actual === revision) aviso.textContent = error.message;
    }
  }

  campo.addEventListener('input', editar);
  campo.addEventListener('keydown', evento => {
    if (evento.key === 'Escape') {
      evento.preventDefault();
      pulsar('C');
    } else if (evento.key === '=' && !evento.ctrlKey && !evento.metaKey) {
      resolver(evento);
    } else if (resuelto && /^[\d,.]$/.test(evento.key) && !evento.ctrlKey && !evento.metaKey && !evento.altKey) {
      evento.preventDefault();
      pulsar(evento.key);
    }
  });

  const nombres = {
    C: 'Limpiar', '⌫': 'Borrar', '÷': 'Dividir', '×': 'Multiplicar', '−': 'Restar',
    '+': 'Sumar', '=': 'Calcular', ',': 'Coma decimal', '(': 'Abrir paréntesis', ')': 'Cerrar paréntesis',
  };
  const funciones = { seno: 'sin', cos: 'cos', tan: 'tan', ln: 'ln', log: 'log', '√': 'sqrt', '1/x': 'inv' };
  const trig = ['seno', 'cos', 'tan'];
  const botonesTrig = [];
  function aplicarFuncion(nombre) {
    let inicio = campo.selectionStart, fin = campo.selectionEnd;
    if (inicio === fin && campo.value && !/[+−×÷^(*\/-]$/.test(campo.value)) {
      inicio = 0; fin = campo.value.length;
    }
    const argumento = campo.value.slice(inicio, fin);
    campo.setSelectionRange(inicio, fin);
    pulsar(nombre + '(' + argumento + (argumento ? ')' : ''));
  }
  const filas = [
    ['Inv', 'Grados', 'x!', '(', ')', 'C', '⌫'],
    ['ln', 'seno', '%', '7', '8', '9', '÷'],
    ['log', 'cos', '√', '4', '5', '6', '×'],
    ['^', 'tan', '1/x', '1', '2', '3', '−'],
    ['Exp', 'π', 'e', '0', ',', '=', '+'],
  ];
  for (const fila of filas) for (const tecla of fila) {
    const boton = h('button', {
      type: tecla === '=' ? 'submit' : 'button',
      class: 'btn ' + (tecla === '=' ? 'calculadora-igual' : tecla === 'C' ? 'calc-borrar' : /^[0-9,]$/.test(tecla) ? 'calc-numero' : 'calc-funcion'),
      texto: tecla, 'aria-label': nombres[tecla], title: { Inv: 'Funciones trigonométricas inversas', Exp: 'Notación científica: por diez elevado a', '1/x': 'Recíproco', '√': 'Raíz cuadrada', 'x!': 'Factorial' }[tecla],
    });
    if (tecla === 'Inv') boton.setAttribute('aria-pressed', 'false');
    if (trig.includes(tecla)) botonesTrig.push(boton);
    if (tecla !== '=') boton.addEventListener('click', () => {
      if (tecla === 'Inv') {
        inversas = !inversas;
        boton.setAttribute('aria-pressed', String(inversas));
        botonesTrig.forEach((b, i) => { b.textContent = inversas ? ['arcsen', 'arccos', 'arctan'][i] : trig[i]; });
      } else if (tecla === 'Grados') {
        grados = !grados;
        revision++;
        boton.textContent = grados ? 'Grados' : 'Rad';
        boton.title = grados ? 'Ángulos en grados' : 'Ángulos en radianes';
      } else if (funciones[tecla]) {
        aplicarFuncion((inversas && trig.includes(tecla) ? 'a' : '') + funciones[tecla]);
      } else {
        pulsar(tecla === 'x!' ? '!' : tecla === 'Exp' ? 'E' : tecla);
      }
    });
    teclas.append(boton);
  }

  function dimensionar(nodo) {
    const altoDisponible = nodo.getBoundingClientRect().height;
    nodo.style.width = contenido.offsetWidth + 26 + 'px';
    nodo.style.height = 'fit-content';
    nodo.style.height = Math.min(altoDisponible, nodo.getBoundingClientRect().height) + 'px';
  }

  pintarHistorial();
  contenedor.append(contenido);
  return { mostrar: () => campo.focus(), dimensionar };
}
