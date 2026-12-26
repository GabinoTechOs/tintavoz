# Publicar en Microsoft Store

La Store firma gratis el paquete MSIX al publicarlo. Esa firma no vale para el `.exe` del ZIP de GitHub.

## Pasos

1. En [Partner Center](https://partner.microsoft.com/dashboard), **Aplicaciones y juegos > Nuevo producto > MSIX o PWA**, y reserva el nombre **TintaVoz**.
2. En **Identidad del producto**, copia los tres datos en `identidad.local.json`, con la forma de `identidad.json`. Ese archivo no se sube a GitHub:
   - `nombre`: Package/Identity/Name
   - `editor`: Package/Identity/Publisher (empieza por `CN=`)
   - `editorVisible`: Package/Properties/PublisherDisplayName
3. Ejecuta `cargo build --release` y `paquete\tienda.ps1`. Deja el `.msix` en `target\tienda`. El que crea GitHub, **TintaVoz-Store**, lleva una identidad de prueba y no se puede subir a la Store.
4. Comprueba que `PRIVACIDAD.md` está al día en `main`: la ficha enlaza a esa página.
5. Sube el `.msix`, pega los textos de abajo, contesta la clasificación por edades y envía.

La Store no admite versiones que empiecen por 0, así que el paquete suma 1 a la primera cifra: la 0.2.0 es la 1.2.0.0.

## Probarlo antes en un PC

Activa el **Modo de desarrollador** en la configuración de Windows, cierra cualquier otra TintaVoz y, tras `tienda.ps1`:

```powershell
Add-AppxPackage -Register .\target\tienda\paquete\AppxManifest.xml
```

Se quita como cualquier aplicación. Después se puede apagar el modo de desarrollador.

## Ficha

- **Precio:** gratis. **Categoría:** Productividad. **Idioma:** español (España).
- **Política de privacidad:** https://github.com/GabinoTechOs/tintavoz/blob/main/PRIVACIDAD.md
- **Sitio web:** https://github.com/GabinoTechOs/tintavoz
- **Soporte:** https://github.com/GabinoTechOs/tintavoz/issues
- **Imágenes:** en `imagenes`, las dos capturas y `icono-300.png` como icono 1:1.
- **Términos de búsqueda:** dictado, dictado por voz, voz a texto, transcribir audio, transcribir vídeo, subtítulos, sin internet

### Descripción

Necesita descargar una vez un modelo de voz de 660 MB (Parakeet, de NVIDIA, alojado en Hugging Face). Se baja con un botón al abrirla por primera vez; después funciona sin internet.

TintaVoz escribe lo que dices. Mantienes una tecla, hablas y el texto aparece donde estés escribiendo: un correo, un chat o un documento. También pasa a texto tus vídeos y audios.

Todo se hace en tu PC. Sin cuenta, sin suscripción y sin anuncios.

• Dicta en cualquier programa, salvo los abiertos como administrador.
• Manos libres: dos toques para empezar y uno para acabar.
• Órdenes habladas: «punto y aparte», «nueva línea», «borra eso» y más.
• Tus palabras: enséñale cómo se escriben los nombres que entienda mal.
• Transcribe MP3, M4A, WAV, FLAC, OGG, OPUS, MP4, MKV y WEBM, corrige el texto y guárdalo como texto o subtítulos.

La interfaz está en español. Reconoce español e inglés. No distingue quién habla.

TintaVoz es de código abierto (MIT). Modelo de voz: Parakeet TDT 0.6B v3, de NVIDIA, con licencia CC BY 4.0.

### Por qué usa `runFullTrust`

Para el cuadro de opciones de envío, en inglés:

> TintaVoz is a Win32 desktop app (Rust). It needs full trust to type the dictated text into the app the user has in front (SendInput), to detect the push-to-talk key while another app is focused (GetAsyncKeyState; keystrokes are never stored or sent) and to show its notification area icon. It does not install drivers or services and never asks for elevation.

### Notas para la certificación

> No account is needed. 1) Open TintaVoz and press "Descargar modelo de voz" (660 MB, one time, from huggingface.co). 2) When the download ends, wait about 10 seconds, open Notepad, hold Right Ctrl, speak in Spanish or English, and release: the text is typed into Notepad. 3) The "Transcribir archivo" tab transcribes an audio or video file. The microphone is open only while dictating. Closing the window keeps the app in the notification area; right-click its icon and choose "Salir" to exit. The model files contain data only, no executable code, and are checked with SHA-256. The interface is in Spanish.
