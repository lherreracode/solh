# Diseño de juego de LH Piloto 2.0

## Bucle y reglas

Campaña de 20 niveles de scroll vertical en cuatro capítulos de cinco misiones: mar, selva, desierto y noche de tormenta. La simulación avanza a 60 pasos fijos por segundo con semilla propia; la entrada, el audio y el dibujo no alteran las reglas. El jugador tiene tres vidas, cuatro niveles de potencia, escoltas, rizos limitados y una habilidad por aeronave nueva. La puntuación, los récords y los desbloqueos son persistentes.

## Aeronaves

| Id | Nombre | Habilidad | Desbloqueo |
|---|---|---|---|
| `lh-classic` | LH-01 Classic | Ninguna; conserva el comportamiento de la 1.0 | Disponible desde el inicio |
| `lh-thunder` | LH-02 Thunder | Descarga eléctrica | Derrotar a Poseidón (nivel 5) |
| `lh-ghost` | LH-03 Ghost | Camuflaje | Derrotar a Coloso (nivel 10) |
| `lh-viper` | LH-04 Viper | Aceleración extrema | Derrotar a Anubis (nivel 15) |
| `lh-phoenix` | LH-05 Phoenix | Escudo de renacimiento | Derrotar a Omega (nivel 20) |
| `lh-omega` | LH-06 Omega | Cañón de plasma | Completar la campaña sin continuaciones ni asistencias |

Classic es la referencia: velocidad 1,7, daño y cadencia ×1, sin inercia ni HUD de habilidad. Las otras cinco tienen tablas de potencia propias, pero no sustituyen a las originales. Las habilidades usan el reloj de simulación: se detienen en pausa y no se recargan mientras no se llama a `paso`. `E` activa la habilidad; `C` es alto contraste y `X`/`Shift`/`K` el rizo.

## Jefes y minijefes

Los 16 minijefes (`?minijefes`) ocupan los niveles 1–4, 6–9, 11–14 y 16–19; los cuatro jefes principales (`?jefes`) sustituyen solo a los jefes originales de los niveles 5, 10, 15 y 20. Con `?clasico` (o `?sin-jefes` / `?sin-minijefes`) la campaña es la original de la versión 1.0. Los minijefes y jefes nuevos tienen fases, componentes destructibles, escudos, puntos débiles y premios únicos por id.

## Escenarios

Mar (1–5), selva (6–10), desierto (11–15) y noche de tormenta (16–20). Cada capítulo tiene paleta, terreno, enemigos y banda sonora propios. El clima y la iluminación son decorativos: no cambian trayectorias ni dificultad.

## Progresión y recompensas

Los premios originales son P (potencia), E (escoltas), R (rizo) y V (vida), más una vida cada 50.000 puntos. El registro ampliado de 16 premios y los ocho niveles de potencia son experimentales y no se activan por omisión. Los desbloqueos de aeronaves se evalúan con eventos reales de final de jefe o de campaña y se guardan en un perfil versionado que migra los récords anteriores.

## Modos de juego

Todos guardan sus propios récords; las reglas están en `ui/piloto/interfaz/modos.js` y el motor no sabe de modos.

| Modo | Qué cambia | ¿Avanza la campaña? |
|---|---|---|
| Campaña | Los 20 niveles, con pantalla de resultados entre uno y otro | Sí |
| Arcade | Los niveles encadenados sin pantallas intermedias; vidas, puntos y armas pasan de uno al siguiente | Sí |
| Supervivencia | Una sola vida y ninguna vida extra por puntos | Sí |
| Boss Rush | Los cuatro jefes (5, 10, 15 y 20) seguidos y sin oleadas; el nivel del mapa no importa | No |
| Contrarreloj | Un nivel en 2:30; al agotarse el tiempo la partida termina, y cada segundo que sobra suma 50 puntos | Sí |
| Entrenamiento | Sin daño, sin récords, sin estadísticas ni logros; cualquier nivel | No |

## Interfaz y audio

La interfaz (por omisión; `?clasico` la apaga) sustituye el título y el pie por 18 pantallas: presentación, menú, mapa, hangar, bloqueados, modos, jefes, medallas, récords, logros, estadísticas, configuración, HUD, pausa, resultados, victoria, game over y créditos. Los seis modos inician partida real (ver «Modos de juego»). Las estadísticas que el motor no registra se dejan en «—» en lugar de inventarse. Abrir cualquier menú detiene la simulación.

`?audio` sustituye el sintetizador original por diez canales de mezcla, música que cambia con el estado de la partida y efectos con posición horizontal. Es decorativo: no altera colisiones, ritmo de oleadas ni puntuación. Con `?clasico` la experiencia es la de la 1.0.

## Interfaces

El título y el HUD de combate siguen en Canvas para conservar la presentación original. La interfaz de la etapa 16, activada por omisión, añade 18 pantallas HTML/CSS para menú, hangar, mapa, resultados y opciones; no sustituye al combate ni duplica el bucle de simulación. El audio de la etapa 17, cuando se activa, se alimenta de los eventos del motor sin alterarlos.
