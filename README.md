<p align="center"><img src="site/img/isla.webp" alt="" width="360"></p>

<h1 align="center">Ferrite Launcher</h1>

<p align="center">
  El launcher de Minecraft: Java Edition hecho en Rust.<br>
  Gratis y de código abierto, para Windows, macOS y Linux.
</p>

<p align="center">
  <a href="https://github.com/thecloudff7/ferrite-launcher/releases/latest"><img src="https://img.shields.io/github/v/release/thecloudff7/ferrite-launcher?label=versi%C3%B3n&color=3f8529" alt="Última versión"></a>
  <a href="https://github.com/thecloudff7/ferrite-launcher/actions/workflows/ci.yml"><img src="https://github.com/thecloudff7/ferrite-launcher/actions/workflows/ci.yml/badge.svg" alt="Estado del CI"></a>
</p>

<p align="center">
  <a href="https://github.com/thecloudff7/ferrite-launcher/releases/latest"><b>Descargar</b></a> ·
  <a href="https://thecloudff7.github.io/ferrite-launcher/">Web</a> ·
  <a href="https://github.com/thecloudff7/ferrite-launcher/issues">Avisar de un fallo</a> ·
  <a href="DESARROLLO.md">Desarrollo</a>
</p>

![Biblioteca de Ferrite Launcher con las instancias agrupadas](site/img/biblioteca-grass.webp)

## Qué hace

- **Instancias separadas.** Cada una con su versión de Minecraft, sus mods, sus mundos y su memoria. Con Vanilla, Fabric, Quilt, Forge o NeoForge, y en grupos o favoritas.
- **Modpacks.** Se buscan e instalan desde Modrinth y CurseForge, o se importan de un `.mrpack` o un `.zip`.
- **Importar de Prism Launcher y MultiMC.** Copia tus instancias con sus mods, mundos, ajustes e icono, sin tocar las originales.
- **Mods, resource packs y shaders.** Se activan, se desactivan y se actualizan de uno en uno o todos a la vez, con las versiones de Modrinth.
- **Java automático.** Descarga el que necesita cada versión (Temurin, Zulu o el de Mojang) o usa el que ya tengas. También se puede fijar uno por instancia.
- **Copias en tu Google Drive.** De los mundos y la configuración que elijas, para restaurarlas en este PC o en otro.
- **Cuenta del launcher, opcional.** Lleva tu lista de instancias y tus horas de juego a otro PC.
- **Y además:** servidores por instancia, estadísticas de juego, consola, cuatro paletas de color y actualizaciones automáticas firmadas.

| Modpacks de Modrinth y CurseForge | Mods con actualizaciones |
| --- | --- |
| ![Búsqueda de modpacks en Modrinth](site/img/modrinth.webp) | ![Gestor de mods con tres actualizaciones](site/img/mods.webp) |

## Instalar

Descarga el archivo de tu sistema desde la [última versión](https://github.com/thecloudff7/ferrite-launcher/releases/latest):

| Sistema | Archivo | Notas |
| --- | --- | --- |
| Windows 10 y 11 (64 bits) | `x64-setup.exe` o `.msi` | Si sale SmartScreen: «Más información» y «Ejecutar de todas formas». |
| macOS (Apple Silicon) | `.dmg` | La app no está firmada. Clic derecho y Abrir; desde macOS 15, Ajustes del Sistema → Privacidad y seguridad → «Abrir igualmente». |
| Linux (x86-64) | `.AppImage` o `.deb` | Al AppImage hay que darle permiso de ejecución: `chmod +x`. |

Después se actualiza solo: avisa cuando hay versión nueva y la instala desde dentro.

Para jugar, entra con la cuenta de Microsoft en la que tienes Minecraft: Java Edition.

## En la terminal

`ferrite` es el mismo launcher sin ventana: usa las mismas instancias, cuentas y horas de juego que la app.

![Ferrite en la terminal, con las instancias a la izquierda y el registro del juego a la derecha](.github/img/terminal.png)

Sin nada más abre la interfaz, que se maneja con el teclado (`?` enseña las teclas) o con el ratón. También tiene órdenes directas:

```sh
ferrite jugar gtnh                       # basta con parte del nombre; sin nombre, la última
ferrite nueva "Mi mundo" --loader fabric
ferrite buscar optimized                 # modpacks de Modrinth
ferrite instalar fabulously-optimized    # o un .mrpack, un .zip o una instancia de Prism
ferrite mods gtnh actualizar
ferrite lista --json
```

`ferrite --help` las enseña todas. De momento hay que compilarlo, y basta con tener Rust:

```sh
cargo install --git https://github.com/thecloudff7/ferrite-launcher ferrite-cli
```

Las copias en Drive, la cuenta del launcher y buscar en CurseForge siguen siendo solo de la app.

## Privacidad

Los accesos de Microsoft y de Google se guardan solo en tu ordenador. La cuenta del launcher guarda tu correo, la lista de instancias y las horas de juego; nunca mundos, mods ni tokens. En Google Drive, el launcher solo ve los archivos que ha creado él. El detalle está en la [política de privacidad](https://thecloudff7.github.io/ferrite-launcher/privacidad.html).

## Compilar desde el código

Hacen falta Rust estable, Node 22, pnpm y los [requisitos de Tauri](https://tauri.app/start/prerequisites/) de tu sistema.

```sh
git clone https://github.com/thecloudff7/ferrite-launcher
cd ferrite-launcher
pnpm install
pnpm tauri dev
```

El núcleo está en Rust y la interfaz usa [Tauri 2](https://tauri.app) con Svelte. La estructura del código, las claves propias y cómo se publica una versión están en [DESARROLLO.md](DESARROLLO.md).

## Licencia

[MIT](LICENSE). Ferrite Launcher no está afiliado a Mojang, Microsoft ni Google.
