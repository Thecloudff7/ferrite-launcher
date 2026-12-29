# Desarrollo de Ferrite Launcher

Cómo compilarlo, publicar una versión y usar tus propias claves. Para conocer el launcher, empieza por el [README](README.md).

## Compilar

Requisitos: Rust estable, Node 22 y pnpm, y los
[prerrequisitos de Tauri](https://tauri.app/start/prerequisites/) de tu sistema.

```sh
pnpm install
pnpm tauri dev        # app en modo desarrollo
cargo test --workspace
pnpm tauri build      # instalador para tu sistema
```

## Estructura

```
crates/launcher-core/   Núcleo en Rust sin interfaz: cuentas, descargas, loaders, instancias, copias
src-tauri/              App de escritorio: expone el núcleo como comandos de Tauri
src/                    Interfaz (SvelteKit en modo SPA)
supabase/               Tablas de la cuenta del launcher
site/                   Web de descargas (Cloudflare Pages)
docs/                   Copia de site/ para GitHub Pages
```

El núcleo no depende de Tauri, así que se puede probar con `cargo test` y reutilizar con otra interfaz.

La web es HTML, CSS y JavaScript sin compilación. Después de cambiar `site/`, copia el resultado a `docs/`:

```sh
cp -r site/. docs/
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

Las sesiones se guardan en la carpeta de datos de la app (se muestra abajo en la interfaz):
`accounts.json`, `backup_accounts.json` y `cloud.json`. En Linux y macOS solo los puede leer tu
usuario (permisos `0600`).

Si hay llavero del sistema, van cifrados y con `.enc` al final del nombre. La clave está en el
llavero, en la entrada «Ferrite Launcher»:

- **Linux**: GNOME Keyring, KWallet, KeePassXC o cualquier otro con Secret Service. Si no hay, no
  está configurado o está bloqueado la primera vez, se guardan sin cifrar, como hasta ahora.
- **Windows**: Administrador de credenciales.
- **macOS**: no se usa. La app no está firmada y el Llavero pediría la contraseña tras cada
  actualización.

Las sesiones que ya tenías se cifran solas al abrir la app. Si el llavero no se puede abrir, la app
arranca sin ellas y avisa en **Cuentas**; los archivos `.enc` no se tocan, y al volver el llavero se
juntan con lo que hayas añadido mientras tanto. Una versión anterior a este cambio no lee los `.enc`:
hay que iniciar sesión otra vez.

## Cuenta del launcher (sincronizar instancias)

En **Cuentas → Cuenta del launcher** se crea una cuenta con correo y contraseña que
guarda la lista de instancias: nombre, grupo, versión, loader, modpack de origen
(Modrinth o CurseForge, con id y versión) y RAM. En otro PC aparecen como
"En la nube, no en este PC" y con **Instalar** se vuelven a descargar en la misma versión.
No se suben mundos, mods ni tokens de Microsoft.

La pestaña **Estadísticas** muestra el tiempo jugado por instancia (total, lanzamientos,
última vez y últimas sesiones). Se mide desde que arranca el proceso de Minecraft hasta que
termina y se guarda en `stats.json`. Con la sesión de la cuenta iniciada, cada PC sube sus
cifras (tabla `launcher_stats`) y la pestaña suma las de todos. Si usas tu propio Supabase,
vuelve a ejecutar `supabase/schema.sql` para crear esa tabla.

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

## Actualizaciones automáticas

El launcher busca versiones nuevas al abrirse (y desde Ajustes > Acerca de), avisa y se instala
solo con `tauri-plugin-updater`, sin descargar nada a mano. Las actualizaciones van firmadas: la app
solo acepta las firmadas con tu clave.

Configuración una sola vez:

1. En tu PC, genera la clave (la privada no se sube a ningún sitio salvo a los secretos de GitHub):
   `pnpm tauri signer generate -w ~/.tauri/ferrite.key`
2. Copia el contenido de `~/.tauri/ferrite.key.pub` en `plugins.updater.pubkey` de
   `src-tauri/tauri.conf.json` (la pública sí va en el repo).
3. En GitHub, Settings > Secrets and variables > Actions, crea:
   - `TAURI_SIGNING_PRIVATE_KEY`: el contenido de `~/.tauri/ferrite.key`.
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: la contraseña que pusiste (vacío si no pusiste ninguna).

Al subir una etiqueta `v*`, el workflow firma los instaladores y publica `latest.json` en la Release;
la app lo lee de `releases/latest/download/latest.json`. Solo se actualizan las versiones posteriores a
la que añade esto, y la versión de `latest.json` sale de la etiqueta, así que súbela junto con
`version` en `tauri.conf.json`, `Cargo.toml` y `package.json`.

## Paquete de AUR

Al publicar una versión, `build.yml` llama a [`aur.yml`](.github/workflows/aur.yml), que prepara
[`ferrite-launcher-bin`](https://aur.archlinux.org/packages/ferrite-launcher-bin) a partir del `.deb` de la
Release, lo instala en un contenedor de Arch para probarlo y lo sube a AUR. Usa el binario ya compilado
porque lleva incrustadas las claves de CurseForge y Google, que no están en el repo.

Configuración una sola vez:

1. Crea una cuenta en [aur.archlinux.org](https://aur.archlinux.org/register).
2. Genera una clave SSH solo para esto, sin contraseña: `ssh-keygen -t ed25519 -N "" -C ferrite-aur -f ~/.ssh/ferrite_aur`
3. Pega el contenido de `~/.ssh/ferrite_aur.pub` en **My Account → SSH Public Key**.
4. Guarda el contenido de `~/.ssh/ferrite_aur` (la privada) en el secreto del repositorio `AUR_SSH_KEY`.
5. Para subir una versión ya publicada: **Actions → AUR → Run workflow**. Las siguientes van solas.

Sin el secreto, la Release se publica igual y el workflow avisa de que no se ha subido a AUR.
Los archivos del paquete están en [`packaging/aur/`](packaging/aur/). `PKGBUILD` es una plantilla: `preparar.sh`
le pone la versión y las sumas. Si cambias el paquete sin cambiar de versión, vuelve a lanzar el
workflow y sube `pkgrel` él solo.

El script que arranca el launcher define `FERRITE_SYSTEM_PACKAGE`, que apaga la actualización
automática para no pisar los archivos de pacman.

## Copias en Google Drive (mundos y configuración)

Con el botón **Copias** de la barra se suben copias comprimidas de los mundos que elijas
y, si quieres, de la configuración (`options.txt`, `servers.dat`, `config/`, `defaultconfigs/`)
a una carpeta **Ferrite Launcher** de tu Google Drive. Desde otro PC se listan y se restauran:
cada copia lleva la clave de la instancia en la cuenta del launcher, así que al instalar la
instancia desde **Cuentas → Cuenta del launcher** sus copias aparecen con ella. También se
puede restaurar la copia de una instancia en otra.

- Se usa el permiso `drive.file`: el launcher solo ve los archivos que ha creado él.
- Los tokens de Google se guardan solo en este PC (`backup_accounts.json`), nunca en Supabase.
- Al restaurar, si el mundo ya existe en este PC se aparta como «Nombre (antes de restaurar 1)»; no se borra nada.
- La copia se descomprime entera en una carpeta temporal antes de tocar nada: si falla, la instancia queda como estaba.
- Hay que cerrar el juego antes de hacer o restaurar una copia, y no se puede jugar ni cambiar mods hasta que termina. Mientras el zip se sube ya se puede jugar. Las reservas de cada instancia están en `crates/launcher-core/src/usage.rs`.

El código de los proveedores está en `crates/launcher-core/src/backup/`: el zip y el login
OAuth son comunes, y OneDrive o Dropbox se añadirían como otra variante de `Provider`.

### Crear el cliente OAuth de Google

1. En [Google Cloud Console](https://console.cloud.google.com/) crea un proyecto.
2. En **APIs y servicios → Biblioteca** activa **Google Drive API**.
3. En **Google Auth Platform** (pantalla de consentimiento): tipo *Externo*, nombre de la app y correo.
   En **Acceso a datos** añade el permiso `.../auth/drive.file`. En **Público**, pulsa
   *Publicar app*: `drive.file` no es un permiso sensible, así que no hace falta verificación,
   y en modo *Prueba* Google caduca la conexión cada 7 días.
4. En **Clientes → Crear cliente** elige *App de escritorio* y copia el client ID y el secreto.
5. El client ID del proyecto ya está en `DEFAULT_GOOGLE_CLIENT_ID` (`src-tauri/src/lib.rs`).
   El secreto va en un archivo `.env.local` en la raíz del repo (git lo ignora), que `build.rs`
   incrusta al compilar:

```sh
echo 'MC_LAUNCHER_GOOGLE_CLIENT_SECRET=GOCSPX-xxxx' > .env.local
pnpm tauri dev
```

   Para usar otro cliente, pásalos por variable (al ejecutar o al compilar):

```sh
MC_LAUNCHER_GOOGLE_CLIENT_ID=xxxx.apps.googleusercontent.com \
MC_LAUNCHER_GOOGLE_CLIENT_SECRET=GOCSPX-xxxx \
pnpm tauri dev
```

El secreto de un cliente de escritorio no protege nada (va dentro de la app), pero mejor no
subirlo al repo: en el CI se lee del secreto del repositorio `MC_LAUNCHER_GOOGLE_CLIENT_SECRET`.
Sin secreto, la página **Copias** dice que Drive no está configurado.

Para publicar la app, Google pide una página principal y una política de privacidad:
están en [`site/`](site/) y en su copia [`docs/`](docs/).

## Clave de CurseForge

La clave de la API se incrusta al compilar con la variable `CURSEFORGE_API_KEY`. En el CI sale del
secreto del repositorio con ese mismo nombre; en local puede ir en `.env.local`. Sin clave, el resto
del launcher funciona igual y la opción CurseForge aparece desactivada en **Nueva instancia**.
