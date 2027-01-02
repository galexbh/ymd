# El CI y los tiempos de compilación

Qué tiene que tardar cada parte, cómo se reparte y qué se midió antes de decidirlo. Las reglas de los repositorios están en [`repositorios.md`](repositorios.md).

Ninguna prueba se quita para ir más rápido.

## Requisitos

| #   | Requisito                                                                                                                                                       | Cómo se comprueba                                                                                                                                                                                                           |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| C1  | El CI de un PR tarda 6,5 min o menos                                                                                                                            | La mediana de cinco ejecuciones                                                                                                                                                                                             |
| C2  | La ventana se revisa en trabajos a la vez: revisión y compilación, pruebas con cobertura, y navegador en tres partes                                            | Las tres partes suman las pruebas de `pnpm e2e --list`                                                                                                                                                                      |
| C3  | Las capturas se comparan, en Windows, con las de `e2e/__screenshots__/win32`. Los demás sistemas hacen las mismas pruebas sin comparar, porque su letra es otra | Un color cambiado hace fallar `snapshots`. Una captura sin referencia, también. Se admite un 0,05 % de píxeles distintos: con el 1 % de antes pasó un texto cambiado, y con la sensibilidad normal no se veía un color leve |
| C5  | El formato de Rust se revisa una sola vez, en Linux                                                                                                             | Un archivo mal formateado hace fallar el trabajo                                                                                                                                                                            |
| C7  | Las cachés caben en los 10 GB de GitHub: las que se sustituyen se borran cuando `main` guarda las nuevas                                                        | El tamaño total después de una versión                                                                                                                                                                                      |
| C10 | Publicar Windows no pasa de 12 min                                                                                                                              | `release.yml`                                                                                                                                                                                                               |
| C11 | El CI no baja de nuevo los paquetes de Ubuntu que ya bajó                                                                                                       | El registro dice `Need to get 0 B`, y queda instalada la misma lista                                                                                                                                                        |

Un PR no revisa lo que no toca, y `main` lo revisa todo menos la extensión, que casi nunca cambia: también ahí corre solo si cambia ella o algo que usa.

## Lo que se midió

En las máquinas de GitHub, el 1 de enero de 2027. Las pruebas de Rust en Windows:

| Cómo                                                                 | Ejecutar las pruebas |
| -------------------------------------------------------------------- | -------------------: |
| `cargo test`, como estaba: 4 a la vez                                |                249 s |
| 8 a la vez                                                           |                219 s |
| 16 a la vez                                                          |                256 s |
| `cargo-nextest`, 8 a la vez                                          |                215 s |
| La carpeta temporal en el disco rápido, 4 a la vez                   |                214 s |
| **La carpeta temporal en el disco rápido, 8 a la vez**               |            **148 s** |
| La carpeta temporal en el disco rápido y `cargo-nextest`, 8 a la vez |                104 s |

Con eso y los trabajos a la vez, el PR que lo cambió todo pasó de unos 12 minutos a 5,4, sin contar lo que se espera por una máquina. Lo que más tarda ahora es Rust en Windows, 312 s. GitHub da 20 máquinas a la vez a toda la organización: con varios PR abiertos a la vez, los últimos trabajos esperan.

Los paquetes de Ubuntu que Tauri necesita son 68 MB. En 75 trabajos de ese día tardaron 34 s de mediana, pero dos pasaron de 12 minutos: el servidor los daba a unos 100 KB/s, y el PR entero esperaba por ellos. Ahora salen de la caché, con la lista de `apt`, y tardan de 18 a 25 s sin bajar nada. Dar a `apt` los archivos sin la lista no servía: volvía a bajar 52 MB. Lo que se publica los sigue bajando, para llevar el WebKit del día.

Lo que frenaba era el disco del sistema. Lo que se decidió no usar:

- **`cargo-nextest`.** Sobre lo elegido baja otros 44 s, que no cambian lo que se espera por un PR. A cambio es una herramienta más, y las pruebas que comparten una carpeta por archivo tendrían que dejar de hacerlo.
- **`rust-lld`** para enlazar en Windows. Volver a enlazar las pruebas baja de 61 a 55 s en GitHub, y en una PC de 16 hilos se queda dentro de la variación de una medida a otra.
- **Cuatro navegadores a la vez.** El escenario de Karaoke se dibuja sin tarjeta gráfica: con cuatro, las pruebas se pasan de su tiempo, y no acaban antes que con dos.
- **Máquinas de pago y cachés de terceros.** Cuestan, o son alguien más en quien confiar.

## Cómo se compila lo que se publica

Los perfiles están en `src-tauri/Cargo.toml`. El instalador de Windows, compilado de seis maneras en la misma PC el 1 de enero de 2027:

| `opt-level`                | Enlazado   | Unidades |   Instalador |      Programa |
| -------------------------- | ---------- | -------: | -----------: | ------------: |
| `s`, como estaba           | `thin`     |        4 |     7.372 KB |     27.674 KB |
| `s`                        | `fat`      |        1 |     7.513 KB |     25.960 KB |
| `z`                        | `fat`      |        1 |     6.828 KB |     22.822 KB |
| `z`                        | `thin`     |        4 |     6.791 KB |     24.729 KB |
| `z`                        | `thin`     |        1 |     6.549 KB |     23.434 KB |
| **`z`, y `3` en lo lento** | **`thin`** |    **1** | **6.561 KB** | **23.475 KB** |

El enlazado completo hace el programa más pequeño, pero el instalador se comprime peor y tarda el doble en compilar.

Con `z` en todo, sumar una descarga tardaba un 50 % más, y cifrar un video grande para Telegram un 19 %. Con `3` en esas cinco piezas quedan un 21 % y un 20 % más rápidas que antes. Abrir el programa y descomprimir tardan lo mismo.

Compilados en GitHub, frente a los publicados de la 0.25.0, que no llevaban los escenarios:

| Paquete    |    0.25.0 |     Ahora | Diferencia |
| ---------- | --------: | --------: | ---------: |
| `.exe`     |  7.352 KB |  6.550 KB |    −10,9 % |
| `.dmg`     | 21.375 KB | 19.381 KB |     −9,3 % |
| `.deb`     | 11.264 KB | 10.257 KB |     −8,9 % |
| `AppImage` | 87.030 KB | 86.090 KB |     −1,1 % |

El AppImage lleva dentro WebKit y sus bibliotecas, que no compila ymd. Windows tarda 6,3 min en total, con un límite de 12.
