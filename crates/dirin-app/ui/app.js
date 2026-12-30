const T = window.__TAURI__ || {};
const FA = window.DIRIN_FA || {};
function t(value) {
  if (value === null || value === undefined) return "";
  return FA[String(value)] || String(value);
}
const invoke = T.core && T.core.invoke ? T.core.invoke : async () => {
  throw new Error("این صفحه باید داخل برنامه‌ی دیرین اجرا شود");
};
const listen = T.event && T.event.listen ? T.event.listen : async () => () => {};

const state = {
  info: null,
  dash: null,
  page: "dashboard",
  messenger: {
    running: false,
    role: null,
    self_public: null,
    contacts: [],
    history: [],
    error: "",
  },
  selectedTarget: "all",
  outgoingCallId: null,
  outgoingScreenId: null,
  call: null,
  screenViewer: null,
  screenFrame: null,
  incomingCall: null,
  incomingScreen: null,
  fileProgress: {},
  unread: 0,
  settingsDirty: false,
  starting: false,
  lastStartAttempt: 0,
  callTimer: null,
  joinPreview: "",
};

const titles = {
  dashboard: ["داشبورد", "وضعیت شبکه و دستگاه‌هایت در یک نگاه"],
  host: ["میزبانی", "تونل را روی این دستگاه روشن کن و دیگران را وصل کن"],
  people: ["افراد", "دستگاه‌ها و افرادی که به شبکه‌ی تو وصل می‌شوند"],
  join: ["اتصال", "با یک کد D2 یا فایل dirin.conf به میزبان وصل شو"],
  messenger: ["پیام‌رسان", "گفتگو، فایل، تماس صوتی و اشتراک صفحه روی تونل دیرین"],
  diagnostics: ["عیب‌یابی", "تونل، فایروال، روتر و مسیر اتصال را بررسی کن"],
  settings: ["تنظیمات", "پورت‌ها، شبکه، روتر و ظاهر برنامه"],
  about: ["درباره", "دیرین، سازنده و لایسنس"],
};

function esc(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function faNum(value) {
  try {
    return Number(value).toLocaleString("fa-IR");
  } catch (_) {
    return String(value);
  }
}

function fmtTime(at) {
  try {
    return new Date((at || 0) * 1000).toLocaleTimeString("fa-IR", {
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch (_) {
    return "";
  }
}

function fmtSize(bytes) {
  const n = Number(bytes || 0);
  if (n < 1024) return faNum(n) + " بایت";
  if (n < 1024 * 1024) return faNum((n / 1024).toFixed(1)) + " کیلوبایت";
  return faNum((n / (1024 * 1024)).toFixed(1)) + " مگابایت";
}

function shortKey(key) {
  return String(key || "").slice(0, 12);
}

function contactName(publicKey) {
  const contacts = state.messenger.contacts || [];
  const found = contacts.find((c) => c.public === publicKey);
  if (found) return found.name || shortKey(publicKey);
  const peers = (state.dash && state.dash.host && state.dash.host.peers) || [];
  const peer = peers.find((p) => p.public === publicKey);
  if (peer) return peer.name;
  if (publicKey === state.messenger.self_public) return "تو";
  return "دستگاه " + shortKey(publicKey);
}

function targetContact() {
  if (!state.selectedTarget || state.selectedTarget === "all") return null;
  return (state.messenger.contacts || []).find((c) => c.public === state.selectedTarget) || null;
}

function toast(message, kind = "info", ms = 4200) {
  const root = document.getElementById("toasts");
  if (!root) return;
  const el = document.createElement("div");
  el.className = "toast " + kind;
  el.textContent = message;
  root.appendChild(el);
  setTimeout(() => {
    el.style.opacity = "0";
    el.style.transform = "translateY(6px)";
    el.style.transition = "all .2s ease";
    setTimeout(() => el.remove(), 220);
  }, ms);
}

function openModal(html, cls = "") {
  const root = document.getElementById("modal-root");
  root.innerHTML = `<div class="modal-backdrop" data-action="backdrop-close"><div class="modal ${cls}">${html}</div></div>`;
}

function closeModal() {
  const root = document.getElementById("modal-root");
  if (root) root.innerHTML = "";
  state.incomingCall = null;
  state.incomingScreen = null;
}

function applyTheme(theme) {
  const local = localStorage.getItem("dirin-theme");
  const choice = local || theme || "dark";
  let effective = choice;
  if (choice === "system") {
    effective = window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  }
  document.documentElement.setAttribute("data-theme", effective === "light" ? "light" : "dark");
  const btn = document.getElementById("theme-btn");
  if (btn) btn.textContent = effective === "light" ? "☾ تیره" : "☀ روشن";
}

function setPage(page) {
  state.page = page;
  document.querySelectorAll(".nav-item").forEach((el) => {
    el.classList.toggle("active", el.dataset.page === page);
  });
  document.querySelectorAll(".page").forEach((el) => {
    el.classList.toggle("active", el.id === "page-" + page);
  });
  const [title, subtitle] = titles[page] || ["دیرین", ""];
  document.getElementById("page-title").textContent = title;
  document.getElementById("page-subtitle").textContent = subtitle;
  if (page === "messenger") {
    state.unread = 0;
    updateUnreadBadge();
    renderMessenger();
    scrollMessages();
  } else if (page === "settings") {
    renderSettings(true);
  } else {
    renderCurrentPage();
  }
}

function renderCurrentPage() {
  if (!state.dash) return;
  switch (state.page) {
    case "dashboard":
      renderDashboard();
      break;
    case "host":
      renderHost();
      break;
    case "people":
      renderPeople();
      break;
    case "join":
      renderJoin();
      break;
    case "messenger":
      renderMessenger();
      break;
    case "diagnostics":
      renderDiagnostics();
      break;
    case "settings":
      renderSettings(false);
      break;
    case "about":
      renderAbout();
      break;
  }
}

function updateUnreadBadge() {
  const el = document.getElementById("nav-unread");
  if (!el) return;
  if (state.unread > 0) {
    el.textContent = faNum(state.unread);
    el.classList.remove("hidden");
  } else {
    el.classList.add("hidden");
  }
}

function renderSidebar() {
  const d = state.dash;
  if (!d) return;
  const tunnelUp = d.host.tunnel_up || (d.guest && d.guest.tunnel && d.guest.tunnel.up);
  const tDot = document.getElementById("side-tunnel-dot");
  const tText = document.getElementById("side-tunnel-text");
  tDot.className = "dot " + (tunnelUp ? "ok" : "");
  if (tunnelUp) {
    tText.textContent = d.host.tunnel_up ? "میزبان فعال است" : "به میزبان وصل هستی";
  } else {
    tText.textContent = "تونل قطع است";
  }
  const mDot = document.getElementById("side-msg-dot");
  const mText = document.getElementById("side-msg-text");
  const running = state.messenger.running;
  mDot.className = "dot " + (running ? "ok" : tunnelUp && d.settings.messenger_enabled ? "warn pulse" : "");
  mText.textContent = running ? "پیام‌رسان فعال است" : "پیام‌رسان خاموش";
  const ver = document.getElementById("side-version");
  if (ver) ver.textContent = faNum((state.info && state.info.version) || d.version || "2.0.0");
  updateUnreadBadge();
}

function renderDashboard() {
  const d = state.dash;
  const hostUp = d.host.tunnel_up;
  const guestUp = d.guest && d.guest.tunnel && d.guest.tunnel.up;
  const active = hostUp || guestUp;
  const roleText = hostUp ? "میزبان" : guestUp ? "متصل به میزبان" : "قطع";
  const hero = document.getElementById("dash-hero");
  let title = "هنوز شبکه‌ای روشن نیست";
  let sub = "از «میزبانی» تونل را روشن کن یا از «اتصال» با کد D2 به یک میزبان وصل شو.";
  if (hostUp) {
    title = "میزبانی فعال است";
    sub = `${faNum(d.host.online_count)} دستگاه آنلاین از ${faNum(d.host.peers.length)} نفر · ${d.host.endpoint || "در حال گرفتن IP عمومی"}`;
  } else if (guestUp) {
    title = "به میزبان وصل هستی";
    sub = `${d.guest.endpoint}:${d.guest.port} · ${d.guest.tunnel.online ? "ارتباط برقرار است" : "در انتظار هندشیک"}`;
  }
  hero.innerHTML = `
    <div class="hero-main">
      <div class="hero-icon">${hostUp ? "◎" : guestUp ? "⇄" : "◌"}</div>
      <div>
        <div class="hero-title">${esc(title)}</div>
        <div class="hero-sub">${esc(sub)}</div>
        <div class="btn-row" style="margin-top:8px">
          <span class="chip ${active ? "ok" : ""}">${esc(roleText)}</span>
          <span class="chip ${d.messenger.running ? "ok" : ""}">پیام‌رسان ${d.messenger.running ? "فعال" : "خاموش"}</span>
          ${d.host.cgnat ? '<span class="chip warn">CGNAT</span>' : ""}
        </div>
      </div>
    </div>
    <div class="hero-actions">
      ${hostUp
        ? '<button class="btn danger" data-action="host-stop">■ توقف میزبانی</button>'
        : '<button class="btn primary" data-action="host-start">▶ شروع میزبانی</button>'}
      <button class="btn" data-action="goto" data-page="messenger">✉ پیام‌رسان</button>
      ${guestUp ? "" : '<button class="btn ghost" data-action="goto" data-page="join">⇄ اتصال به میزبان</button>'}
    </div>
  `;

  document.getElementById("dash-stats").innerHTML = `
    <div class="stat-card">
      <div class="stat-label">وضعیت تونل</div>
      <div class="stat-value">${active ? "فعال" : "قطع"}</div>
      <div class="stat-hint">${esc(d.host.interface)} · پورت ${faNum(d.host.port)}</div>
    </div>
    <div class="stat-card">
      <div class="stat-label">دستگاه‌های آنلاین</div>
      <div class="stat-value">${faNum(d.host.online_count)} از ${faNum(d.host.peers.length)}</div>
      <div class="stat-hint">${esc(d.host.subnet)}</div>
    </div>
    <div class="stat-card">
      <div class="stat-label">پیام‌رسان</div>
      <div class="stat-value">${d.messenger.running ? "فعال" : "خاموش"}</div>
      <div class="stat-hint">${d.messenger.running ? `${faNum((d.messenger.contacts || []).length)} مخاطب` : d.settings.messenger_enabled ? "آماده‌ی شروع" : "در تنظیمات خاموش است"}</div>
    </div>
    <div class="stat-card">
      <div class="stat-label">IP عمومی</div>
      <div class="stat-value" style="direction:ltr;text-align:right;font-family:var(--mono);font-size:16px">${esc(d.host.public_ip || "—")}</div>
      <div class="stat-hint">${esc(d.host.local.gateway ? "روتر " + d.host.local.gateway : "بدون درگاه")}</div>
    </div>
  `;

  document.getElementById("dash-actions").innerHTML = `
    <div class="card-title-row"><h2>کارهای سریع</h2></div>
    <div class="btn-row">
      <button class="btn primary" data-action="host-start">▶ شروع / اعمال میزبانی</button>
      <button class="btn" data-action="goto" data-page="people">☺ افزودن فرد</button>
      <button class="btn" data-action="goto" data-page="join">⇄ اتصال به میزبان</button>
      <button class="btn ghost" data-action="open-bundle">📦 ساخت بسته کلاینت</button>
      <button class="btn ghost" data-action="goto" data-page="diagnostics">⚙ عیب‌یابی</button>
    </div>
    ${d.host.code ? `<div style="margin-top:12px"><div class="muted small" style="margin-bottom:4px">کد آدرس (D1) — برای تغییر آدرس یا همراه با کلید عمومی</div><div class="code-box">${esc(d.host.code)}</div></div>` : ""}
    ${d.guest.ready && !guestUp ? `<div class="banner warn" style="margin-top:12px">تو یک پروفایل مهمان ذخیره‌شده داری (${esc(d.guest.endpoint)}). از صفحه‌ی اتصال می‌توانی دوباره وصل شوی.</div>` : ""}
  `;

  const checks = (d.diagnose.checks || []).slice(0, 4);
  document.getElementById("dash-diag").innerHTML = `
    <div class="card-title-row">
      <h2>وضعیت اتصال</h2>
      <span class="chip ${d.diagnose.checks.some((c) => c.level === "bad") ? "bad" : d.diagnose.checks.some((c) => c.level === "warn" || c.level === "unknown") ? "warn" : "ok"}">${esc(t(d.diagnose.headline))}</span>
    </div>
    <div class="muted small" style="margin-bottom:8px">${esc(t(d.diagnose.detail || ""))}</div>
    <div>
      ${checks.map(checkHtml).join("") || '<div class="empty">بررسی‌ای موجود نیست</div>'}
    </div>
    <div style="margin-top:10px"><button class="btn ghost small" data-action="goto" data-page="diagnostics">مشاهده‌ی همه‌ی بررسی‌ها</button></div>
  `;

  const peers = d.host.peers || [];
  document.getElementById("dash-peers").innerHTML = `
    <div class="card-title-row">
      <h2>دستگاه‌های شبکه</h2>
      <button class="btn ghost small" data-action="goto" data-page="people">مدیریت افراد</button>
    </div>
    ${
      peers.length
        ? `<div class="list">${peers
            .map(
              (p) => `
          <div class="list-item">
            <span class="dot ${p.online ? "ok" : p.enabled ? "" : "bad"}"></span>
            <div class="grow">
              <div class="list-title">${esc(p.name)} ${p.online ? '<span class="chip ok">آنلاین</span>' : p.enabled ? '<span class="chip">آفلاین</span>' : '<span class="chip bad">غیرفعال</span>'}</div>
              <div class="list-sub">${esc(p.ip)} · ${esc(p.state)}${p.seconds_ago != null ? " · " + faNum(p.seconds_ago) + " ثانیه پیش" : ""}</div>
            </div>
          </div>`
            )
            .join("")}</div>`
        : '<div class="empty">هنوز کسی اضافه نشده است. از صفحه‌ی «افراد» یک دستگاه بساز و کد D2 را به آن بده.</div>'
    }
  `;
}

function checkHtml(c) {
  const symbols = { ok: "✓", warn: "!", bad: "✕", unknown: "?" };
  const symbol = symbols[c.level] || "?";
  return `<div class="check-item">
    <div class="check-badge ${esc(c.level)}">${symbol}</div>
    <div>
      <div class="check-title">${esc(t(c.title))}</div>
      <div class="check-detail">${esc(t(c.detail))}</div>
      ${c.hint ? `<div class="check-hint">${esc(t(c.hint))}</div>` : ""}
    </div>
  </div>`;
}

function renderHost() {
  const d = state.dash;
  const up = d.host.tunnel_up;
  document.getElementById("host-control").innerHTML = `
    <div class="card-title-row">
      <h2>کنترل تونل میزبان</h2>
      <span class="chip ${up ? "ok" : ""}">${up ? "فعال" : "خاموش"}</span>
    </div>
    <div class="banner ${up ? "ok" : ""}" style="margin-bottom:12px">
      ${
        up
          ? "تونل WireGuard روی این دستگاه بالا است و افراد فعال می‌توانند وصل شوند."
          : "برای روشن‌کردن تونل، اول از صفحه‌ی افراد حداقل یک نفر اضافه کن. برنامه برای تنظیم فایروال و سرویس ممکن است رمز مدیر بخواهد."
      }
    </div>
    <div class="btn-row">
      ${up ? '<button class="btn danger" data-action="host-stop">■ توقف میزبانی</button>' : '<button class="btn primary" data-action="host-start">▶ شروع میزبانی</button>'}
      <button class="btn" data-action="host-start">↻ اعمال مجدد / ترمیم فایروال</button>
      <button class="btn ghost" data-action="open-bundle">📦 بسته کلاینت</button>
    </div>
    <div class="muted small" style="margin-top:12px">فایروال فقط پورت تونل (UDP ${faNum(d.host.port)})، پورت پیام‌رسان در ناحیه‌ی تونل (TCP ${faNum(d.settings.messenger_port)}) و در صورت نیاز فوروارد LAN را باز می‌کند؛ پورت‌های ۸۰ و ۴۴۳ باز نمی‌شوند.</div>
  `;

  document.getElementById("host-info").innerHTML = `
    <div class="card-title-row"><h2>اطلاعات تونل</h2></div>
    <dl class="kv">
      <dt>رابط</dt><dd class="mono">${esc(d.host.interface)}</dd>
      <dt>پورت UDP</dt><dd class="mono">${esc(d.host.port)}</dd>
      <dt>شبکه</dt><dd class="mono">${esc(d.host.subnet)}</dd>
      <dt>آدرس میزبان</dt><dd class="mono">${esc(d.host.host_ip)}</dd>
      <dt>IP عمومی</dt><dd class="mono">${esc(d.host.public_ip || "—")}</dd>
      <dt>Endpoint</dt><dd class="mono">${esc(d.host.endpoint || "—")}</dd>
      <dt>IP محلی</dt><dd class="mono">${esc(d.host.local.ip || "—")}</dd>
      <dt>درگاه روتر</dt><dd class="mono">${esc(d.host.local.gateway || "—")}</dd>
      <dt>وضعیت</dt><dd>${up ? "تونل فعال" : "تونل خاموش"}${d.host.cgnat ? " · پشت CGNAT" : ""}</dd>
    </dl>
    ${d.host.cgnat ? '<div class="banner warn" style="margin-top:12px">IP عمومی در محدوده‌ی CGNAT است. برای اتصال مستقیم باید از پشتیبانی روتر/ISP یا حالت رله استفاده کنی؛ بازکردن پورت روی روتر خانگی معمولاً کافی نیست.</div>' : ""}
    ${d.host.endpoint_changed ? '<div class="banner warn" style="margin-top:12px">IP عمومی تغییر کرده است. کدها و Endpoint به‌روزرسانی شدند؛ اگر کسی وصل نمی‌شود کد جدید را برایش بفرست.</div>' : ""}
  `;

  document.getElementById("host-code").innerHTML = `
    <div class="card-title-row">
      <h2>کد و کلید عمومی میزبان</h2>
      ${d.host.code ? `<button class="btn small" data-action="copy" data-copy="${esc(d.host.code)}">کپی کد D1</button>` : ""}
    </div>
    ${
      d.host.code
        ? `<div class="muted small" style="margin-bottom:5px">کد آدرس (D1) فقط آدرس و پورت را دارد و به‌تنهایی کلید ندارد؛ برای هر فرد از کد D2 کامل استفاده کن.</div><div class="code-box">${esc(d.host.code)}</div>`
        : '<div class="empty">کد آماده نیست. بعد از روشن‌کردن میزبانی و گرفتن IP عمومی اینجا ظاهر می‌شود.</div>'
    }
    <div class="card-title-row" style="margin-top:12px;margin-bottom:5px">
      <div class="muted small">کلید عمومی میزبان</div>
      ${d.host.public_key ? `<button class="btn small ghost" data-action="copy" data-copy="${esc(d.host.public_key)}">کپی کلید</button>` : ""}
    </div>
    <div class="code-box" style="max-height:70px">${esc(d.host.public_key || "—")}</div>
    <div class="btn-row" style="margin-top:10px">
      <button class="btn" data-action="goto" data-page="people">ساخت کد D2 برای افراد</button>
      <button class="btn ghost" data-action="open-bundle">ساخت پوشه‌ی Dirin-Client</button>
    </div>
  `;

  const routerInfo = d.router;
  const routerPortInfo = (d.diagnose && d.diagnose.port_info) || {};
  document.getElementById("host-router").innerHTML = `
    <div class="card-title-row">
      <h2>مودم و روتر</h2>
      <span class="chip ${routerInfo.manage ? "ok" : ""}">${routerInfo.manage ? "مدیریت خودکار روشن" : "دستی"}</span>
    </div>
    <dl class="kv" style="margin-bottom:10px">
      <dt>آدرس روتر</dt><dd class="mono">${esc(routerInfo.address || "—")}</dd>
      <dt>درگاه فعلی</dt><dd class="mono">${esc(routerInfo.gateway || "—")}</dd>
      <dt>IP محلی</dt><dd class="mono">${esc(routerInfo.local_ip || "—")}</dd>
      <dt>پورت تونل</dt><dd class="mono">${esc(d.host.port)} / UDP</dd>
    </dl>
    ${routerPortInfo.tried && !routerPortInfo.opened ? `<div class="banner warn" style="margin-bottom:10px">بازکردن خودکار جواب نداد${routerPortInfo.router ? ` (${esc(routerPortInfo.router)})` : ""}؛ با راهنمای گام‌به‌گام دستی پورت را خودت باز کن.</div>` : ""}
    <div class="btn-row">
      <button class="btn primary" data-action="router-open">↗ بازکردن خودکار پورت (UPnP/NAT-PMP)</button>
      <button class="btn" data-action="router-guide">📘 راهنمای گام‌به‌گام دستی</button>
    </div>
    <div class="muted small" style="margin-top:10px">اگر روتر UPnP یا NAT-PMP نداشته باشد یا خودکار اجازه ندهد، راهنمای گام‌به‌گام با مقادیر آماده (UDP ${esc(d.host.port)} → ${esc(routerInfo.local_ip || "IP این کامپیوتر")}) و آموزش پنل روتر را باز می‌کند.</div>
  `;

  const fw = d.firewall || {};
  const probe = fw.probe;
  document.getElementById("host-firewall").innerHTML = `
    <div class="card-title-row">
      <h2>فایروال و فوروارد</h2>
      <button class="btn small" data-action="firewall-probe">بررسی با دسترسی مدیر</button>
    </div>
    <dl class="kv" style="margin-bottom:10px">
      <dt>مدیر فایروال</dt><dd class="mono">${esc(fw.manager || "—")}</dd>
      <dt>وضعیت بررسی</dt><dd>${probe ? "انجام شد" : esc(t(fw.error || "هنوز بررسی نشده"))}</dd>
    </dl>
    ${
      probe
        ? `<dl class="kv" style="margin-bottom:10px">
            <dt>IP Forwarding</dt><dd>${probe.ip_forward ? "فعال" : "غیرفعال"}</dd>
            <dt>فایروال</dt><dd class="mono">${esc(probe.firewall || "—")}</dd>
            <dt>قاعده TTL</dt><dd>${probe.firewall_ttl ? "باز" : "بسته"}</dd>
            <dt>فوروارد LAN</dt><dd>${probe.firewall_forwarded ? "باز" : "بسته"}</dd>
            <dt>سرویس WireGuard</dt><dd>${probe.service_active ? "فعال" : "غیرفعال"} · ${probe.service_enabled ? "enable" : "disable"}</dd>
            <dt>رابط تونل</dt><dd>${probe.interface_running ? "بالا" : "پایین"}</dd>
            <dt>تنظیمات یکسان</dt><dd>${probe.config_matches ? "بله" : "خیر"}</dd>
          </dl>
          ${(probe.errors || []).length ? `<div class="banner bad">${esc((probe.errors || []).map(t).join(" · "))}</div>` : ""}`
        : ""
    }
    <div class="muted small" style="margin:8px 0 4px">قواعد برنامه‌ریزی‌شده:</div>
    <div class="code-box" style="max-height:120px">${esc((fw.planned_rules || []).join("\n") || "—")}</div>
  `;
}

function renderPeople() {
  const d = state.dash;
  document.getElementById("people-add").innerHTML = `
    <div class="card-title-row"><h2>افزودن فرد / دستگاه</h2></div>
    <form id="peer-add-form" class="form-row" style="align-items:end">
      <label class="field">نام
        <input type="text" id="peer-name" placeholder="مثلاً لپ‌تاپ سارا" maxlength="64" required />
      </label>
      <label class="field">آدرس تونل (اختیاری)
        <input type="text" id="peer-ip" placeholder="خودکار از ${esc(d.host.subnet)}" />
      </label>
      <div style="grid-column:1/-1"><button class="btn primary" type="submit">+ افزودن</button></div>
    </form>
    <div class="muted small" style="margin-top:8px">بعد از افزودن، دکمه‌ی «کد D2» را بزن و کد کامل را به آن فرد بده. کد D2 شامل کلید خصوصی و آدرس آن دستگاه است و فقط باید به خودش برسد.</div>
  `;

  const peers = d.host.peers || [];
  document.getElementById("people-list").innerHTML = peers.length
    ? `<div class="card"><div class="card-title-row"><h2>افراد (${faNum(peers.length)})</h2><button class="btn ghost small" data-action="open-bundle">📦 بسته کلاینت</button></div>
        <div class="list">${peers
          .map(
            (p) => `
          <div class="list-item">
            <span class="dot ${p.online ? "ok" : p.enabled ? "" : "bad"}"></span>
            <div class="grow">
              <div class="list-title">${esc(p.name)}
                ${p.online ? '<span class="chip ok">آنلاین</span>' : p.enabled ? '<span class="chip">آفلاین</span>' : '<span class="chip bad">غیرفعال</span>'}
              </div>
              <div class="list-sub" style="direction:ltr;text-align:right;font-family:var(--mono)">${esc(p.ip)} · ${esc(shortKey(p.public))}…</div>
            </div>
            <div class="btn-row">
              <button class="btn small primary" data-action="peer-code" data-id="${esc(p.id)}">کد D2</button>
              <button class="btn small ghost" data-action="peer-toggle" data-id="${esc(p.id)}" data-enabled="${p.enabled ? "false" : "true"}">${p.enabled ? "غیرفعال" : "فعال"}</button>
              <button class="btn small ghost danger" data-action="peer-remove" data-id="${esc(p.id)}" data-name="${esc(p.name)}">حذف</button>
            </div>
          </div>`
          )
          .join("")}</div></div>`
    : `<div class="card"><div class="empty">هنوز فردی اضافه نشده است. نام یک دستگاه را وارد کن تا کد D2 بگیرد.</div></div>`;

  document.getElementById("people-code").innerHTML = `
    <div class="card-title-row"><h2>کد D2 چیست؟</h2></div>
    <div class="muted small">کد D2 یک خط بلند است که تمام اطلاعات اتصال یک نفر را دارد: آدرس میزبان، پورت، کلید عمومی میزبان، کلید خصوصی آن فرد، آدرس تونل و تنظیمات LAN/RouteAll. فرد در صفحه‌ی «اتصال» آن را وارد می‌کند و فقط دکمه‌ی «اتصال» را می‌زند. کد D2 را فقط با صاحب همان دستگاه به اشتراک بگذار.</div>
    <div class="btn-row" style="margin-top:10px">
      <button class="btn" data-action="goto" data-page="host">بازگشت به میزبانی</button>
      <button class="btn ghost" data-action="open-bundle">ساخت پوشه‌ی Dirin-Client</button>
    </div>
  `;
}

function renderJoin() {
  const d = state.dash;
  const g = d.guest;
  const up = g.tunnel && g.tunnel.up;
  document.getElementById("join-form").innerHTML = `
    <div class="card-title-row"><h2>اتصال به میزبان</h2></div>
    <form id="guest-join-form">
      <label class="field" style="margin-bottom:10px">کد D2 یا متن فایل dirin.conf
        <textarea id="join-code" rows="5" placeholder="D2… یا محتوای کامل فایل dirin.conf را اینجا بچسبان"></textarea>
      </label>
      <div class="btn-row">
        <label class="btn ghost small" style="cursor:pointer">📂 خواندن فایل dirin.conf<input type="file" id="join-file" accept=".conf,.txt,text/plain" hidden /></label>
        <button class="btn primary" type="submit">⇄ اتصال</button>
        ${g.saved_config ? '<button class="btn ghost" type="button" data-action="guest-reconnect">اتصال با تنظیمات ذخیره‌شده</button>' : ""}
      </div>
    </form>
    <div class="banner" style="margin-top:12px">اتصال نیاز به دسترسی مدیر دارد (pkexec/sudo در لینوکس، UAC در ویندوز). بعد از اتصال، پیام‌رسان و شبکه‌ی LAN تونل فعال می‌شوند. مهمان‌ها از طریق میزبان می‌توانند به هم پیام و فایل بفرستند.</div>
  `;

  document.getElementById("join-status").innerHTML = `
    <div class="card-title-row">
      <h2>وضعیت اتصال مهمان</h2>
      <span class="chip ${up ? "ok" : g.ready ? "warn" : ""}">${up ? "متصل" : g.ready ? "ذخیره‌شده" : "وارد نشده"}</span>
    </div>
    ${
      g.ready
        ? `<dl class="kv">
            <dt>میزبان</dt><dd class="mono">${esc(g.endpoint)}:${esc(g.port)}</dd>
            <dt>آدرس تونل</dt><dd class="mono">${esc(g.allowed || g.subnet || "—")}</dd>
            <dt>کلید عمومی میزبان</dt><dd class="mono">${esc(shortKey(g.host_public))}…</dd>
            <dt>رابط</dt><dd class="mono">${esc(g.interface || "dirin-guest")}</dd>
            <dt>تونل</dt><dd>${up ? "بالا" : "پایین"}${g.tunnel && g.tunnel.online ? " · هندشیک برقرار" : ""}${g.tunnel && g.tunnel.handshake_ago != null ? " · " + faNum(g.tunnel.handshake_ago) + " ثانیه پیش" : ""}</dd>
          </dl>
          <div class="btn-row" style="margin-top:12px">
            <button class="btn" data-action="guest-reconnect">↻ اتصال مجدد</button>
            <button class="btn danger" data-action="guest-leave" ${up ? "" : "disabled"}>■ قطع اتصال</button>
          </div>`
        : '<div class="empty">هنوز به میزبانی وصل نشده‌ای. کد D2 را از میزبان بگیر و در فرم کنار وارد کن.</div>'
    }
  `;

  document.getElementById("join-address").innerHTML = `
    <div class="card-title-row"><h2>تغییر آدرس میزبان (بدون تغییر کلیدها)</h2></div>
    <form id="guest-change-form" class="form-row" style="align-items:end">
      <label class="field" style="grid-column:1/-1">کد D1 جدید، D2 جدید یا آدرس IP:port
        <input type="text" id="guest-change-code" placeholder="مثلاً D1… یا 203.0.113.5:51820" ${g.saved_config ? "" : "disabled"} />
      </label>
      <div><button class="btn" type="submit" ${g.saved_config ? "" : "disabled"}>تغییر آدرس و اتصال مجدد</button></div>
    </form>
    <div class="muted small" style="margin-top:8px">اگر IP عمومی میزبان عوض شده باشد، کد جدید را اینجا وارد کن؛ کلیدهای تونل دست‌نخورده می‌مانند. این کار برای کد D2 هم انجام می‌شود و کلیدهای موجود حفظ می‌شوند.</div>
  `;
}

function renderDiagnostics() {
  const d = state.dash;
  const diag = d.diagnose;
  document.getElementById("diag-head").innerHTML = `
    <div class="card-title-row">
      <h2>${esc(t(diag.headline))}</h2>
      <div class="btn-row">
        <span class="chip ${d.host.tunnel_up || (d.guest.tunnel && d.guest.tunnel.up) ? "ok" : ""}">${d.host.tunnel_up ? "میزبان فعال" : d.guest.tunnel && d.guest.tunnel.up ? "مهمان متصل" : "تونل قطع"}</span>
        <button class="btn small" data-action="diag-refresh">↻ بررسی مجدد</button>
      </div>
    </div>
    <div class="muted" style="margin-bottom:8px">${esc(t(diag.detail || ""))}</div>
    <dl class="kv">
      <dt>IP عمومی</dt><dd class="mono">${esc(d.host.public_ip || "—")}</dd>
      <dt>IP محلی</dt><dd class="mono">${esc(d.host.local.ip || "—")}</dd>
      <dt>درگاه</dt><dd class="mono">${esc(d.host.local.gateway || "—")}</dd>
      <dt>CGNAT</dt><dd>${d.host.cgnat ? "بله (اتصال مستقیم سخت‌تر است)" : "خیر"}</dd>
    </dl>
  `;

  document.getElementById("diag-checks").innerHTML = `
    <div class="card-title-row"><h2>بررسی‌ها</h2></div>
    <div>${(diag.checks || []).map(checkHtml).join("") || '<div class="empty">بررسی‌ای موجود نیست</div>'}</div>
  `;

  const fw = d.firewall || {};
  const probe = fw.probe;
  document.getElementById("diag-firewall").innerHTML = `
    <div class="card-title-row">
      <h2>فایروال و فوروارد</h2>
      <button class="btn small" data-action="firewall-probe">بررسی با دسترسی مدیر</button>
    </div>
    <dl class="kv">
      <dt>مدیر فایروال</dt><dd class="mono">${esc(fw.manager || "—")}</dd>
      <dt>وضعیت</dt><dd>${probe ? "بررسی شد" : esc(t(fw.error || "بررسی نشده"))}</dd>
    </dl>
    ${
      probe
        ? `<dl class="kv" style="margin-top:8px">
            <dt>IP Forwarding</dt><dd>${probe.ip_forward ? "فعال" : "غیرفعال"}</dd>
            <dt>فایروال</dt><dd class="mono">${esc(probe.firewall || "—")}</dd>
            <dt>TTL</dt><dd>${probe.firewall_ttl ? "باز" : "بسته"}</dd>
            <dt>فوروارد LAN</dt><dd>${probe.firewall_forwarded ? "باز" : "بسته"}</dd>
            <dt>سرویس</dt><dd>${probe.service_active ? "فعال" : "غیرفعال"}</dd>
            <dt>رابط</dt><dd>${probe.interface_running ? "بالا" : "پایین"}</dd>
          </dl>`
        : ""
    }
    <div class="muted small" style="margin:10px 0 4px">قواعد برنامه‌ریزی‌شده:</div>
    <div class="code-box" style="max-height:130px">${esc((fw.planned_rules || []).join("\n") || "—")}</div>
  `;

  const r = d.router;
  const portInfo = (d.diagnose && d.diagnose.port_info) || {};
  const routerAddr = r.gateway || r.address || "—";
  const localIp = r.local_ip || "—";
  document.getElementById("diag-router").innerHTML = `
    <div class="card-title-row">
      <h2>روتر و پورت</h2>
      <div class="btn-row">
        <button class="btn small primary" data-action="router-open">↗ تلاش خودکار (UPnP/NAT-PMP)</button>
        <button class="btn small ghost" data-action="router-guide">راهنمای گام‌به‌گام دستی</button>
      </div>
    </div>
    <dl class="kv">
      <dt>آدرس روتر</dt><dd class="mono">${esc(routerAddr)}</dd>
      <dt>IP این کامپیوتر</dt><dd class="mono">${esc(localIp)}</dd>
      <dt>پورت تونل</dt><dd class="mono">${esc(d.host.port)} / UDP</dd>
      ${portInfo.router ? `<dt>روتر شناسایی‌شده</dt><dd>${esc(portInfo.router)}</dd>` : ""}
    </dl>
    ${
      portInfo.opened
        ? `<div class="banner ok" style="margin-top:10px">پورت ${esc(d.host.port)}/UDP با ${esc(portInfo.method || "روتر")} باز شد.</div>`
        : `<div class="banner warn" style="margin-top:10px"><strong>روتر خودکار پورت را باز نکرد؟</strong> نگران نباش؛ با راهنمای گام‌به‌گام دستی، مقادیر آماده (UDP ${esc(d.host.port)} → ${esc(localIp)}) و مراحل ساخت قانون در پنل روتر را ببین.</div>
           <div class="btn-row" style="margin-top:10px"><button class="btn small" data-action="router-guide">📘 آموزش گام‌به‌گام بازکردن دستی پورت</button></div>`
    }
  `;
}

function renderSettings(force) {
  if (!state.dash) return;
  if (!force && state.settingsDirty) return;
  const s = state.dash.settings;
  const form = document.getElementById("settings-form");
  form.innerHTML = `
    <div class="card">
      <div class="card-title-row"><h2>تونل</h2></div>
      <div class="form-row three">
        <label class="field">رابط (interface)<input type="text" name="interface" value="${esc(s.interface)}" /></label>
        <label class="field">پورت UDP<input type="number" name="port" min="1" max="65535" value="${esc(s.port)}" /></label>
        <label class="field">شبکه (CIDR)<input type="text" name="subnet" value="${esc(s.subnet)}" dir="ltr" /></label>
      </div>
      <div class="form-row three">
        <label class="field">آدرس میزبان<input type="text" name="host_ip" value="${esc(s.host_ip)}" dir="ltr" /></label>
        <label class="field">MTU<input type="number" name="mtu" min="576" max="9000" value="${esc(s.mtu)}" /></label>
        <label class="field">Keepalive (ثانیه)<input type="number" name="keepalive" min="0" max="65535" value="${esc(s.keepalive)}" /></label>
      </div>
      <div class="form-row">
        <label class="field">DNS (اختیاری)<input type="text" name="dns" value="${esc(s.dns)}" dir="ltr" /></label>
        <div>
          <label class="check"><input type="checkbox" name="share_lan" ${s.share_lan ? "checked" : ""} /> اشتراک شبکه‌ی محلی (Share LAN)</label>
          <label class="check"><input type="checkbox" name="route_all" ${s.route_all ? "checked" : ""} /> مسیر همه‌ی ترافیک از تونل (Route All)</label>
        </div>
      </div>
    </div>

    <div class="card">
      <div class="card-title-row"><h2>پیام‌رسان</h2></div>
      <div class="form-row three">
        <label class="field">نام نمایشی من<input type="text" name="peer_name" value="${esc(s.peer_name)}" placeholder="پیش‌فرض: نام دستگاه" /></label>
        <label class="field">پورت پیام‌رسان<input type="number" name="messenger_port" min="1024" max="65535" value="${esc(s.messenger_port)}" /></label>
        <div>
          <label class="check"><input type="checkbox" name="messenger_enabled" ${s.messenger_enabled ? "checked" : ""} /> پیام‌رسان فعال باشد</label>
          <label class="check"><input type="checkbox" name="messenger_notify" ${s.messenger_notify ? "checked" : ""} /> اعلان پیام‌های جدید</label>
        </div>
      </div>
      <div class="muted small">هر دو طرف باید یک پورت پیام‌رسان داشته باشند (پیش‌فرض ۵۱۸۲۱). پورت پیام‌رسان فقط داخل تونل شنیده می‌شود و از اینترنت باز نیست.</div>
    </div>

    <div class="card">
      <div class="card-title-row"><h2>روتر و مودم</h2></div>
      <div class="form-row three">
        <label class="field">آدرس روتر<input type="text" name="router_address" value="${esc(s.router_address)}" dir="ltr" /></label>
        <label class="field">نام کاربری<input type="text" name="router_username" value="${esc(s.router_username)}" dir="ltr" /></label>
        <label class="field">رمز روتر ${s.has_router_password ? "(ذخیره شده)" : ""}<input type="password" name="router_password" value="" placeholder="${s.has_router_password ? "برای تغییر رمز جدید بزن" : "اختیاری"}" autocomplete="new-password" /></label>
      </div>
      <div class="form-row">
        <label class="field">رابط WAN<input type="text" name="router_wan_interface" value="${esc(s.router_wan_interface)}" dir="ltr" /></label>
        <div>
          <label class="check"><input type="checkbox" name="manage_router" ${s.manage_router ? "checked" : ""} /> مدیریت خودکار روتر (UPnP/NAT-PMP)</label>
          ${s.has_router_password ? '<label class="check"><input type="checkbox" name="clear_router_password" /> پاک‌کردن رمز ذخیره‌شده‌ی روتر</label>' : ""}
        </div>
      </div>
      <div class="muted small">رمز فقط روی همین دستگاه و در فایل محافظت‌شده ذخیره می‌شود. بازکردن پورت از طریق UPnP/NAT-PMP انجام می‌شود؛ برای روترهایی که این قابلیت را ندارند راهنمای دستی نمایش داده می‌شود.</div>
    </div>

    <div class="card">
      <div class="card-title-row"><h2>نمایش و برنامه</h2></div>
      <div class="form-row three">
        <label class="field">تم
          <select name="theme">
            <option value="system" ${s.theme === "system" ? "selected" : ""}>هماهنگ با سیستم</option>
            <option value="dark" ${s.theme === "dark" ? "selected" : ""}>تیره</option>
            <option value="light" ${s.theme === "light" ? "selected" : ""}>روشن</option>
          </select>
        </label>
        <label class="field">زبان
          <select name="language">
            <option value="fa" ${s.language === "fa" ? "selected" : ""}>فارسی</option>
            <option value="en" ${s.language === "en" ? "selected" : ""}>English</option>
          </select>
        </label>
        <label class="field">فاصله‌ی بررسی خودکار (ثانیه)<input type="number" name="interval" min="15" max="3600" value="${esc(s.interval)}" /></label>
      </div>
      <div class="muted small">رابط کاربری این نسخه فارسی است؛ زبان مستندات و کلیدها انگلیسی/فارسی است. تغییر تنظیمات، پیام‌رسان را متوقف می‌کند و بعد از ذخیره دوباره راه می‌افتد.</div>
    </div>

    <div class="settings-actions">
      <button class="btn ghost" type="button" data-action="settings-reset">بازنشانی فرم</button>
      <button class="btn primary" type="submit">ذخیره‌ی تنظیمات</button>
    </div>
  `;
  state.settingsDirty = false;
}

function collectSettings() {
  const form = document.getElementById("settings-form");
  const fd = new FormData(form);
  const value = (name) => fd.get(name);
  const checked = (name) => form.querySelector(`[name="${name}"]`)?.checked || false;
  const payload = {
    interface: value("interface"),
    port: Number(value("port")),
    subnet: value("subnet"),
    host_ip: value("host_ip"),
    mtu: Number(value("mtu")),
    keepalive: Number(value("keepalive")),
    dns: value("dns"),
    share_lan: checked("share_lan"),
    route_all: checked("route_all"),
    peer_name: value("peer_name"),
    messenger_port: Number(value("messenger_port")),
    messenger_enabled: checked("messenger_enabled"),
    messenger_notify: checked("messenger_notify"),
    router_address: value("router_address"),
    router_username: value("router_username"),
    router_wan_interface: value("router_wan_interface"),
    manage_router: checked("manage_router"),
    theme: value("theme"),
    language: value("language"),
    interval: Number(value("interval")),
  };
  const pw = value("router_password");
  if (pw) payload.router_password = pw;
  if (checked("clear_router_password")) payload.clear_router_password = true;
  return payload;
}

function renderAbout() {
  const info = state.info || {};
  const repo = info.repository || "https://github.com/PersianBearStudio/dirin";
  const org = info.organization_github || "https://github.com/PersianBearStudio";
  const site = info.website || "https://pearsianbearstudio.persianbearstudio.workers.dev";
  document.getElementById("about-content").innerHTML = `
    <div class="card" style="margin-bottom:16px">
      <div class="about-hero">
        <img src="logo.svg" class="about-logo" alt="Dirin" />
        <div class="grow">
          <div class="about-title">دیرین <span style="font-size:16px;color:var(--muted);font-family:var(--mono);direction:ltr">Dirin</span></div>
          <div class="about-tag">${esc(info.tagline_fa || "شبکه‌ی خودت، از هر جا")}</div>
          <div class="btn-row" style="margin-top:10px">
            <span class="chip accent">نسخه ${esc(info.version || "2.0.0")}</span>
            <span class="chip">سازنده: ${esc(info.maker || "PersianBearStudio")}</span>
            <span class="chip beta">ویندوز بتا</span>
            <span class="chip">${esc(info.platform || "")}</span>
          </div>
        </div>
      </div>
      <p class="muted" style="margin:14px 0 0">دیرین یک شبکه‌ی خصوصی و پیام‌رسان کامل روی WireGuard است: میزبانی روی لینوکس یا ویندوز، اتصال چند دستگاه، گفتگوی گروهی، ارسال فایل، تماس صوتی، اشتراک صفحه، مدیریت روتر/فایروال و سرور MCP برای اتصال هوش‌های مصنوعی. هسته‌ی برنامه با Rust نوشته شده و رابط کاربری مدرن آن با Tauri 2 روی لینوکس و ویندوز یکسان است.</p>
    </div>

    <div class="about-grid">
      <div class="card">
        <div class="card-title-row"><h2>سازنده</h2></div>
        <div style="font-weight:750;font-size:15px">PersianBearStudio</div>
        <div class="muted small" style="margin-bottom:8px">ساخت و نگهداری دیرین توسط استودیوی PersianBearStudio انجام می‌شود.</div>
        <div class="link-row">
          <button class="link-btn" data-action="open-url" data-url="${esc(repo)}">⌘ ${esc(repo)}</button>
          <button class="link-btn" data-action="open-url" data-url="${esc(org)}">⌘ ${esc(org)}</button>
          <button class="link-btn" data-action="open-url" data-url="${esc(site)}">⌘ ${esc(site)}</button>
        </div>
        <div class="muted small" style="margin-top:8px">برای بازکردن هر لینک، روی آن کلیک کن؛ مرورگر پیش‌فرض سیستم باز می‌شود.</div>
      </div>

      <div class="card">
        <div class="card-title-row"><h2>لایسنس</h2><span class="chip accent">${esc(info.license || "GPL-3.0-or-later")}</span></div>
        <div>دیرین نرم‌افزار آزاد است و تحت لایسنس <strong>GNU GPL v3 یا نسخه‌های بعدتر</strong> منتشر می‌شود. یعنی:</div>
        <ul class="license-list">
          <li>می‌توانی آزادانه برنامه را استفاده، بررسی، تغییر و بازتوزیع کنی.</li>
          <li>اگر نسخه‌ی تغییریافته را پخش می‌کنی، باید کد منبع آن را هم تحت همین لایسنس در دسترس بگذاری.</li>
          <li>این برنامه «همان‌گونه که هست» ارائه می‌شود و هیچ ضمانتی — حتی برای کارکرد یا مناسب‌بودن برای هدفی خاص — ندارد.</li>
          <li>کد منبع کامل در مخزن GitHub پروژه در دسترس است.</li>
        </ul>
      </div>

      <div class="card">
        <div class="card-title-row"><h2>فناوری</h2></div>
        <dl class="kv">
          <dt>هسته</dt><dd>Rust (dirin-core) + WireGuard</dd>
          <dt>رابط</dt><dd>Tauri 2 + WebView سیستمی (یک UI یکسان برای لینوکس و ویندوز)</dd>
          <dt>پیام‌رسان</dt><dd>TCP روی تونل با احراز هویت HMAC، رله‌ی میزبان، فایل/صدا/صفحه</dd>
          <dt>MCP</dt><dd>سرور stdio با ابزارهای dirin_*، messenger_* و lan_* برای هوش‌های مصنوعی</dd>
          <dt>ویندوز</dt><dd>ساخت ویندوز در این نسخه بتا است و باید روی خود ویندوز آزمایش شود.</dd>
        </dl>
      </div>

      <div class="card">
        <div class="card-title-row"><h2>اتصال هوش‌های مصنوعی (MCP)</h2></div>
        <div class="muted small">باینری <span style="font-family:var(--mono);direction:ltr;display:inline-block">dirin-mcp</span> یک سرور Model Context Protocol روی stdio است. دو هوش مصنوعی حتی بیرون از شبکه می‌توانند با ابزارهای <span style="font-family:var(--mono)">lan_*</span> در یک اتاق شبیه‌سازی LAN پیام و فایل ردوبدل کنند، یا از ابزارهای <span style="font-family:var(--mono)">messenger_*</span> و <span style="font-family:var(--mono)">dirin_*</span> برای کنترل تونل واقعی استفاده کنند.</div>
        <div class="code-box" style="margin-top:8px">DIRIN_MCP_NAME=alpha dirin-mcp
DIRIN_MCP_NAME=beta  dirin-mcp</div>
        <div class="muted small" style="margin-top:8px">نمونه‌ی ابزارها: <span style="font-family:var(--mono)">lan_join_room</span>، <span style="font-family:var(--mono)">lan_send</span>، <span style="font-family:var(--mono)">lan_receive</span>، <span style="font-family:var(--mono)">lan_send_file</span>، <span style="font-family:var(--mono)">messenger_send</span>.</div>
      </div>
    </div>
    <div class="card" style="margin-top:16px;text-align:center">
      <div style="font-weight:750">دیرین · ${esc(info.tagline_fa || "شبکه‌ی خودت، از هر جا")}</div>
      <div class="muted small" style="margin-top:4px">ساخته‌شده با ♥ توسط ${esc(info.maker || "PersianBearStudio")} · لایسنس ${esc(info.license || "GPL-3.0-or-later")}</div>
    </div>
  `;
}

function renderMessages() {
  const container = document.getElementById("messages");
  if (!container) return;
  const history = state.messenger.history || [];
  if (!history.length) {
    container.innerHTML = `<div class="empty" style="margin:auto;max-width:360px">${state.messenger.running ? "هنوز پیامی نیست. اولین پیام را بفرست!" : "پیام‌رسان خاموش است. بعد از فعال‌شدن تونل، از دکمه‌ی «شروع» در کنار استفاده کن."}</div>`;
    return;
  }
  container.innerHTML = history
    .map((m) => {
      const mine = m.mine;
      const name = mine ? "تو" : m.from_name || contactName(m.from);
      let bubble;
      if (m.kind === "file") {
        bubble = `<div class="msg-bubble msg-file">
          <span class="file-ico">📄</span>
          <div>
            <div class="file-name">${esc(m.file_name || m.text)}</div>
            ${m.file_path ? `<div class="file-path">${esc(m.file_path)}</div>` : `<div class="file-path">${m.file_sent ? "ارسال شد ✓" : "در حال انتقال…"}</div>`}
          </div>
        </div>`;
      } else {
        bubble = `<div class="msg-bubble">${esc(m.text)}</div>`;
      }
      return `<div class="msg-row ${mine ? "mine" : "theirs"}">
        <div class="msg-meta">${esc(name)} · ${esc(fmtTime(m.at))}</div>
        ${bubble}
      </div>`;
    })
    .join("");
}

function scrollMessages() {
  const el = document.getElementById("messages");
  if (el) el.scrollTop = el.scrollHeight;
}

function pushMessage(message) {
  if (!message || !message.id) return;
  const history = state.messenger.history || (state.messenger.history = []);
  if (history.some((m) => m.id === message.id)) return;
  history.push(message);
  if (history.length > 400) history.splice(0, history.length - 400);
  if (state.page === "messenger") {
    renderMessages();
    scrollMessages();
  }
}

function renderFileProgress() {
  const el = document.getElementById("file-progress");
  if (!el) return;
  const entries = Object.values(state.fileProgress || {});
  if (!entries.length) {
    el.classList.add("hidden");
    el.innerHTML = "";
    return;
  }
  el.classList.remove("hidden");
  el.innerHTML = entries
    .map((p) => {
      const pct = p.total > 0 ? Math.min(100, Math.round((p.sent / p.total) * 100)) : 100;
      const mine = p.from === state.messenger.self_public;
      return `<div>
        <div style="display:flex;justify-content:space-between;gap:8px">
          <span>${mine ? "ارسال" : "دریافت"} ${esc(p.name)}</span><span>${faNum(pct)}٪ · ${esc(fmtSize(p.sent))} از ${esc(fmtSize(p.total))}</span>
        </div>
        <div class="progress-track"><div class="progress-fill" style="width:${pct}%"></div></div>
      </div>`;
    })
    .join("");
}

function renderCallBar() {
  const bar = document.getElementById("call-bar");
  if (!bar) return;
  const call = state.call;
  if (!call) {
    bar.classList.add("hidden");
    bar.innerHTML = "";
    return;
  }
  bar.classList.remove("hidden");
  const name = call.peer_name || contactName(call.peer);
  if (call.state === "ringing") {
    bar.innerHTML = `<span class="dot warn pulse"></span><div class="grow">در حال زنگ‌زدن به ${esc(name)}…</div><button class="btn small danger" data-action="call-end" data-id="${esc(call.id)}">لغو</button>`;
  } else {
    bar.innerHTML = `<span class="dot ok"></span><div class="grow">تماس صوتی با ${esc(name)} برقرار است · <span id="call-timer" dir="ltr">00:00</span></div><button class="btn small danger" data-action="call-end" data-id="${esc(call.id)}">پایان تماس</button>`;
    updateCallTimer();
  }
}

function updateCallTimer() {
  const el = document.getElementById("call-timer");
  if (!el || !state.call || !state.call.startedAt) return;
  const seconds = Math.max(0, Math.floor((Date.now() - state.call.startedAt) / 1000));
  const mm = String(Math.floor(seconds / 60)).padStart(2, "0");
  const ss = String(seconds % 60).padStart(2, "0");
  el.textContent = `${mm}:${ss}`;
}

function renderScreenBar() {
  const bar = document.getElementById("screen-bar");
  const viewer = document.getElementById("screen-viewer");
  const img = document.getElementById("screen-img");
  const title = document.getElementById("screen-viewer-title");
  if (!bar || !viewer) return;
  const call = state.screenViewer;
  if (!call) {
    bar.classList.add("hidden");
    bar.innerHTML = "";
    viewer.classList.add("hidden");
    return;
  }
  bar.classList.remove("hidden");
  const name = call.peer_name || contactName(call.peer);
  if (call.state === "ringing") {
    bar.innerHTML = `<span class="dot warn pulse"></span><div class="grow">در حال پیشنهاد اشتراک صفحه به ${esc(name)}…</div><button class="btn small danger" data-action="screen-stop-active">لغو</button>`;
    viewer.classList.add("hidden");
  } else {
    bar.innerHTML = `<span class="dot ok"></span><div class="grow">اشتراک صفحه با ${esc(name)} فعال است</div><button class="btn small danger" data-action="screen-stop-active">پایان اشتراک</button>`;
    if (state.screenFrame && state.screenFrame.id === call.id) {
      viewer.classList.remove("hidden");
      if (title) title.textContent = "صفحه‌ی " + name;
      if (img) img.src = "data:image/jpeg;base64," + state.screenFrame.jpeg;
    } else {
      viewer.classList.remove("hidden");
      if (title) title.textContent = "در انتظار تصویر از " + name + "…";
    }
  }
}

function renderMessenger() {
  if (!state.dash) return;
  const m = state.messenger;
  const contacts = m.contacts || [];
  const roleLine = document.getElementById("msg-role-line");
  if (roleLine) {
    roleLine.textContent = m.running
      ? m.role === "host"
        ? "پیام‌رسان میزبان فعال است"
        : "پیام‌رسان مهمان فعال است"
      : m.error
      ? "خطا: " + m.error
      : "خاموش — تونل را روشن کن";
  }
  const self = document.getElementById("msg-self");
  if (self) {
    self.innerHTML = m.running
      ? `<div>شناسه‌ی من:</div><div style="direction:ltr;text-align:right;font-family:var(--mono)">${esc(shortKey(m.self_public))}…</div>`
      : "برای شروع، ابتدا تونل را روشن کن.";
  }
  const startBtn = document.getElementById("msg-start-btn");
  if (startBtn) {
    startBtn.disabled = m.running;
    startBtn.textContent = m.running ? "فعال" : "شروع";
  }
  const stopBtn = document.getElementById("msg-stop-btn");
  if (stopBtn) stopBtn.disabled = !m.running;

  const list = document.getElementById("contacts-list");
  if (list) {
    if (!m.running) {
      list.innerHTML = '<div class="empty">پیام‌رسان خاموش است</div>';
    } else if (!contacts.length) {
      list.innerHTML = '<div class="empty">هنوز مخاطبی نیست. افراد را از صفحه‌ی «افراد» اضافه کن و منتظر اتصالشان بمان.</div>';
    } else {
      list.innerHTML = contacts
        .map(
          (c) => `<div class="contact-item ${state.selectedTarget === c.public ? "selected" : ""}" data-action="select-contact" data-public="${esc(c.public)}">
            <span class="dot ${c.online ? "ok" : ""}"></span>
            <div class="grow">
              <div class="contact-name">${esc(c.name)} ${c.is_host ? '<span class="chip accent">میزبان</span>' : ""}</div>
              <div class="contact-sub">${esc(c.ip || "")} · ${c.online ? "آنلاین" : "آفلاین"}</div>
            </div>
          </div>`
        )
        .join("");
    }
  }

  const select = document.getElementById("target-select");
  if (select) {
    const options = ['<option value="all">همه دستگاه‌ها (گروهی)</option>']
      .concat(
        contacts.map(
          (c) => `<option value="${esc(c.public)}">${esc(c.name)}${c.online ? " · آنلاین" : " · آفلاین"}</option>`
        )
      )
      .join("");
    select.innerHTML = options;
    if (state.selectedTarget !== "all" && !contacts.some((c) => c.public === state.selectedTarget)) {
      state.selectedTarget = "all";
    }
    select.value = state.selectedTarget;
    select.disabled = !m.running || !contacts.length;
  }

  const target = targetContact();
  const callBtn = document.getElementById("call-btn");
  const screenBtn = document.getElementById("screen-btn");
  if (callBtn) callBtn.disabled = !m.running || !target;
  if (screenBtn) screenBtn.disabled = !m.running || !target;
  const chatSub = document.getElementById("chat-sub");
  if (chatSub) {
    chatSub.textContent = target
      ? `پیام‌ها گروهی هستند · هدف تماس/فایل: ${target.name}`
      : "پیام‌ها برای همه‌ی دستگاه‌های متصل ارسال می‌شوند؛ برای تماس یک دستگاه را انتخاب کن";
  }
  const chatTitle = document.getElementById("chat-title");
  if (chatTitle) chatTitle.textContent = "گفتگوی گروهی";

  renderMessages();
  renderFileProgress();
  renderCallBar();
  renderScreenBar();
}

function setMessengerData(ms) {
  if (!ms) return;
  state.messenger.running = !!ms.running;
  state.messenger.role = ms.role || state.messenger.role;
  state.messenger.self_public = ms.self_public || state.messenger.self_public;
  if (Array.isArray(ms.contacts)) state.messenger.contacts = ms.contacts;
  if (Array.isArray(ms.history)) {
    state.messenger.history = ms.history;
  }
  renderSidebar();
  renderMessenger();
}

async function maybeStartMessenger(force = false) {
  if (!state.dash) return;
  if (state.messenger.running || state.starting) return;
  if (!state.dash.settings.messenger_enabled) return;
  const active = state.dash.host.tunnel_up || (state.dash.guest && state.dash.guest.tunnel && state.dash.guest.tunnel.up);
  if (!active) return;
  const now = Date.now();
  if (!force && now - state.lastStartAttempt < 8000) return;
  state.lastStartAttempt = now;
  state.starting = true;
  try {
    const ms = await invoke("messenger_start");
    state.messenger.error = "";
    setMessengerData(ms);
  } catch (e) {
    state.messenger.error = String(e);
    renderMessenger();
  } finally {
    state.starting = false;
  }
}

async function refreshMessenger() {
  try {
    const ms = await invoke("messenger_status", { limit: 300 });
    setMessengerData(ms);
    state.messenger.error = "";
  } catch (e) {
    state.messenger.error = String(e);
  }
  await maybeStartMessenger(false);
}

async function refresh() {
  try {
    state.dash = await invoke("load_dashboard");
    applyTheme(state.dash.settings.theme);
    renderSidebar();
    renderCurrentPage();
    await refreshMessenger();
    renderSidebar();
  } catch (e) {
    toast("خطا در دریافت وضعیت: " + e, "bad");
  }
}

async function copyText(text) {
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
    toast("کپی شد", "ok", 1800);
    return;
  } catch (_) {}
  try {
    await invoke("copy_text", { text });
    toast("کپی شد", "ok", 1800);
  } catch (e) {
    toast("کپی نشد: " + e, "bad");
  }
}

function routerReasonFa(reason) {
  const r = String(reason || "");
  if (r.includes("neither UPnP nor NAT-PMP")) return "این روتر UPnP یا NAT-PMP ندارد";
  if (r.includes("No network gateway")) return "درگاه شبکه پیدا نشد";
  if (r.includes("refused UPnP")) return "روتر UPnP را قبول نکرد";
  if (r.includes("username for UPnP")) return "روتر برای UPnP نام کاربری می‌خواهد";
  if (r.includes("permanent mapping")) return "روتر فقط نگاشت دائمی می‌پذیرد";
  if (r.includes("another device") || r.includes("different device")) return "این پورت قبلاً به دستگاه دیگری داده شده است";
  if (r.includes("NAT-PMP")) return "روتر به NAT-PMP جواب نداد";
  return r ? "روتر بازکردن خودکار پورت را نپذیرفت" : "روتر به UPnP/NAT-PMP جواب نداد";
}

function routerSectionHint(brand, port, ip) {
  const hints = {
    realtron: `در پنل‌های Realtron معمولاً در منوی NAT، Virtual Server، Port Forwarding یا Advanced Setup گزینهٔ «Port Forwarding» یا «Virtual Server» را پیدا می‌کنی.`,
    tplink: `TP-Link: منوی Advanced ← NAT Forwarding ← Virtual Servers (یا Port Forwarding).`,
    asus: `Asus: منوی WAN ← Virtual Server / Port Forwarding.`,
    mikrotik: `MikroTik (RouterOS): IP ← Firewall ← NAT؛ یک قانون dstnat با Protocol=udp، Dst. Port=${port} و To Addresses=${ip}:${port} بساز.`,
    huawei: `Huawei: Security ← NAT Forwarding ← Port Forwarding (یا Virtual Server).`,
    dlink: `D-Link: Advanced ← Port Forwarding / Virtual Server.`,
    linksys: `Linksys: Security ← Apps and Gaming ← Single Port Forwarding.`,
    netgear: `Netgear: Advanced ← Advanced Setup ← Port Forwarding / Port Triggering.`,
    fritz: `Fritz!Box: Internet ← Permit Access ← Port Sharing.`,
  };
  return (
    hints[brand] ||
    `نام این بخش در روترها فرق دارد: Port Forwarding، Virtual Server، NAT Forwarding، Port Mapping، Forwarding یا «بازکردن پورت». زیرمنوهای Advanced، NAT یا Network را بگرد.`
  );
}

function routerGuideHtml(res, opts = {}) {
  const d = state.dash || {};
  const settings = d.settings || {};
  const port = Number(res.port || settings.port || 51820);
  const address = res.address || settings.router_address || "192.168.1.1";
  const localIp = res.local_ip || (d.router && d.router.local_ip) || "192.168.1.100";
  const mac = res.mac || (d.router && d.router.mac) || "";
  const publicIp = d.host && !d.host.public_error ? d.host.public_ip || "" : "";
  const hostUp = !!(d.host && d.host.tunnel_up);
  const routerName = res.model || res.brand || res.router || address;
  const brand = String(res.brand || "").toLowerCase();
  const pageUrl = res.page_url || `http://${address}/`;
  const login = String(res.login || "");
  const loginLabel =
    { basic: "ورود Basic", form: "فرم ورود وب", openwrt: "OpenWrt / LuCI", referer_cookie: "ورود با کوکی" }[login] || "";
  const loginHint =
    login === "basic"
      ? `این روتر از ورود Basic استفاده می‌کند؛ مرورگر پنجرهٔ نام کاربری/رمز نشان می‌دهد. نام کاربری و رمز پنل روتر را وارد کن. اگر تغییرش نداده‌ای، معمولاً روی برچسب پشت یا زیر روتر نوشته شده است.`
      : login === "form"
        ? `صفحهٔ ورود فرم دارد؛ نام کاربری و رمز پنل روتر را وارد کن (معمولاً روی برچسب پشت روتر).`
        : login === "openwrt"
          ? `پنل OpenWrt/LuCI است؛ با نام کاربری root و رمز مدیریت وارد شو.`
          : `نام کاربری و رمز پنل روتر را وارد کن. اگر نمی‌دانی، برچسب پشت یا زیر روتر را ببین.`;
  const copyValue = `نام قانون: Dirin
پروتکل: UDP
پورت خارجی (WAN): ${port}
پورت داخلی (LAN): ${port}
IP داخلی: ${localIp}${mac ? `\nMAC: ${mac}` : ""}`;
  const failure = opts.automaticFailed
    ? `<div class="banner warn" style="margin:10px 0"><strong>بازکردن خودکار جواب نداد:</strong> ${esc(opts.reason || routerReasonFa(opts.rawReason))}. نگران نباش — با مراحل زیر خودت پورت را باز کن.</div>`
    : `<div class="banner" style="margin:10px 0">اگر روتر UPnP یا NAT-PMP ندارد یا خودکار اجازه نداد، این مراحل را دنبال کن؛ همهٔ مقادیر لازم برای تو آماده است.</div>`;
  return `
    <h2>راهنمای بازکردن دستی پورت روی روتر</h2>
    <div class="muted small">روتر: <strong>${esc(routerName)}</strong> · آدرس پنل: <span class="mono">${esc(address)}</span> · IP این کامپیوتر: <span class="mono">${esc(localIp)}</span> · پورت <span class="mono">${esc(String(port))}/UDP</span></div>
    <div class="guide-chips">
      <span class="chip accent">روتر: ${esc(routerName)}</span>
      <span class="chip">آدرس پنل: ${esc(address)}</span>
      <span class="chip">IP داخلی: ${esc(localIp)}</span>
      <span class="chip">پورت UDP: ${esc(String(port))}</span>
      ${loginLabel ? `<span class="chip">${esc(loginLabel)}</span>` : ""}
    </div>
    ${failure}
    <div class="guide-box">
      <div class="card-title-row"><h2 style="font-size:13px">این مقادیر را در پنل روتر وارد کن</h2></div>
      <div class="guide-grid">
        <div class="guide-field"><span>نام قانون</span><strong>Dirin</strong></div>
        <div class="guide-field"><span>پروتکل</span><strong>UDP</strong></div>
        <div class="guide-field"><span>پورت خارجی (WAN)</span><strong class="mono">${esc(String(port))}</strong></div>
        <div class="guide-field"><span>پورت داخلی (LAN)</span><strong class="mono">${esc(String(port))}</strong></div>
        <div class="guide-field wide"><span>IP داخلی (همین کامپیوتر)</span><strong class="mono">${esc(localIp)}</strong></div>
        ${mac ? `<div class="guide-field wide"><span>MAC این کامپیوتر (برای رزرو IP)</span><strong class="mono">${esc(mac)}</strong></div>` : ""}
      </div>
      <pre class="code-box" id="guide-copy" style="white-space:pre-wrap;direction:rtl;text-align:right">${esc(copyValue)}</pre>
      <div class="btn-row" style="margin-top:10px">
        <button class="btn small primary" data-action="copy-el" data-target="guide-copy">کپی مشخصات</button>
        <button class="btn small" data-action="open-url" data-url="${esc(pageUrl)}">باز کردن صفحهٔ روتر</button>
      </div>
    </div>

    <div class="guide-step">
      <div class="guide-num">۱</div>
      <div>
        <div class="guide-step-title">وارد پنل مدیریت روتر شو</div>
        <div class="guide-step-body">در مرورگر آدرس <span class="mono">${esc(pageUrl)}</span> را باز کن (دکمهٔ «باز کردن صفحهٔ روتر» هم همین کار را می‌کند). ${esc(loginHint)} اگر مرورگر صفحه را باز نکرد، خودت آدرس <span class="mono">${esc(address)}</span> را در نوار آدرس بنویس. رمز پنل روتر معمولاً با رمز وای‌فای یکی نیست.</div>
      </div>
    </div>

    <div class="guide-step">
      <div class="guide-num">۲</div>
      <div>
        <div class="guide-step-title">بخش فوروارد پورت را پیدا کن</div>
        <div class="guide-step-body">${esc(routerSectionHint(brand, port, localIp))} اگر گزینهٔ UPnP را دیدی می‌توانی روشنش کنی، اما قانون دستی زیر مطمئن‌تر است.</div>
      </div>
    </div>

    <div class="guide-step">
      <div class="guide-num">۳</div>
      <div>
        <div class="guide-step-title">یک قانون فوروارد جدید بساز</div>
        <div class="guide-step-body">
          <p style="margin:0 0 6px">روی <strong>Add / Add New / New Rule</strong> بزن و این مقادیر را وارد کن:</p>
          <ul class="guide-list">
            <li><strong>نام / Service:</strong> Dirin (اختیاری)</li>
            <li><strong>Protocol:</strong> UDP — مهم است، TCP نباشد!</li>
            <li><strong>External / WAN / Public Port:</strong> <span class="mono">${esc(String(port))}</span></li>
            <li><strong>Internal / LAN / Private Port:</strong> <span class="mono">${esc(String(port))}</span></li>
            <li><strong>Internal / Server IP:</strong> <span class="mono">${esc(localIp)}</span> — این IP همین کامپیوتر است؛ IP روتر (<span class="mono">${esc(address)}</span>) را وارد نکن.</li>
            <li><strong>Remote Host / Source:</strong> خالی بگذار (یا Any)</li>
            <li><strong>Enabled:</strong> تیک بزن، بعد <strong>Save / Apply</strong> را بزن.</li>
          </ul>
          <p style="margin:6px 0 0">اگر روتر «Port Range» خواست، هر دو عدد را <span class="mono">${esc(String(port))}</span> بگذار. اگر External Port و Internal Port جدا هستند، هر دو را یکی وارد کن.</p>
        </div>
      </div>
    </div>

    <div class="guide-step">
      <div class="guide-num">۴</div>
      <div>
        <div class="guide-step-title">IP کامپیوتر را برای این روتر ثابت نگه دار (پیشنهادی)</div>
        <div class="guide-step-body">تا بعد از ری‌استارت روتر یا کامپیوتر، IP عوض نشود و قانون از کار نیفتد: در بخش <strong>DHCP Reservation / Static DHCP / Address Reservation</strong> روتر، برای MAC ${mac ? `<span class="mono">${esc(mac)}</span>` : "این کامپیوتر"} آدرس <span class="mono">${esc(localIp)}</span> را رزرو کن. اگر این بخش را پیدا نکردی، در تنظیمات شبکهٔ کامپیوتر IP ثابت بده.</div>
      </div>
    </div>

    <div class="guide-step">
      <div class="guide-num">۵</div>
      <div>
        <div class="guide-step-title">پورت را تست کن</div>
        <div class="guide-step-body">${hostUp ? "میزبانی الان روشن است." : `الان میزبانی روشن نیست؛ اول از صفحهٔ «میزبانی» دکمهٔ «شروع میزبانی» را بزن تا فایروال این کامپیوتر هم UDP <span class="mono">${esc(String(port))}</span> را باز کند.`} بعد از ذخیره در روتر، از یک شبکهٔ دیگر (مثلاً اینترنت گوشی) با کد D2 به میزبان وصل شو یا از طرف مقابل بخواه وصل شود. اگر تونل وصل شد و در صفحهٔ «عیب‌یابی» هندشیک/دستگاه آنلاین دیده شد، پورت درست باز شده است.</div>
      </div>
    </div>

    <div class="guide-step">
      <div class="guide-num">۶</div>
      <div>
        <div class="guide-step-title">اگر باز هم وصل نشد، این‌ها را چک کن</div>
        <div class="guide-step-body">
          <ul class="guide-list">
            <li>پروتکل باید UDP باشد و پورت خارجی و داخلی هر دو <span class="mono">${esc(String(port))}</span>.</li>
            <li>IP داخلی باید <span class="mono">${esc(localIp)}</span> باشد، نه IP روتر؛ اگر IP کامپیوتر عوض شده، از همین راهنما دوباره مقادیر را کپی کن.</li>
            <li>فایروال خود کامپیوتر: دیرین هنگام شروع میزبانی UDP <span class="mono">${esc(String(port))}</span> را باز می‌کند؛ اگر فایروال دیگری داری، UDP <span class="mono">${esc(String(port))}</span> را اجازه بده.</li>
            <li><strong>CGNAT یا دو NAT:</strong> اگر در صفحهٔ Status روتر آدرس WAN با IP عمومی دیرین ${publicIp ? `(<span class="mono">${esc(publicIp)}</span>)` : ""} یکی نیست یا آدرس WAN خصوصی است (10.x، 192.168.x، 172.16–31.x یا 100.64–100.127)، این روتر به‌تنهایی کافی نیست؛ باید از ISP IP عمومی بگیری، مودم را Bridge کنی یا روی روتر دوم هم فوروارد کنی.</li>
            <li>اگر مودم و روتر جدا داری، قانون را روی هر دو بساز یا مودم را Bridge کن.</li>
            <li>بعد از Save، اگر روتر گزینهٔ Reboot/Apply دارد اعمالش کن.</li>
          </ul>
        </div>
      </div>
    </div>

    <div class="guide-note">دیرین برای بازکردن خودکار فقط UPnP/NAT-PMP را امتحان می‌کند و وارد پنل روتر نمی‌شود؛ رمز روتر در تنظیمات فقط روی همین دستگاه ذخیره می‌شود و این راهنما از آن استفاده‌ای نمی‌کند.</div>
    <div class="modal-actions">
      <button class="btn ghost small" data-action="router-guide">به‌روزرسانی اطلاعات</button>
      <button class="btn small" data-action="router-open">تلاش دوبارهٔ خودکار</button>
      <button class="btn primary" data-action="close-modal">فهمیدم</button>
    </div>
  `;
}

function openRouterGuideWith(res, opts = {}) {
  openModal(routerGuideHtml(res || {}, opts), "guide-modal");
}

async function openRouterGuide(opts = {}) {
  openModal(
    `<h2>راهنمای بازکردن دستی پورت روی روتر</h2><div class="muted" style="margin-top:8px">در حال شناسایی روتر و آماده‌سازی مقادیر راهنما…</div>`,
    "guide-modal"
  );
  try {
    const res = await invoke("router_guide", { address: opts.address || null, port: opts.port || null });
    openRouterGuideWith(res, opts);
  } catch (e) {
    closeModal();
    toast("خطا در راهنمای روتر: " + e, "bad", 5000);
  }
}

function readFileBase64(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error("خواندن فایل ناموفق بود"));
    reader.onload = () => {
      const result = String(reader.result || "");
      const idx = result.indexOf(",");
      resolve(idx >= 0 ? result.slice(idx + 1) : result);
    };
    reader.readAsDataURL(file);
  });
}

function handleMessengerEvent(event) {
  const ev = event && event.payload ? event.payload : event;
  if (!ev || !ev.type) return;
  switch (ev.type) {
    case "state": {
      state.messenger.running = !!ev.running;
      state.messenger.role = ev.role;
      state.messenger.self_public = ev.self_public;
      state.messenger.contacts = ev.contacts || [];
      renderSidebar();
      renderMessenger();
      break;
    }
    case "message": {
      const msg = ev.message;
      pushMessage(msg);
      if (!msg.mine && state.page !== "messenger") {
        state.unread += 1;
        updateUnreadBadge();
        if (state.dash && state.dash.settings.messenger_notify) {
          toast(`${msg.from_name || contactName(msg.from)}: ${msg.kind === "file" ? "فایل " + msg.text : msg.text}`, "info", 3500);
        }
      }
      break;
    }
    case "file_progress": {
      state.fileProgress[ev.id] = { id: ev.id, from: ev.from, name: ev.name, sent: ev.sent, total: ev.total };
      renderFileProgress();
      if (ev.total > 0 && ev.sent >= ev.total) {
        const id = ev.id;
        setTimeout(() => {
          delete state.fileProgress[id];
          renderFileProgress();
        }, 2500);
      }
      break;
    }
    case "file_received": {
      delete state.fileProgress[ev.id];
      renderFileProgress();
      toast(`فایل ${ev.name} از ${ev.from_name} دریافت شد و در ${ev.path} ذخیره شد`, "ok", 5000);
      break;
    }
    case "file_sent": {
      delete state.fileProgress[ev.id];
      renderFileProgress();
      const msg = (state.messenger.history || []).find((m) => m.id === ev.id);
      if (msg) {
        msg.file_sent = true;
        renderMessages();
      }
      break;
    }
    case "file_error": {
      delete state.fileProgress[ev.id];
      renderFileProgress();
      toast("خطای فایل: " + ev.error, "bad", 5000);
      break;
    }
    case "call_state": {
      handleCallState(ev);
      break;
    }
    case "screen_state": {
      handleScreenState(ev);
      break;
    }
    case "screen_frame": {
      state.screenFrame = { id: ev.id, jpeg: ev.jpeg };
      if (state.screenViewer && state.screenViewer.id === ev.id) {
        renderScreenBar();
      }
      break;
    }
    case "log": {
      console.log("dirin:", ev.line);
      break;
    }
  }
}

function handleCallState(ev) {
  const isOutgoing = state.outgoingCallId === ev.id;
  if (ev.state === "ringing") {
    if (isOutgoing) {
      state.call = { id: ev.id, state: "ringing", peer: ev.peer, peer_name: ev.peer_name, startedAt: 0 };
      renderCallBar();
    } else {
      state.incomingCall = { id: ev.id, peer: ev.peer, peer_name: ev.peer_name };
      state.call = { id: ev.id, state: "ringing", peer: ev.peer, peer_name: ev.peer_name, startedAt: 0 };
      renderCallBar();
      openModal(`
        <div class="ringing-avatar">☎</div>
        <h2>تماس صوتی ورودی</h2>
        <div class="muted">${esc(ev.peer_name || contactName(ev.peer))} با تو تماس گرفته است.</div>
        <div class="modal-actions">
          <button class="btn ghost danger" data-action="call-decline" data-id="${esc(ev.id)}">رد کردن</button>
          <button class="btn primary" data-action="call-accept" data-id="${esc(ev.id)}">پاسخ</button>
        </div>
      `);
    }
  } else if (ev.state === "active") {
    state.outgoingCallId = null;
    closeModal();
    state.call = {
      id: ev.id,
      state: "active",
      peer: ev.peer,
      peer_name: ev.peer_name,
      startedAt: Date.now(),
    };
    renderCallBar();
    toast("تماس صوتی برقرار شد", "ok", 2500);
  } else {
    if (state.call && state.call.id === ev.id) {
      state.call = null;
    }
    if (state.outgoingCallId === ev.id) state.outgoingCallId = null;
    if (state.incomingCall && state.incomingCall.id === ev.id) closeModal();
    renderCallBar();
    if (ev.state === "declined") toast("تماس رد شد" + (ev.detail ? ": " + ev.detail : ""), "warn");
    else if (ev.state === "error") toast("خطای تماس: " + (ev.detail || ""), "bad");
    else if (ev.detail && ev.detail !== "ended") toast("تماس پایان یافت: " + ev.detail, "info");
  }
}

function handleScreenState(ev) {
  const isOutgoing = state.outgoingScreenId === ev.id;
  if (ev.state === "ringing") {
    if (isOutgoing) {
      state.screenViewer = { id: ev.id, state: "ringing", peer: ev.peer, peer_name: ev.peer_name, outgoing: true };
      renderScreenBar();
    } else {
      state.incomingScreen = { id: ev.id, peer: ev.peer, peer_name: ev.peer_name };
      openModal(`
        <div class="ringing-avatar">▣</div>
        <h2>درخواست اشتراک صفحه</h2>
        <div class="muted">${esc(ev.peer_name || contactName(ev.peer))} می‌خواهد صفحه‌اش را با تو به اشتراک بگذارد.</div>
        <div class="modal-actions">
          <button class="btn ghost danger" data-action="screen-decline" data-id="${esc(ev.id)}">رد کردن</button>
          <button class="btn primary" data-action="screen-accept" data-id="${esc(ev.id)}">نمایش صفحه</button>
        </div>
      `);
    }
  } else if (ev.state === "active") {
    state.outgoingScreenId = null;
    closeModal();
    if (state.screenViewer && state.screenViewer.id === ev.id) {
      state.screenViewer.state = "active";
      state.screenViewer.outgoing = isOutgoing || state.screenViewer.outgoing;
    } else {
      state.screenViewer = {
        id: ev.id,
        state: "active",
        peer: ev.peer,
        peer_name: ev.peer_name,
        outgoing: isOutgoing,
      };
    }
    if (state.screenViewer.peer_name === undefined || !state.screenViewer.peer_name) {
      state.screenViewer.peer_name = ev.peer_name;
    }
    renderScreenBar();
  } else {
    if (state.screenViewer && state.screenViewer.id === ev.id) {
      state.screenViewer = null;
      state.screenFrame = null;
    }
    if (state.outgoingScreenId === ev.id) state.outgoingScreenId = null;
    if (state.incomingScreen && state.incomingScreen.id === ev.id) closeModal();
    renderScreenBar();
    if (ev.state === "declined") toast("اشتراک صفحه رد شد", "warn");
    else if (ev.state === "error") toast("خطای اشتراک صفحه: " + (ev.detail || ""), "bad");
    else if (ev.detail && ev.detail !== "stopped" && ev.detail !== "ended") toast("اشتراک صفحه پایان یافت: " + ev.detail, "info");
  }
}

async function onAction(action, el) {
  switch (action) {
    case "goto":
      setPage(el.dataset.page);
      break;
    case "backdrop-close":
      if (event && event.target === el) closeModal();
      break;
    case "close-modal":
      closeModal();
      break;
    case "copy":
      await copyText(el.dataset.copy || "");
      break;
    case "copy-el": {
      const target = document.getElementById(el.dataset.target);
      await copyText(target ? target.textContent || target.value || "" : "");
      break;
    }
    case "open-url":
      try {
        await invoke("open_url", { url: el.dataset.url });
      } catch (e) {
        toast(String(e), "bad");
      }
      break;
    case "host-start": {
      if (el.dataset.busy) return;
      el.dataset.busy = "1";
      const old = el.textContent;
      el.textContent = "در حال اعمال…";
      try {
        const res = await invoke("host_start");
        if (res && res.ok) toast("میزبانی فعال شد", "ok");
        else toast("تونل شروع نشد: " + ((res && res.error) || "خطای نامشخص"), "bad", 6000);
      } catch (e) {
        toast("خطا: " + e, "bad", 6000);
      } finally {
        delete el.dataset.busy;
        el.textContent = old;
        await refresh();
      }
      break;
    }
    case "host-stop": {
      if (!confirm("میزبانی متوقف شود؟")) return;
      try {
        const res = await invoke("host_stop");
        if (res && res.ok === false) toast("توقف با خطا مواجه شد: " + (res.error || ""), "bad");
        else toast("میزبانی متوقف شد", "ok");
      } catch (e) {
        toast("خطا: " + e, "bad");
      }
      await refresh();
      break;
    }
    case "peer-code": {
      try {
        const res = await invoke("peer_code", { peerId: el.dataset.id, endpoint: null });
        openModal(`
          <h2>کد اتصال ${esc(res.name)}</h2>
          <div class="muted small">این کد D2 را به ${esc(res.name)} بده. شامل کلیدهای اتصال آن دستگاه است.</div>
          <div class="code-box" id="modal-code">${esc(res.code)}</div>
          <div class="modal-actions">
            <button class="btn ghost" data-action="close-modal">بستن</button>
            <button class="btn primary" data-action="copy-el" data-target="modal-code">کپی کد D2</button>
          </div>
        `);
      } catch (e) {
        toast("خطا: " + e, "bad");
      }
      break;
    }
    case "peer-remove": {
      if (!confirm(`«${el.dataset.name || "این فرد"}» حذف شود؟`)) return;
      try {
        await invoke("peer_remove", { peerId: el.dataset.id });
        toast("حذف شد", "ok");
      } catch (e) {
        toast("خطا: " + e, "bad");
      }
      await refresh();
      break;
    }
    case "peer-toggle": {
      try {
        const enabled = el.dataset.enabled === "true";
        await invoke("peer_toggle", { peerId: el.dataset.id, enabled });
        toast(enabled ? "فعال شد" : "غیرفعال شد", "ok", 1800);
      } catch (e) {
        toast("خطا: " + e, "bad");
      }
      await refresh();
      break;
    }
    case "open-bundle": {
      try {
        const res = await invoke("open_client_bundle");
        toast("بسته در " + res.path + " ساخته شد", "ok", 4000);
      } catch (e) {
        toast("خطا: " + e, "bad");
      }
      break;
    }
    case "router-open": {
      if (el.dataset.busy) return;
      el.dataset.busy = "1";
      el.disabled = true;
      const old = el.textContent;
      el.textContent = "در حال بررسی روتر…";
      let outcome = "error";
      let guide = null;
      let reason = "";
      try {
        const res = await invoke("router_open_port", { port: null });
        if (res.ok) {
          outcome = "ok";
          toast("پورت " + res.port + " روی روتر باز شد (" + (res.method || "خودکار") + ")", "ok", 4500);
        } else {
          outcome = "failed";
          guide = res.guide || null;
          reason = routerReasonFa(res.reason);
          toast("بازکردن خودکار جواب نداد: " + reason, "warn", 4500);
        }
      } catch (e) {
        toast("خطا در بررسی روتر: " + e, "bad", 4500);
      } finally {
        delete el.dataset.busy;
        el.disabled = false;
        el.textContent = old;
        await refresh();
      }
      if (outcome === "ok") closeModal();
      else if (outcome === "failed" && guide) openRouterGuideWith(guide, { automaticFailed: true, reason });
      else openRouterGuide({ automaticFailed: true });
      break;
    }
    case "router-guide": {
      await openRouterGuide();
      break;
    }
    case "firewall-probe": {
      el.disabled = true;
      const old = el.textContent;
      el.textContent = "در حال بررسی…";
      try {
        const res = await invoke("probe_firewall");
        if (res.probe) toast("بررسی فایروال انجام شد", "ok");
        else toast("بررسی انجام نشد: " + (res.error || "نامشخص"), "warn", 5000);
      } catch (e) {
        toast("خطا: " + e, "bad");
      } finally {
        el.disabled = false;
        el.textContent = old;
        await refresh();
      }
      break;
    }
    case "diag-refresh": {
      el.disabled = true;
      try {
        const res = await invoke("diagnose");
        toast(t(res.headline) || "بررسی شد", "ok", 2500);
      } catch (e) {
        toast("خطا: " + e, "bad");
      } finally {
        el.disabled = false;
        await refresh();
      }
      break;
    }
    case "guest-leave": {
      if (!confirm("اتصال مهمان قطع شود؟")) return;
      try {
        await invoke("guest_leave");
        toast("اتصال قطع شد", "ok");
      } catch (e) {
        toast("خطا: " + e, "bad");
      }
      await refresh();
      break;
    }
    case "guest-reconnect": {
      try {
        el.disabled = true;
        await invoke("guest_join", { code: "" });
        toast("اتصال مجدد انجام شد", "ok");
      } catch (e) {
        toast("خطا: " + e, "bad");
      } finally {
        el.disabled = false;
      }
      await refresh();
      break;
    }
    case "settings-reset":
      state.settingsDirty = false;
      renderSettings(true);
      break;
    case "select-contact": {
      state.selectedTarget = el.dataset.public || "all";
      renderMessenger();
      break;
    }
    case "msg-start": {
      try {
        await invoke("messenger_start");
        state.messenger.error = "";
        toast("پیام‌رسان فعال شد", "ok");
      } catch (e) {
        state.messenger.error = String(e);
        toast("پیام‌رسان شروع نشد: " + e, "bad", 5000);
      }
      await refreshMessenger();
      renderMessenger();
      break;
    }
    case "msg-stop": {
      try {
        await invoke("messenger_stop");
        state.messenger.running = false;
        toast("پیام‌رسان متوقف شد", "ok");
      } catch (e) {
        toast("خطا: " + e, "bad");
      }
      await refreshMessenger();
      renderMessenger();
      break;
    }
    case "call-start": {
      const target = targetContact();
      if (!state.messenger.running) return toast("پیام‌رسان فعال نیست", "warn");
      if (!target) return toast("برای تماس، یک دستگاه را از ستون کنار انتخاب کن", "warn");
      try {
        const res = await invoke("messenger_start_call", { to: target.public });
        state.outgoingCallId = res.id;
        state.call = { id: res.id, state: "ringing", peer: target.public, peer_name: target.name, startedAt: 0 };
        renderCallBar();
      } catch (e) {
        toast("تماس شروع نشد: " + e, "bad");
      }
      break;
    }
    case "call-accept": {
      try {
        await invoke("messenger_call_accept", { id: el.dataset.id });
        closeModal();
      } catch (e) {
        toast("پاسخ به تماس ناموفق بود: " + e, "bad", 5000);
        closeModal();
      }
      break;
    }
    case "call-decline": {
      try {
        await invoke("messenger_call_decline", { id: el.dataset.id, reason: "declined" });
      } catch (_) {}
      closeModal();
      if (state.call && state.call.id === el.dataset.id) state.call = null;
      renderCallBar();
      break;
    }
    case "call-end": {
      try {
        await invoke("messenger_call_end", { id: el.dataset.id, reason: "ended" });
      } catch (_) {}
      if (state.call && state.call.id === el.dataset.id) state.call = null;
      renderCallBar();
      break;
    }
    case "screen-start": {
      const target = targetContact();
      if (!state.messenger.running) return toast("پیام‌رسان فعال نیست", "warn");
      if (!target) return toast("برای اشتراک صفحه، یک دستگاه را از ستون کنار انتخاب کن", "warn");
      try {
        const res = await invoke("messenger_start_screen", { to: target.public });
        state.outgoingScreenId = res.id;
        state.screenViewer = { id: res.id, state: "ringing", peer: target.public, peer_name: target.name, outgoing: true };
        renderScreenBar();
      } catch (e) {
        toast("اشتراک صفحه شروع نشد: " + e, "bad");
      }
      break;
    }
    case "screen-accept": {
      try {
        await invoke("messenger_screen_accept", { id: el.dataset.id });
        closeModal();
      } catch (e) {
        toast("پذیرش اشتراک صفحه ناموفق بود: " + e, "bad");
        closeModal();
      }
      break;
    }
    case "screen-decline": {
      try {
        await invoke("messenger_screen_stop", { id: el.dataset.id, reason: "declined" });
      } catch (_) {}
      closeModal();
      break;
    }
    case "screen-stop-active": {
      const active = state.screenViewer;
      if (active) {
        try {
          await invoke("messenger_screen_stop", { id: active.id, reason: "stopped" });
        } catch (_) {}
      }
      state.screenViewer = null;
      state.screenFrame = null;
      renderScreenBar();
      break;
    }
    case "open-received": {
      try {
        const res = await invoke("open_received_folder");
        toast("پوشه دریافتی‌ها: " + res.path, "ok", 3000);
      } catch (e) {
        toast("خطا: " + e, "bad");
      }
      break;
    }
  }
}

function bindEvents() {
  document.querySelectorAll(".nav-item").forEach((el) => {
    el.addEventListener("click", () => setPage(el.dataset.page));
  });
  document.getElementById("refresh-btn").addEventListener("click", async () => {
    await refresh();
    toast("به‌روزرسانی شد", "ok", 1600);
  });
  document.getElementById("theme-btn").addEventListener("click", () => {
    const current = document.documentElement.getAttribute("data-theme") === "light" ? "light" : "dark";
    const next = current === "light" ? "dark" : "light";
    localStorage.setItem("dirin-theme", next);
    applyTheme(next);
  });
  document.getElementById("attach-btn").addEventListener("click", () => document.getElementById("file-input").click());
  document.getElementById("file-input").addEventListener("change", async (e) => {
    const file = e.target.files && e.target.files[0];
    e.target.value = "";
    if (!file) return;
    if (!state.messenger.running) return toast("پیام‌رسان فعال نیست", "warn");
    if (file.size > 150 * 1024 * 1024) return toast("فایل بزرگ‌تر از ۱۵۰ مگابایت است", "bad");
    const target = state.selectedTarget === "all" ? null : state.selectedTarget;
    try {
      toast("در حال آماده‌سازی فایل…", "info", 1800);
      const dataBase64 = await readFileBase64(file);
      const res = await invoke("messenger_send_file", { name: file.name, dataBase64, to: target });
      state.fileProgress[res.id] = { id: res.id, from: state.messenger.self_public, name: file.name, sent: 0, total: file.size };
      renderFileProgress();
    } catch (err) {
      toast("ارسال فایل ناموفق بود: " + err, "bad", 5000);
    }
  });
  document.getElementById("chat-input").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      document.getElementById("chat-form").requestSubmit();
    }
  });
  document.getElementById("target-select").addEventListener("change", (e) => {
    state.selectedTarget = e.target.value || "all";
    renderMessenger();
  });
  document.getElementById("settings-form").addEventListener("input", () => {
    state.settingsDirty = true;
  });
  document.getElementById("settings-form").addEventListener("change", () => {
    state.settingsDirty = true;
  });
  document.addEventListener("click", (e) => {
    const el = e.target.closest("[data-action]");
    if (!el) return;
    const action = el.dataset.action;
    if (action === "backdrop-close") {
      if (e.target === el) closeModal();
      return;
    }
    e.preventDefault();
    onAction(action, el).catch((err) => toast(String(err), "bad"));
  });
  document.addEventListener("submit", async (e) => {
    const form = e.target;
    if (!form || !form.id) return;
    e.preventDefault();
    if (form.id === "peer-add-form") {
      const name = document.getElementById("peer-name").value.trim();
      const ip = document.getElementById("peer-ip").value.trim();
      if (!name) return toast("نام را وارد کن", "warn");
      try {
        const res = await invoke("peer_add", { name, ip: ip || null });
        toast(`${res.name} با آدرس ${res.ip} اضافه شد`, "ok");
        await refresh();
      } catch (err) {
        toast("خطا: " + err, "bad");
      }
      return;
    }
    if (form.id === "guest-join-form") {
      const code = document.getElementById("join-code").value.trim();
      const btn = form.querySelector('button[type="submit"]');
      if (btn) btn.disabled = true;
      try {
        await invoke("guest_join", { code });
        toast("اتصال مهمان برقرار شد", "ok");
        document.getElementById("join-code").value = "";
      } catch (err) {
        toast("اتصال ناموفق: " + err, "bad", 6000);
      } finally {
        if (btn) btn.disabled = false;
      }
      await refresh();
      return;
    }
    if (form.id === "guest-change-form") {
      const code = document.getElementById("guest-change-code").value.trim();
      try {
        await invoke("guest_change_address", { code });
        toast("آدرس میزبان تغییر کرد و اتصال دوباره برقرار شد", "ok");
        document.getElementById("guest-change-code").value = "";
      } catch (err) {
        toast("تغییر آدرس ناموفق: " + err, "bad", 5000);
      }
      await refresh();
      return;
    }
    if (form.id === "chat-form") {
      const input = document.getElementById("chat-input");
      const text = input.value.trim();
      if (!text) return;
      if (!state.messenger.running) {
        toast("پیام‌رسان فعال نیست", "warn");
        return;
      }
      input.value = "";
      try {
        const res = await invoke("messenger_send", { text });
        pushMessage(res.message);
      } catch (err) {
        input.value = text;
        toast("ارسال نشد: " + err, "bad");
      }
      return;
    }
    if (form.id === "settings-form") {
      const payload = collectSettings();
      try {
        const res = await invoke("save_settings", { settings: payload });
        state.settingsDirty = false;
        if (res && res.settings) {
          state.dash.settings = res.settings;
        }
        toast("تنظیمات ذخیره شد", "ok");
        applyTheme(res && res.settings ? res.settings.theme : payload.theme);
        await refresh();
        await maybeStartMessenger(true);
      } catch (err) {
        toast("ذخیره ناموفق: " + err, "bad", 5000);
      }
      return;
    }
  });
  document.addEventListener("change", async (e) => {
    if (e.target && e.target.id === "join-file") {
      const file = e.target.files && e.target.files[0];
      if (!file) return;
      try {
        const text = await file.text();
        document.getElementById("join-code").value = text.trim();
        toast("فایل خوانده شد؛ دکمه‌ی اتصال را بزن", "ok", 2500);
      } catch (err) {
        toast("خواندن فایل ناموفق بود", "bad");
      }
      e.target.value = "";
    }
  });
}

async function boot() {
  bindEvents();
  setInterval(() => {
    if (state.call && state.call.state === "active") updateCallTimer();
  }, 1000);
  try {
    state.info = await invoke("app_info");
  } catch (e) {
    console.error(e);
  }
  try {
    await listen("messenger-event", handleMessengerEvent);
  } catch (e) {
    console.error("listen failed", e);
  }
  await refresh();
}

boot();
