(function () {
  var REPO = "thecloudff7/ferrite-launcher";
  var T = {
    es: {nav_dl:"Descargas",privacy:"Privacidad",privacy2:"Privacidad",tag:"Código abierto · MIT",
      lead:"Launcher de Minecraft: Java Edition para Windows, macOS y Linux, hecho en Rust. Rápido, ligero y sin complicaciones.",
      dl_win:"Descargar instalador (.exe)",dl_mac:"Descargar (.dmg)",dl_linux:"Descargar AppImage",mac_note:"Apple Silicon (M1 o superior)",
      all_rel:"Ver todas las versiones",feat_h:"Qué hace",
      f1t:"Instancias separadas",f1:"Cada una con su versión de Minecraft y Fabric, Quilt, Forge o NeoForge.",
      f2t:"Modpacks",f2:"Modrinth y CurseForge, e importación desde Prism Launcher y MultiMC.",
      f3t:"Mods, packs y shaders",f3:"Gestor con activar/desactivar y actualizaciones.",
      f4t:"Cuenta opcional",f4:"Lleva tu lista de instancias a otro PC.",
      f5t:"Copias en tu Drive",f5:"Copias opcionales de tus mundos en tu propio Google Drive.",
      f6t:"Hecho en Rust",f6:"Núcleo en Rust con interfaz Tauri: poco consumo de memoria.",
      legal:"Ferrite Launcher no está afiliado a Mojang, Microsoft ni Google.",version:"Última versión:"},
    en: {nav_dl:"Downloads",privacy:"Privacy",privacy2:"Privacy",tag:"Open source · MIT",
      lead:"Minecraft: Java Edition launcher for Windows, macOS and Linux, built in Rust. Fast, light and hassle-free.",
      dl_win:"Download installer (.exe)",dl_mac:"Download (.dmg)",dl_linux:"Download AppImage",mac_note:"Apple Silicon (M1 or later)",
      all_rel:"See all releases",feat_h:"Features",
      f1t:"Separate instances",f1:"Each with its own Minecraft version and Fabric, Quilt, Forge or NeoForge.",
      f2t:"Modpacks",f2:"Modrinth and CurseForge, plus import from Prism Launcher and MultiMC.",
      f3t:"Mods, packs and shaders",f3:"Manager with enable/disable and updates.",
      f4t:"Optional account",f4:"Take your instance list to another PC.",
      f5t:"Backups in your Drive",f5:"Optional world backups in your own Google Drive.",
      f6t:"Built in Rust",f6:"Rust core with a Tauri UI: low memory usage.",
      legal:"Ferrite Launcher is not affiliated with Mojang, Microsoft or Google.",version:"Latest version:"}
  };
  var lang = localStorage.getItem("lang") || ((navigator.language || "es").slice(0, 2) === "en" ? "en" : "es");
  var tag = "";
  function render() {
    document.documentElement.lang = lang;
    document.querySelectorAll("[data-i18n]").forEach(function (el) {
      var v = T[lang][el.getAttribute("data-i18n")]; if (v) el.textContent = v;
    });
    document.getElementById("lang").textContent = lang === "es" ? "EN" : "ES";
    if (tag) document.getElementById("ver").textContent = T[lang].version + " " + tag + " ·";
  }
  document.getElementById("lang").onclick = function () {
    lang = lang === "es" ? "en" : "es"; localStorage.setItem("lang", lang); render();
  };
  render();

  var ua = navigator.userAgent;
  var os = /Windows/.test(ua) ? "windows" : /Mac/.test(ua) ? "macos" : /Linux/.test(ua) && !/Android/.test(ua) ? "linux" : "";
  var rec = os && document.querySelector('[data-os="' + os + '"]');
  if (rec) rec.classList.add("rec");

  fetch("https://api.github.com/repos/" + REPO + "/releases/latest", {headers: {Accept: "application/vnd.github+json"}})
    .then(function (r) { if (!r.ok) throw 0; return r.json(); })
    .then(function (rel) {
      function find(re) { return (rel.assets.filter(function (a) { return re.test(a.name); })[0] || {}).browser_download_url; }
      [["dl-win", /x64-setup\.exe$/], ["dl-msi", /\.msi$/], ["dl-mac", /\.dmg$/], ["dl-linux", /amd64\.AppImage$/], ["dl-deb", /amd64\.deb$/]]
        .forEach(function (p) { var u = find(p[1]); if (u) document.getElementById(p[0]).href = u; });
      tag = rel.tag_name; render();
    })
    .catch(function () { /* se mantiene el enlace de respaldo a la página de releases */ });
})();
