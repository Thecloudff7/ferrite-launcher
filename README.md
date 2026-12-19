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

## Cuenta del launcher (sincronizar instancias)

En **Cuentas → Cuenta del launcher** se crea una cuenta con correo y contraseña que
guarda la lista de instancias: nombre, grupo, versión, loader, modpack de origen
(Modrinth o CurseForge, con id y versión) y RAM. En otro PC aparecen como
"En la nube, no en este PC" y con **Instalar** se vuelven a descargar en la misma versión.
No se suben mundos, mods ni tokens de Microsoft.

El servidor es un proyecto gratuito de [Supabase](https://supabase.com). El launcher ya
trae el del proyecto (`bdqpgjhtkejhzzugxnrc`, en `src-tauri/src/lib.rs`). Para usar uno propio:

1. Crea un proyecto y, en **SQL Editor**, ejecuta [`supabase/schema.sql`](supabase/schema.sql).
2. En **Project Settings → API Keys** copia la *Project URL* y la *publishable key*
   (`sb_publishable_...`). Ninguna es secreta: la seguridad la ponen las políticas RLS.
3. Opcional: en **Authentication → Sign In / Providers → Email** desactiva *Confirm email*
   si no quieres que haya que pulsar un enlace del correo al crear la cuenta.
4. Para que el correo de **¿Olvidaste la contraseña?** traiga un código que se mete en
   el launcher, en **Authentication → Emails → Reset Password** añade `{{ .Token }}` a la
   plantilla. Sin eso también funciona: el usuario pega en el launcher el enlace entero del
   correo (aunque el navegador no abra la página).
5. El correo gratuito de Supabase solo envía a los miembros del equipo del proyecto. Para
   que cualquiera pueda recuperar su contraseña, configura un SMTP propio en
   **Authentication → Emails → SMTP Settings** (Resend, Brevo...).
6. Pásaselas al launcher:

```sh
MC_LAUNCHER_SUPABASE_URL=https://xxxx.supabase.co \
MC_LAUNCHER_SUPABASE_KEY=sb_publishable_xxxx \
pnpm tauri dev
```

También se pueden incrustar al compilar exportando las mismas variables. La sesión se guarda en `cloud.json` en la carpeta de datos.
