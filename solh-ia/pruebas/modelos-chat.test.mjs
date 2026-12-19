import assert from 'node:assert/strict';
import { test } from 'node:test';
import { describirModelo } from '../ui/ia/modelos.js';

test('los modelos conocidos tienen recomendaciones breves según su uso', () => {
  const modelos = [
    ['Qwen/Qwen2.5-Coder-0.5B-Instruct', /fragmentos cortos/],
    ['Qwen/Qwen2.5-Coder-1.5B-Instruct', /scripts/],
    ['Qwen/Qwen2.5-Coder-3B-Instruct', /funciones/],
    ['Qwen/Qwen2.5-Coder-7B-Instruct', /refactorizar/],
    ['Qwen/Qwen3-0.6B', /consultas generales/],
    ['TinyLlama/TinyLlama-1.1B-Chat-v1.0', /conversaciones sencillas/],
    ['deepseek-ai/deepseek-coder-1.3b-instruct', /código/],
    ['unsloth/Llama-3.2-1B-Instruct', /resumir/],
    ['unsloth/gemma-3-1b-it', /reescribir/],
  ];
  for (const [repo, uso] of modelos) assert.match(describirModelo(repo), uso, repo);
});

test('un modelo desconocido no hereda las capacidades de otro autor', () => {
  assert.equal(describirModelo('otro/Qwen3-0.6B'), 'Sin recomendación para este modelo.');
});
