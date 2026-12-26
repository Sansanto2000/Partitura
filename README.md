# Partituras

Editor minimalista para escribir melodías, imprimirlas y escucharlas tarareadas. Autor: Santiago Ponte.

## Usar

Descargá `dist/partituras.html` y abrilo con doble clic. Funciona sin internet y sin instalar nada, en una versión actual de Firefox, Chrome o Edge.

El trabajo se guarda solo en el navegador. Para conservarlo o llevarlo a otro equipo usá **☰ → Guardar archivo**.

## Pantalla

La partitura ocupa toda la ventana. Abajo está el dock para escribir; al seleccionar una nota aparece su menú (alteraciones, ligadura, acorde, letra, repetición y borrar). En **⚙** están el autor, la clave, la armadura, el compás, el tempo, el papel y el tema claro u oscuro.

## Qué hace

- Un pentagrama en clave de sol o fa, con armadura, compás y tempo.
- Redonda a semicorchea, silencios, puntillo, tresillos y repeticiones.
- Ligaduras (`T`): entre notas iguales prolongan el sonido; entre distintas, se cantan de corrido. Seleccioná varias para un solo arco.
- Acordes y letra.
- Compases y barras automáticos; resalta en amarillo los que no cierran.
- Tarareo desde el comienzo o desde la nota seleccionada.
- Impresión o PDF en A4 o Carta, y hojas pentagramadas en blanco.

## Atajos

| Tecla | Acción |
|---|---|
| `C D E F G A B` | Do Re Mi Fa Sol La Si |
| `1` a `5` | Redonda, blanca, negra, corchea, semicorchea |
| `↑` `↓` (`Shift`: octava) | Cambiar la altura |
| `←` `→` (`Shift`: seleccionar) | Moverse |
| `+` `-` `N` | Sostenido, bemol, becuadro |
| `.` `R` `T` `V` | Puntillo, silencio, ligadura, tresillo |
| `K` `L` | Acorde, letra |
| `[` `]` | Repetición |
| `Espacio` | Tararear o detener |
| `Ctrl` + `C X V A Z Y S O P` | Copiar, cortar, pegar, todo, deshacer, rehacer, guardar, abrir, imprimir |

Con el cursor al final, la figura elegida se aplica a la próxima nota, y flechas y alteraciones corrigen la última.

## Límites de esta versión

- Una sola voz: no hay piano ni acordes en el pentagrama.
- No importa ni exporta MusicXML o MIDI.
- El tempo, la armadura y el compás valen para toda la pieza.
- No hay casillas de 1.ª y 2.ª vez.

## Desarrollar

Requiere Rust (con `rustup`) y Python 3.

```sh
./build.sh                                        # genera dist/partituras.html
cargo test --manifest-path core/Cargo.toml        # pruebas del núcleo
node tests/ui.js                                  # prueba en navegador (requiere Playwright)
```

- `core/`: modelo, edición, maquetado y reproducción en Rust, compilado a WebAssembly.
- `web/`: interfaz, audio e impresión.
- `docs/apps-similares.md`: referencias para revisar.

Los signos musicales provienen de [Bravura](https://github.com/steinbergmedia/bravura), licencia SIL OFL 1.1 (`licenses/`).
