# Privacidad

TintaVoz no envía tu voz, tus textos ni ningún dato tuyo a nadie. No tiene cuentas, estadísticas ni publicidad.

- **Internet:** solo se conecta cuando pulsas **Descargar modelo de voz**. Baja los archivos de [Hugging Face](https://huggingface.co/privacy), que, como cualquier web, ve tu dirección IP.
- **Micrófono:** solo está abierto mientras dictas. La voz se transcribe en tu PC.
- **Archivos que transcribes:** se leen y se transcriben en tu PC, sin cambiarlos ni copiarlos. El texto está solo en memoria hasta que pulsas guardar, y se guarda donde tú elijas.
- **En tu disco:** los ajustes y tus palabras, en `datos\ajustes.json`. La voz del último dictado queda en `datos\pendiente.voz` solo hasta que se transcribe. El historial no se guarda. La carpeta `datos` está junto al programa; puedes abrirla, cambiarla o borrarla cuando quieras.
- **Versión de Microsoft Store:** esa carpeta y el modelo están en `%LOCALAPPDATA%\Packages`, en la carpeta de TintaVoz, y Windows los borra al desinstalarla. Puedes quitarle el micrófono en Configuración > Privacidad y seguridad > Micrófono. Microsoft puede recoger datos de instalación y de fallos según [su propia política](https://privacy.microsoft.com/privacystatement).
- **Teclado:** consulta si está pulsada la tecla de dictar. Durante un dictado, y después para que «borra eso» no borre algo tuyo, mira también si se pulsa cualquier otra, sin guardar cuál.

## English

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. The only connection is the voice model download from [Hugging Face](https://huggingface.co/privacy), started by a button. Speech and the files you choose are transcribed on your PC, and there are no accounts or telemetry. Settings, your word list and, until it is transcribed, the last recording are stored on your PC: next to the program or, in the Microsoft Store version, in its app data folder, which Windows deletes on uninstall. You can turn off microphone access in Windows Settings. Microsoft may collect Store install and crash data under [its own policy](https://privacy.microsoft.com/privacystatement).
