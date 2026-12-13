(function () {
  "use strict";

  const { GITHUB_USER, GITHUB_REPO } = window.LAQTA_CONFIG;
  const RELEASES_PAGE = `https://github.com/${GITHUB_USER}/${GITHUB_REPO}/releases/latest`;
  const API_URL = `https://api.github.com/repos/${GITHUB_USER}/${GITHUB_REPO}/releases/latest`;

  const ICONS = {
    windows: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M3 5.5 10.5 4.5v7H3zM11.5 4.3 21 3v8.5h-9.5zM3 12.5h7.5v7L3 18.5zM11.5 12.5H21V21l-9.5-1.3z"/></svg>',
    mac: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M16.4 12.6c0-2.4 2-3.5 2.1-3.6-1.1-1.7-2.9-1.9-3.5-1.9-1.5-.2-2.9.9-3.7.9-.8 0-1.9-.9-3.2-.8-1.6 0-3.1 1-4 2.4-1.7 3-.4 7.3 1.2 9.7.8 1.2 1.8 2.5 3 2.4 1.2 0 1.7-.8 3.1-.8 1.5 0 1.9.8 3.2.8 1.3 0 2.2-1.2 3-2.4.9-1.4 1.3-2.7 1.3-2.8-.1 0-2.5-1-2.5-3.9zM14 5.5c.7-.8 1.1-1.9 1-3-1 0-2.1.7-2.8 1.5-.6.7-1.2 1.8-1 2.9 1.1.1 2.1-.6 2.8-1.4z"/></svg>',
    linux: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m4 17 6-6-6-6M12 19h8"/></svg>',
  };

  // كل نوع ملف وش يطابق من ملفات الإصدار
  const VARIANTS = [
    { id: "win-exe",  os: "windows", label: "ويندوز — مثبّت (.exe)",          short: "تحميل لويندوز",       meta: "مثبّت 64-بت (.exe)",   test: (n) => /setup\.exe$/i.test(n) || (/\.exe$/i.test(n)) },
    { id: "win-msi",  os: "windows", label: "ويندوز — حزمة MSI",              short: "تحميل لويندوز",       meta: "حزمة MSI 64-بت",       test: (n) => /\.msi$/i.test(n) },
    { id: "mac-arm",  os: "mac",     label: "ماك — Apple Silicon (M1 وأحدث)", short: "تحميل للماك",       meta: "Apple Silicon (.dmg)", test: (n) => /(aarch64|arm64).*\.dmg$/i.test(n) },
    { id: "lin-app",  os: "linux",   label: "لينكس — AppImage",                short: "تحميل للينكس",        meta: "AppImage",             test: (n) => /\.AppImage$/i.test(n) },
    { id: "lin-deb",  os: "linux",   label: "لينكس — Ubuntu / Debian (.deb)",  short: "تحميل للينكس",        meta: "حزمة .deb",            test: (n) => /\.deb$/i.test(n) },
    { id: "lin-rpm",  os: "linux",   label: "لينكس — Fedora (.rpm)",           short: "تحميل للينكس",        meta: "حزمة .rpm",            test: (n) => /\.rpm$/i.test(n) },
  ];

  const OS_INFO = {
    windows: { title: "ويندوز", req: "ويندوز 10 و 11 (64-بت)" },
    mac:     { title: "ماك",     req: "macOS 11 أو أحدث" },
    linux:   { title: "لينكس",   req: "Ubuntu 22.04 أو أحدث (X11)" },
  };

  function detectOS() {
    const ua = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || navigator.userAgent;
    const s = String(ua).toLowerCase();
    if (s.includes("mac")) return "mac";
    if (s.includes("linux") && !s.includes("android")) return "linux";
    return "windows";
  }

  function formatSize(bytes) {
    if (!bytes) return "";
    return (bytes / (1024 * 1024)).toFixed(1) + " MB";
  }

  // نربط كل نوع بالملف المطابق له
  function matchAssets(assets) {
    const files = assets.filter((a) => !/\.sig$|\.json$|\.tar\.gz$/i.test(a.name));
    const out = {};
    for (const v of VARIANTS) {
      const hit = files.find((a) => v.test(a.name) && !Object.values(out).includes(a));
      if (hit) out[v.id] = hit;
    }
    return out;
  }

  function render(found, version) {
    const os = detectOS();
    const fallback = RELEASES_PAGE;

    // --- الزر الرئيسي حسب نظام الزائر ---
    const firstForOS = VARIANTS.find((v) => v.os === os && found[v.id]) || VARIANTS.find((v) => v.os === os);
    const asset = found[firstForOS.id];
    const primary = document.getElementById("primary-download");
    primary.href = asset ? asset.browser_download_url : fallback;
    document.getElementById("primary-icon").innerHTML = ICONS[os];
    document.getElementById("primary-label").textContent = firstForOS.short;
    document.getElementById("primary-meta").textContent = firstForOS.meta + (asset ? " · " + formatSize(asset.size) : "");

    // --- قائمة "أنظمة أخرى" ---
    const menu = document.getElementById("platforms-menu");
    let lastOS = null;
    menu.innerHTML = "";
    for (const v of VARIANTS) {
      if (lastOS && lastOS !== v.os) {
        const sep = document.createElement("div");
        sep.className = "sep";
        menu.appendChild(sep);
      }
      lastOS = v.os;
      const a = document.createElement("a");
      const f = found[v.id];
      a.href = f ? f.browser_download_url : fallback;
      a.setAttribute("role", "menuitem");
      a.innerHTML = `<span>${v.label}</span><small>${f ? formatSize(f.size) : ""}</small>`;
      menu.appendChild(a);
    }

    // --- قسم "حمّل لنظامك" ---
    const grid = document.getElementById("platform-grid");
    grid.innerHTML = "";
    for (const key of ["windows", "mac", "linux"]) {
      const box = document.createElement("div");
      box.className = "platform";
      const links = VARIANTS.filter((v) => v.os === key)
        .map((v) => {
          const f = found[v.id];
          return `<a class="file" href="${f ? f.browser_download_url : fallback}"><span>${v.meta}</span><small>${f ? formatSize(f.size) : "—"}</small></a>`;
        })
        .join("");
      box.innerHTML = `<h3>${ICONS[key]} ${OS_INFO[key].title}</h3><p class="req">${OS_INFO[key].req}</p>${links}`;
      grid.appendChild(box);
    }

    // --- رقم الإصدار ---
    if (version) {
      document.querySelectorAll(".js-version").forEach((el) => (el.textContent = version.replace(/^v/i, "")));
    }
    document.getElementById("nav-release").href = fallback;
    document.getElementById("release-note").innerHTML =
      `كل الإصدارات والملفات موجودة في <a href="${fallback}" target="_blank" rel="noopener" style="color:var(--brand)">صفحة الإصدارات على GitHub</a>.`;
  }

  function setupDropdown() {
    const dd = document.getElementById("platforms-dropdown");
    const btn = document.getElementById("platforms-toggle");
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const open = dd.classList.toggle("open");
      btn.setAttribute("aria-expanded", String(open));
    });
    document.addEventListener("click", () => {
      dd.classList.remove("open");
      btn.setAttribute("aria-expanded", "false");
    });
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") dd.classList.remove("open");
    });
  }

  async function init() {
    document.getElementById("year").textContent = new Date().getFullYear();
    setupDropdown();
    render({}, null); // نعرض الصفحة فورًا، وبعدين نحدّث الروابط

    try {
      const res = await fetch(API_URL, { headers: { Accept: "application/vnd.github+json" } });
      if (!res.ok) throw new Error("HTTP " + res.status);
      const data = await res.json();
      render(matchAssets(data.assets || []), data.tag_name);
    } catch (err) {
      console.warn("ما قدرنا نجيب آخر إصدار من GitHub، الروابط بتفتح صفحة الإصدارات:", err);
    }
  }

  init();
})();
