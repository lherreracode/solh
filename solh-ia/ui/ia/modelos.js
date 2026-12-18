// Usos orientativos de modelos conocidos. No se deducen capacidades por el nombre.
const USOS = new Map([
  ['Qwen/Qwen2.5-Coder-0.5B-Instruct', 'Código ligero: completar y explicar fragmentos cortos.'],
  ['Qwen/Qwen2.5-Coder-1.5B-Instruct', 'Escribir scripts pequeños y corregir errores simples.'],
  ['Qwen/Qwen2.5-Coder-3B-Instruct', 'Explicar funciones, proponer cambios y depurar código.'],
  ['Qwen/Qwen2.5-Coder-7B-Instruct', 'Revisar y refactorizar código; requiere más memoria.'],
  ['Qwen/Qwen3-0.6B', 'Chat ligero para consultas generales y explicaciones breves.'],
  ['TinyLlama/TinyLlama-1.1B-Chat-v1.0', 'Chat ligero para conversaciones sencillas en inglés.'],
  ['deepseek-ai/deepseek-coder-1.3b-instruct', 'Generar ejemplos y corregir fragmentos de código.'],
  ['meta-llama/Llama-3.2-1B-Instruct', 'Responder preguntas y resumir textos breves.'],
  ['google/gemma-3-1b-it', 'Redactar y reescribir textos cortos.'],
]);
USOS.set('unsloth/Llama-3.2-1B-Instruct', USOS.get('meta-llama/Llama-3.2-1B-Instruct'));
USOS.set('unsloth/gemma-3-1b-it', USOS.get('google/gemma-3-1b-it'));

export function describirModelo(repo) {
  return USOS.get(repo) ?? 'Sin recomendación para este modelo.';
}
