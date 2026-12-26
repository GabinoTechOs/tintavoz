# TintaVoz

Dictado por voz para Windows 11, en español. Mantienes una tecla, hablas y el texto aparece donde estés escribiendo. También pasa a texto vídeos y audios. Funciona en tu PC, sin internet, sin cuenta y sin suscripción.

*[English below](#english)*

![Ventana de TintaVoz](docs/ventana.jpg)

## Descargar

**[Instalar TintaVoz desde Microsoft Store](https://apps.microsoft.com/detail/9PH49LN1X7RG)**

Gratis, para Windows 11 (x64). Es la forma más fácil: va firmada por Microsoft y se actualiza desde la Store. Al abrirla, pulsa **Descargar modelo de voz** (660 MB, una sola vez). Después mantén **Ctrl derecho**, habla cuando el punto se ponga rojo y suelta.

### Sin instalar, en un ZIP

**[Descargar el ZIP](https://github.com/GabinoTechOs/tintavoz/releases/latest)**

1. Descomprime el ZIP en una carpeta fija donde puedas escribir, por ejemplo `C:\TintaVoz`. No sirve Archivos de programa.
2. Abre `tintavoz.exe` y pulsa **Descargar modelo de voz**. Son 660 MB, una sola vez.
3. Mantén **Ctrl derecho**, habla cuando el punto se ponga rojo y suelta.

El programa del ZIP no está firmado, así que Windows puede avisar de que el editor es desconocido. En la página de descarga está el SHA-256 para comprobar el archivo.

## Qué hace

- **Escribe en el programa que tengas delante**, letra a letra. No toca el portapapeles.
- **Manos libres:** dos toques a la tecla empiezan y otro toque acaba. Escape cancela.
- **Órdenes habladas:** «punto y aparte», «nueva línea», «nuevo párrafo», «punto y coma», «abrir comillas», «cerrar comillas», «abrir paréntesis», «cerrar paréntesis» y «borra eso».
- **Tus palabras:** le enseñas cómo se escriben los nombres que entienda mal.
- **No pierde lo dictado:** si la transcripción falla o el PC se apaga, guarda la voz y puedes reintentarlo.

## Transcribir un vídeo o un audio

![Transcripción de un vídeo](docs/archivo.jpg)

Suelta el archivo en la ventana, o elígelo en la pestaña **Transcribir archivo**. Sale el texto por frases, con sus tiempos. Lo corriges ahí mismo y lo guardas como texto (`.txt`) o subtítulos (`.srt`).

- **Audio:** MP3, M4A, WAV, FLAC, OGG y OPUS, como las notas de voz. **Vídeo:** MP4, MOV, MKV y WEBM. No hay que instalar nada más.
- **Puedes seguir dictando:** el archivo se para mientras dictas y luego sigue.
- **Aquí no valen las órdenes habladas**, pero sí tus palabras.
- Si ya existe un archivo con ese nombre, pregunta antes de reemplazarlo.

## Velocidad

Con un Ryzen 7 5800X, sin usar la tarjeta gráfica:

| Voz | Tiempo en transcribirla |
|---|---|
| 3,5 s | 0,14 s |
| 8,4 s | 0,27 s |
| 76 s | 2,33 s |
| Un archivo de 1 h y 13 min | 2 min y 31 s |

Medido con una voz sintética en español. Abierto ocupa unos 800 MB de memoria, casi todo por el modelo; al transcribir un archivo sube a 1,1 GB, dure lo que dure.

## Privacidad

- La voz se transcribe en tu PC. Solo usa internet para bajar el modelo de Hugging Face, cuando pulsas el botón.
- El micrófono solo está abierto mientras dictas.
- Los archivos que transcribes no se copian ni se cambian. El texto solo se guarda si pulsas guardar.
- El historial está en memoria y se borra al cerrar. La voz se guarda en `datos\pendiente.voz` solo hasta que se transcribe.
- Para detectar la tecla, consulta si está pulsada; no intercepta ni guarda lo que escribes. Durante un dictado, y después para que «borra eso» no borre algo tuyo, mira también si se pulsa cualquier otra tecla, sin guardar cuál.

Más detalle en [PRIVACIDAD.md](PRIVACIDAD.md).

## Desinstalar

**Versión de Microsoft Store:** desinstálala desde Configuración > Aplicaciones. Windows borra también sus datos y el modelo.

**Versión en ZIP:** desmarca **Abrir al encender el PC**, cierra TintaVoz desde el icono junto al reloj y borra su carpeta. No deja nada más en el PC.

## Límites

- Solo admite letras del español y del inglés. Las palabras sueltas muy cortas pueden salir en inglés.
- No puede escribir en programas abiertos como administrador: te avisa y deja el texto listo para copiar.
- Los saltos de línea se envían como Mayús+Intro, para que un chat no mande el mensaje a medias.
- No distingue quién habla. Con música de fondo o varias personas a la vez puede equivocarse más.
- Los vídeos con sonido AC3 o DTS, comunes en películas, no se pueden leer si Windows no trae ese códec: te avisa.
- Se ha probado en un solo PC. Si algo falla en el tuyo, [cuéntalo](https://github.com/GabinoTechOs/tintavoz/issues).

## Compilar

Necesitas Windows 11, [Rust](https://rustup.rs) y las herramientas de C++ de Visual Studio 2022.

```powershell
cargo build --release
cargo test
```

Cada cambio se compila y se prueba en [GitHub Actions](https://github.com/GabinoTechOs/tintavoz/actions). `paquete\preparar.ps1` crea el ZIP y `paquete\tienda.ps1`, el paquete para Microsoft Store ([cómo se publica](paquete/tienda/PUBLICAR.md)).

## Code signing policy

Las descargas de GitHub **todavía no están firmadas**; la versión de Microsoft Store la firma Microsoft. TintaVoz va a solicitar la firma gratuita para proyectos de código abierto de [SignPath Foundation](https://signpath.org). Cuando esté activa:

- Solo se firmará lo que GitHub Actions compile a partir de este repositorio.
- Cada versión necesitará una aprobación manual.
- Autor, revisor y responsable de aprobar las firmas: [GabinoTechOs](https://github.com/GabinoTechOs).
- Privacidad: [PRIVACIDAD.md](PRIVACIDAD.md). This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

## Créditos

- Modelo de voz: [Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3), de NVIDIA, [convertido a ONNX](https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx) por istupakov. Licencia [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Se descarga aparte; no va en este repositorio.
- Motor: [ONNX Runtime](https://github.com/microsoft/onnxruntime), de Microsoft (MIT), con [ort](https://github.com/pykeio/ort).
- Archivos de audio y vídeo: los descodifica Windows (Media Foundation). Para los `.ogg`, [lewton](https://github.com/RustAudio/lewton) y [ogg](https://github.com/RustAudio/ogg).
- [Handy](https://github.com/cjpais/Handy) sirvió de referencia para saber qué problemas evitar. TintaVoz no usa su código.

Código con licencia [MIT](LICENSE).

## English

TintaVoz is offline voice dictation for Windows 11, built for Spanish. Hold Right Ctrl, speak, release, and the text is typed into the focused app. It also transcribes audio and video files, with editable timestamps and `.txt`/`.srt` export. It is written from scratch in Rust, runs NVIDIA's Parakeet TDT 0.6B v3 on the CPU, never touches the clipboard, and only goes online to download the model (660 MB) when you ask. The interface is in Spanish and output is limited to Spanish and English letters. Install it free from the [Microsoft Store](https://apps.microsoft.com/detail/9PH49LN1X7RG), or download the portable, unsigned build from [Releases](https://github.com/GabinoTechOs/tintavoz/releases/latest).
