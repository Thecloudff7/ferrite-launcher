(function () {
  var REPO = "thecloudff7/ferrite-launcher";
  // El español está en el HTML; aquí solo va la traducción y los textos que pone el script.
  var EN = {
    nav_feat: "Features", nav_faq: "FAQ",
    h1: "The Minecraft launcher built in Rust",
    lead: "Every modpack gets its own instance, with its own mods, worlds and Java. Install one, break another, and the rest never notice.",
    cta: "Download", cta_more: "Windows, macOS and Linux", free: "Free and open source",
    lib_h: "All your instances in plain sight",
    lib_p: "Group them, star your favourites and hit Play. Any instance without a logo gets its own block, so you can tell them apart without reading the name. Vanilla, Fabric, Quilt, Forge and NeoForge.",
    lib_alt: "Ferrite Launcher library with grouped instances", palette: "Palette",
    t1: "Grass and dirt", t2: "Amber night", t3: "Steel blue", t4: "Graphite",
    pack_h: "Modpacks without leaving the launcher",
    pack_p: "Search Modrinth or CurseForge, pick a version and install. Already have the file? Drop the .mrpack or .zip onto the New instance window.",
    pack_alt: "Searching Modrinth modpacks",
    mods_h: "Update one mod, or all of them",
    mods_p: "Ferrite checks Modrinth for new versions of your mods, resource packs and shaders. If one misbehaves, switch it off instead of deleting it.",
    mods_alt: "Mod manager with three updates available",
    prism_h: "Coming from Prism Launcher?",
    prism_p: "Ferrite finds your instances and copies them with their mods, worlds, settings and icon. The originals stay as they were. It imports from MultiMC too.",
    prism_alt: "Importing instances from Prism Launcher",
    x1h: "The right Java", x1: "Downloads the one each Minecraft version needs, or uses the one you already have.",
    x2h: "Worlds safe in your Drive", x2: "Upload copies of your worlds to your Google Drive and restore them on any PC.",
    x3h: "Your list on another PC", x3: "With an optional account, reinstall your instances at the same version.",
    x4h: "Hours played", x4: "How long you have spent in each instance, session by session.",
    x5h: "Servers per instance", x5: "Add, sort or remove them without opening the game.",
    x6h: "Updates itself", x6: "Tells you when there is a new version and installs it from inside, with a verified signature.",
    dl_h: "Download Ferrite", win_note: "Windows 10 and 11, 64-bit", mac_note: "Apple Silicon (M1 or later)", lin_note: "x86-64, any distro",
    dl_exe: ".exe installer", dl_msi: ".msi package", dl_dmg: ".dmg image", dl_deb: ".deb package",
    mac_first: "How to open it the first time", all_rel: "Release notes and older versions",
    faq_h: "Common questions",
    q1: "macOS or Windows shows a warning. Is that normal?",
    a1: "Yes, because the installers do not carry a paid certificate yet. On macOS, right-click the app and choose Open; from macOS 15 on, go to System Settings, Privacy & Security, and click “Open Anyway”. On Windows, if SmartScreen appears, click “More info” and then “Run anyway”.",
    q2: "Which account do I sign in with?",
    a2: "The Microsoft account that owns Minecraft: Java Edition. The Ferrite account is separate, optional, and only carries your instance list and play time to another PC.",
    q3: "What does Ferrite know about me?",
    a3: "Microsoft and Google sign-ins are stored only on your computer. In Drive, the launcher only sees the files it created. The privacy policy at the bottom of this page (in Spanish) has the details.",
    q4: "Where do I report a bug?",
    a4: "Open an issue on GitHub and say which version you use and what you were doing:",
    legal: "Ferrite Launcher is not affiliated with Mojang, Microsoft or Google.", privacy: "Privacy", code: "Code on GitHub"
  };
  var $ = function (id) { return document.getElementById(id); };
  var OS = { windows: ["Windows", "dl-win"], macos: ["macOS", "dl-mac"], linux: ["Linux", "dl-linux"] };
  var all = [].slice.call(document.querySelectorAll("[data-i18n],[data-i18n-alt],[data-i18n-label]"));
  var es = all.map(function (el) { return { html: el.innerHTML, alt: el.getAttribute("alt"), label: el.getAttribute("aria-label") }; });

  var saved = null;
  try { saved = localStorage.getItem("lang"); } catch (e) { /* sin almacenamiento */ }
  var lang = saved || (/^(es|ca|gl|eu)/i.test(navigator.language || "es") ? "es" : "en");
  var release = null;

  var ua = navigator.userAgent;
  var os = /Android|iPhone|iPad/.test(ua) ? "" : /Windows/.test(ua) ? "windows" : /Mac/.test(ua) ? "macos" : /Linux/.test(ua) ? "linux" : "";

  function size(bytes) {
    return (bytes / 1e6).toLocaleString(lang, { maximumFractionDigits: 1 }) + " MB";
  }

  function render() {
    var en = lang === "en";
    document.documentElement.lang = lang;
    all.forEach(function (el, i) {
      var d = el.dataset;
      if (d.i18n) { if (en) el.textContent = EN[d.i18n]; else el.innerHTML = es[i].html; }
      if (d.i18nAlt) el.alt = en ? EN[d.i18nAlt] : es[i].alt;
      if (d.i18nLabel) el.setAttribute("aria-label", en ? EN[d.i18nLabel] : es[i].label);
    });
    $("lang").textContent = en ? "ES" : "EN";
    $("lang").setAttribute("aria-label", en ? "Cambiar a español" : "Switch to English");
    if (os) $("dl-main").textContent = (en ? "Download for " : "Descargar para ") + OS[os][0];
    if (!release) return;
    Object.keys(release.files).forEach(function (id) {
      $(id).href = release.files[id].url;
      $(id).querySelector("small").textContent = size(release.files[id].size);
    });
    var mine = os && release.files[OS[os][1]];
    if (mine) $("dl-main").href = mine.url;
    $("ver").textContent = [en ? "Version" : "Versión", release.tag.replace(/^v/, "")].join(" ") +
      (mine ? ", " + size(mine.size) : "") + (en ? ". Free and open source." : ". Gratis y de código abierto.");
  }

  $("lang").onclick = function () {
    lang = lang === "es" ? "en" : "es";
    try { localStorage.setItem("lang", lang); } catch (e) { /* sin almacenamiento */ }
    render();
  };

  // La captura cambia con la paleta; las otras tres se descargan al pasar por los botones
  var themes = [].slice.call(document.querySelectorAll(".themes button"));
  var src = function (b) { return "img/biblioteca-" + b.dataset.theme + ".webp"; };
  themes.forEach(function (b) {
    b.onpointerenter = b.onfocus = function () { new Image().src = src(b); };
    b.onclick = function () {
      $("shot").src = src(b);
      themes.forEach(function (o) { o.setAttribute("aria-pressed", String(o === b)); });
    };
  });

  if (os) document.querySelector('[data-os="' + os + '"]').classList.add("mine");
  document.querySelector('a[href="#mac"]').addEventListener("click", function () { $("mac").open = true; });
  render();

  fetch("https://api.github.com/repos/" + REPO + "/releases/latest", { headers: { Accept: "application/vnd.github+json" } })
    .then(function (r) { if (!r.ok) throw 0; return r.json(); })
    .then(function (rel) {
      var files = {};
      [["dl-win", /x64-setup\.exe$/], ["dl-msi", /\.msi$/], ["dl-mac", /\.dmg$/], ["dl-linux", /amd64\.AppImage$/], ["dl-deb", /amd64\.deb$/]]
        .forEach(function (p) {
          var a = rel.assets.filter(function (x) { return p[1].test(x.name); })[0];
          if (a) files[p[0]] = { url: a.browser_download_url, size: a.size };
        });
      release = { tag: rel.tag_name, files: files };
      render();
    })
    .catch(function () { /* se quedan los enlaces a la página de releases */ });
})();
