# Rust Launcher

Launcher de Minecraft: Java Edition hecho en Rust, en la línea de Prism Launcher.
La lógica vive en Rust y la interfaz usa [Tauri 2](https://tauri.app) con Svelte.

## Estructura

```
crates/launcher-core/   Núcleo en Rust sin UI: cuentas, descargas, instancias
src-tauri/              App de escritorio: expone el núcleo como comandos de Tauri
src/                    Interfaz (SvelteKit en modo SPA)
```

El núcleo no depende de Tauri, así que se puede probar con `cargo test` y
reutilizar con otra interfaz en el futuro.

## Hoja de ruta

1. **Base y login** ✅ Cuentas Microsoft (device code) y offline.
2. **Vanilla** Manifiesto de Mojang, descargas con hash, Java automático, lanzar el juego.
3. **Modpacks** Modrinth (`.mrpack`) con Fabric/Quilt; luego Forge/NeoForge y CurseForge.
4. **Instancias y grupos** Lista de instancias organizadas por grupos, ajustes de RAM/Java, logs, instaladores.

## Desarrollo

Requisitos: Rust estable, Node 22 y pnpm, y los
[prerrequisitos de Tauri](https://tauri.app/start/prerequisites/) de tu sistema.

```sh
pnpm install
pnpm tauri dev        # app en modo desarrollo
cargo test --workspace
pnpm tauri build      # instalador para tu sistema
```

## Login con Microsoft

El modo offline funciona sin configurar nada. El proyecto ya trae su client ID
de Azure (`1493a1ad-76e7-4b54-a896-e890f510ee42`, en `src-tauri/src/lib.rs`).
Para usar uno propio:

1. En [Azure Portal → App registrations](https://portal.azure.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade)
   crea una app con *Personal Microsoft accounts only*.
2. En **Authentication**, activa *Allow public client flows* (necesario para el device code).
3. Mojang exige aprobar cada app nueva para usar la API de Minecraft: pide acceso
   con el [formulario de Mojang](https://aka.ms/mce-reviewappid). Hasta que lo aprueben,
   el último paso del login devuelve 403 y la app lo indica.
4. Lanza la app con tu ID (sustituye al del proyecto):

```sh
MC_LAUNCHER_MS_CLIENT_ID=tu-client-id pnpm tauri dev
```

También puedes incrustarlo al compilar exportando la misma variable antes de `pnpm tauri build`.

Las cuentas se guardan en `accounts.json` dentro de la carpeta de datos de la app
(se muestra abajo en la interfaz). Mover los tokens al llavero del sistema está pendiente.
