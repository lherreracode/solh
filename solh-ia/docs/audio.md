# Audio en CPU (`crates/ia-audio`)

La base de los modelos de voz de IA LH (plan: `so/docs/solh-ia/odd/tasks/voz.md`, tarea V0-T1). No usa la GPU ni bibliotecas de audio:
está todo escrito en Rust para que usar los modelos no dependa de Python. Los cálculos van en `f64`; las señales entran y salen en `f32`.

| Módulo | Qué hace |
|---|---|
| `wav` | Lee y escribe WAV. Lee PCM de 16 bits y float de 32 (también con cabecera extensible), de 1 a 8 canales, y los promedia a mono. Escribe PCM de 16 bits y float de 32, mono. |
| `remuestreo` | Cambia la frecuencia (sinc con ventana de Kaiser, por fases). Sirve para llevar cualquier WAV a 16 kHz (Whisper) y para dejar la salida de Kokoro (24 kHz) en la frecuencia pedida. |
| `fft` | FFT para cualquier largo: radix 2 y, para el resto (400 en Whisper, 20 en la iSTFT de Kokoro), Bluestein. |
| `ventana`, `stft` | Hann periódica y simétrica; STFT e iSTFT con la convención de `torch.stft` y `torch.istft` (reflejo en los bordes, `onesided`). |
| `mel` | Banco mel de Slaney y el log-mel de Whisper (`WhisperFeatureExtractor`: 80 bandas, o 128 en `large-v3`). |

## Qué se rechaza (el archivo viene de afuera)

`leer_wav` no se fía de la cabecera: compara cada tamaño con lo que hay, usa aritmética comprobada, limita los datos a 1 GiB, los
canales a 8 y la frecuencia a 384 kHz, y rechaza lo que no entiende con un mensaje que dice qué convertir:

- PCM de 8 o 24 bits, A-law, μ-law, ADPCM, float de 64 bits y RF64 → «Formato de audio no soportado» (por ejemplo,
  `ffmpeg -i entrada.wav -c:a pcm_s16le salida.wav`).
- Cabecera dañada, `data` antes de `fmt`, alineación de bloque que no cierra, sin muestras, o NaN/infinito en un float → «El archivo
  WAV no es válido».
- Un `data` que declara más bytes de los que hay (grabaciones cortadas o en vivo, con largo `0xFFFFFFFF`) se lee hasta el final.

El remuestreo y la FFT también limitan lo que piden (fases, tamaño del filtro, largo de la salida) antes de reservar memoria.

## Pruebas y referencias

```sh
export PATH=$HOME/.cargo/bin:$PATH
cargo test --locked -p ia-audio
cargo clippy --locked -p ia-audio --all-targets -- -D warnings
```

- **FFT**: contra una DFT directa en varios largos (incluidos 400 y 20), ida y vuelta, y los casos reales e impares.
- **STFT/iSTFT**: contra una STFT hecha a mano (con el reflejo escrito de otra forma) e ida y vuelta con los parámetros de Whisper
  (400/160) y de Kokoro (20/5).
- **Banco mel de 80 bandas**: contra los `mel_filters` oficiales de `openai/whisper-tiny`
  (`pruebas/fixtures/audio/mel80.f32`, tomado de su `preprocessor_config.json`, licencia Apache 2.0); diferencia máxima medida de la
  fórmula en Python: 1,3e-9. El de 128 bandas (`large-v3`) no tiene matriz oficial publicada (la librería la calcula al cargar): se
  prueba por forma y por centros crecientes, con el mismo código que ya coincide en 80.
- **Log-mel de Whisper**: contra `pruebas/fixtures/audio/logmel-oraculo.f32`, que genera `herramientas/referencia-audio.py` con
  Python puro (DFT directa, sin numpy ni librosa) siguiendo los pasos de `WhisperFeatureExtractor`. Es un oráculo independiente del
  código en Rust, pero lo escribió la misma persona que el código: **no reemplaza** la comparación contra `transformers` con audio
  real, que se hace en V1-T7 (el codificador de Whisper en `tiny`).
- **WAV**: ida y vuelta, estéreo a mono, cabecera extensible, bloques desconocidos con relleno impar, los rechazos, y una prueba que
  corta y altera un archivo válido en cada posición de la cabecera para comprobar que nunca entra en pánico.

Regenerar los fixtures (hace falta bajar el `preprocessor_config.json` de `openai/whisper-tiny`):

```sh
herramientas/referencia-audio.py mel preprocessor_config.json pruebas/fixtures/audio/mel80.f32
herramientas/referencia-audio.py logmel pruebas/fixtures/audio/mel80.f32 pruebas/fixtures/audio/logmel-oraculo.f32
```

La señal de `logmel` (1 s a 16 kHz, dos senos) tiene que ser la misma que `senal()` en `crates/ia-audio/src/mel.rs`.
