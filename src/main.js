const notch = document.getElementById("notch");
const clockEl = document.getElementById("clock");
const dateEl = document.getElementById("date");
const launchForm = document.getElementById("launch-form");
const launchLabelInput = document.getElementById("launch-label");
const launchTargetInput = document.getElementById("launch-target");
const customLaunchListEl = document.getElementById("custom-launch-list");
const reminderForm = document.getElementById("reminder-form");
const noteInput = document.getElementById("quick-note");
const icsForm = document.getElementById("ics-form");
const icsColorInput = document.getElementById("ics-color");
const icsNameInput = document.getElementById("ics-name");
const icsInput = document.getElementById("ics-url");
const syncAllBtn = document.getElementById("btn-sync-all");
const calendarListEl = document.getElementById("calendar-list");
const reminderListEl = document.getElementById("reminder-list");
const nextCountdownEl = document.getElementById("next-countdown");
const alertBox = document.getElementById("reminder-alert");
const alertText = document.getElementById("alert-text");
const snooze5Btn = document.getElementById("btn-snooze-5");
const snooze15Btn = document.getElementById("btn-snooze-15");
const doneAlertBtn = document.getElementById("btn-done-alert");
const clipboardListEl = document.getElementById("clipboard-list");
const clearClipBtn = document.getElementById("btn-clear-clip");
const refreshSysBtn = document.getElementById("btn-refresh-sys");
const sysNetEl = document.getElementById("sys-net");
const sysIpEl = document.getElementById("sys-ip");
const sysBatEl = document.getElementById("sys-bat");
const sysDiskEl = document.getElementById("sys-disk");
const pinBtn = document.getElementById("btn-pin");
const playBtn = document.getElementById("btn-play");
const prevBtn = document.getElementById("btn-prev");
const nextBtn = document.getElementById("btn-next");
const trackTitle = document.getElementById("track-title");
const trackArtist = document.getElementById("track-artist");
const sourceBadge = document.querySelector(".source-badge");
const artwork = document.getElementById("artwork");

const tauriGlobal = window.__TAURI__;
const invoke = tauriGlobal?.core?.invoke;
const listen = tauriGlobal?.event?.listen;

const STORAGE_KEY = "notch_reminders_v1";
const CALENDARS_KEY = "notch_icloud_calendars_v1";
const LEGACY_ICS_URL_KEY = "notch_icloud_ics_url_v1";
const DISMISSED_ICS_KEY = "notch_dismissed_ics_v1";
const CLIPBOARD_KEY = "notch_clipboard_v1";
const LAUNCH_KEY = "notch_quick_launches_v1";

const CAL_COLORS = ["#60a5fa", "#34d399", "#f472b6", "#fbbf24", "#a78bfa", "#fb7185"];

let pinned = false;
let hoverInsideNotch = false;
let hoverInTaskbar = false;
let closeTimer = null;
let taskbarTimer = null;
let isPlaying = false;
let activeAlertId = null;
let copiedFlashId = null;
let lastHeight = 0;

let reminders = loadReminders();
let calendars = loadCalendars();
let calendarEvents = [];
let dismissedIcsIds = loadDismissedIcs();
let clipboardHistory = loadClipboardHistory();
let customLaunches = loadCustomLaunches();

async function openTarget(target) {
  if (!invoke || !target) return;
  try {
    await invoke("open_target", { target });
  } catch (err) {
    console.warn("Launch failed:", err);
  }
}

document.querySelectorAll(".launch-btn").forEach((btn) => {
  btn.addEventListener("click", () => {
    openTarget(btn.dataset.target || "");
  });
});

function loadCustomLaunches() {
  try {
    const raw = localStorage.getItem(LAUNCH_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed : [];
  } catch (_) {
    return [];
  }
}

function saveCustomLaunches() {
  localStorage.setItem(LAUNCH_KEY, JSON.stringify(customLaunches));
}

function renderCustomLaunches() {
  customLaunchListEl.innerHTML = "";
  for (const item of customLaunches) {
    const chip = document.createElement("div");
    chip.className = "launch-chip";

    const openBtn = document.createElement("button");
    openBtn.type = "button";
    openBtn.textContent = item.label;
    openBtn.title = item.target;
    openBtn.addEventListener("click", () => openTarget(item.target));

    const delBtn = document.createElement("button");
    delBtn.type = "button";
    delBtn.className = "launch-del";
    delBtn.textContent = "×";
    delBtn.title = "Șterge shortcut";
    delBtn.addEventListener("click", () => {
      customLaunches = customLaunches.filter((x) => x.id !== item.id);
      saveCustomLaunches();
      renderCustomLaunches();
      requestAnimationFrame(syncWindowHeight);
    });

    chip.append(openBtn, delBtn);
    customLaunchListEl.appendChild(chip);
  }
  requestAnimationFrame(syncWindowHeight);
}

launchForm.addEventListener("submit", (e) => {
  e.preventDefault();
  const target = launchTargetInput.value.trim();
  if (!target) return;
  const label = launchLabelInput.value.trim() || target.replace(/^https?:\/\//i, "").slice(0, 14);
  customLaunches.push({
    id: `launch-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    label,
    target,
  });
  saveCustomLaunches();
  launchLabelInput.value = "";
  launchTargetInput.value = "";
  renderCustomLaunches();
});

function loadReminders() {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed : [];
  } catch (_) {
    return [];
  }
}

function saveReminders() {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(reminders));
}

function loadCalendars() {
  try {
    const raw = localStorage.getItem(CALENDARS_KEY);
    const parsed = raw ? JSON.parse(raw) : null;
    if (Array.isArray(parsed)) return parsed;

    const legacyUrl = (localStorage.getItem(LEGACY_ICS_URL_KEY) || "").trim();
    if (legacyUrl) {
      return [
        {
          id: "cal-default",
          name: "iCloud",
          url: legacyUrl,
          color: CAL_COLORS[0],
          enabled: true,
        },
      ];
    }
    return [];
  } catch (_) {
    return [];
  }
}

function saveCalendars() {
  localStorage.setItem(CALENDARS_KEY, JSON.stringify(calendars));
}

function loadDismissedIcs() {
  try {
    const raw = localStorage.getItem(DISMISSED_ICS_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return new Set(Array.isArray(parsed) ? parsed : []);
  } catch (_) {
    return new Set();
  }
}

function saveDismissedIcs() {
  localStorage.setItem(DISMISSED_ICS_KEY, JSON.stringify([...dismissedIcsIds]));
}

function loadClipboardHistory() {
  try {
    const raw = localStorage.getItem(CLIPBOARD_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed : [];
  } catch (_) {
    return [];
  }
}

function saveClipboardHistory() {
  localStorage.setItem(CLIPBOARD_KEY, JSON.stringify(clipboardHistory.slice(0, 6)));
}

function pushClipboardItem(text) {
  const clean = String(text || "").trim();
  if (!clean) return;
  clipboardHistory = [
    { id: `${Date.now()}`, text: clean },
    ...clipboardHistory.filter((item) => item.text !== clean),
  ].slice(0, 6);
  saveClipboardHistory();
  renderClipboard();
}

function renderClipboard() {
  clipboardListEl.innerHTML = "";
  for (const item of clipboardHistory) {
    const li = document.createElement("li");
    li.className = "clip-item";
    li.title = "Click pentru a copia din nou";

    const textSpan = document.createElement("span");
    textSpan.className = "clip-text";
    textSpan.textContent = item.text;

    const badge = document.createElement("span");
    badge.className = "clip-badge";
    badge.textContent = copiedFlashId === item.id ? "Copied" : "Copy";

    li.append(textSpan, badge);
    li.addEventListener("click", async () => {
      try {
        if (invoke) {
          await invoke("set_clipboard_text", { text: item.text });
        } else if (navigator.clipboard?.writeText) {
          await navigator.clipboard.writeText(item.text);
        }
        copiedFlashId = item.id;
        renderClipboard();
        setTimeout(() => {
          if (copiedFlashId === item.id) {
            copiedFlashId = null;
            renderClipboard();
          }
        }, 900);
      } catch (_) {}
    });

    clipboardListEl.appendChild(li);
  }
  requestAnimationFrame(syncWindowHeight);
}

clearClipBtn.addEventListener("click", () => {
  clipboardHistory = [];
  saveClipboardHistory();
  renderClipboard();
});

async function refreshSystemGlance() {
  if (!invoke) return;
  try {
    const info = await invoke("get_system_glance");
    sysNetEl.textContent = info.online ? "Online" : "Offline";
    sysIpEl.textContent = info.localIp || "--";
    if (typeof info.batteryPct === "number") {
      sysBatEl.textContent = `${info.batteryPct}%${info.charging ? " ⚡" : ""}`;
    } else {
      sysBatEl.textContent = info.charging ? "AC Power" : "N/A";
    }
    if (typeof info.diskFreeGb === "number" && typeof info.diskTotalGb === "number") {
      sysDiskEl.textContent = `${info.diskFreeGb} / ${info.diskTotalGb} GB`;
    } else {
      sysDiskEl.textContent = "--";
    }
  } catch (_) {}
}

refreshSysBtn.addEventListener("click", refreshSystemGlance);

function parseIcsDate(raw) {
  if (!raw) return null;
  const clean = raw.trim();

  const dateOnly = clean.match(/^(\d{4})(\d{2})(\d{2})$/);
  if (dateOnly) {
    return new Date(
      Number(dateOnly[1]),
      Number(dateOnly[2]) - 1,
      Number(dateOnly[3]),
      0,
      0,
      0
    ).getTime();
  }

  const dt = clean.match(/^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})(Z)?$/);
  if (dt) {
    const [, y, m, d, hh, mm, ss, z] = dt;
    if (z) {
      return Date.UTC(Number(y), Number(m) - 1, Number(d), Number(hh), Number(mm), Number(ss));
    }
    return new Date(Number(y), Number(m) - 1, Number(d), Number(hh), Number(mm), Number(ss)).getTime();
  }

  return null;
}

function parseIcsForCalendar(icsText, cal) {
  const unfolded = icsText.replace(/\r?\n[ \t]/g, "");
  const blocks = unfolded.split("BEGIN:VEVENT").slice(1);

  const now = Date.now();
  const endOfTomorrow = new Date();
  endOfTomorrow.setDate(endOfTomorrow.getDate() + 1);
  endOfTomorrow.setHours(23, 59, 59, 999);

  const items = [];
  for (const block of blocks) {
    const summaryMatch = block.match(/SUMMARY[^:]*:([^\r\n]+)/);
    const dtStartMatch = block.match(/DTSTART[^:]*:([^\r\n]+)/);
    const uidMatch = block.match(/UID[^:]*:([^\r\n]+)/);

    const dueAt = parseIcsDate(dtStartMatch?.[1]);
    if (!dueAt) continue;
    if (dueAt < now - 3600000 || dueAt > endOfTomorrow.getTime()) continue;

    const uid = uidMatch?.[1]?.trim() || `${dueAt}-${items.length}`;
    const id = `ics-${cal.id}-${uid}`;
    if (dismissedIcsIds.has(id)) continue;

    items.push({
      id,
      title: (summaryMatch?.[1] || "Eveniment iCloud").trim(),
      dueAt,
      fired: true,
      source: "icloud",
      calendarId: cal.id,
      calendarName: cal.name,
      calendarColor: cal.color,
    });
  }

  return items;
}

function renderCalendars() {
  calendarListEl.innerHTML = "";
  for (const cal of calendars) {
    const chip = document.createElement("div");
    chip.className = `cal-chip${cal.enabled ? "" : " disabled"}`;

    const colorInput = document.createElement("input");
    colorInput.type = "color";
    colorInput.className = "cal-dot-input";
    colorInput.value = cal.color || CAL_COLORS[0];
    colorInput.addEventListener("input", () => {
      cal.color = colorInput.value;
      dot.style.background = cal.color;
      for (const ev of calendarEvents) {
        if (ev.calendarId === cal.id) {
          ev.calendarColor = cal.color;
        }
      }
      saveCalendars();
      renderReminders();
    });

    const dot = document.createElement("span");
    dot.className = "cal-dot";
    dot.style.background = cal.color || CAL_COLORS[0];
    dot.title = "Schimbă culoarea calendarului";
    dot.addEventListener("click", () => colorInput.click());

    const toggleBtn = document.createElement("button");
    toggleBtn.type = "button";
    toggleBtn.className = "cal-toggle";
    toggleBtn.textContent = cal.name;
    toggleBtn.title = "Activează / dezactivează calendarul";
    toggleBtn.addEventListener("click", () => {
      cal.enabled = !cal.enabled;
      saveCalendars();
      renderCalendars();
      syncAppleCalendars();
    });

    const removeBtn = document.createElement("button");
    removeBtn.type = "button";
    removeBtn.className = "cal-remove";
    removeBtn.textContent = "×";
    removeBtn.title = "Șterge calendarul";
    removeBtn.addEventListener("click", () => {
      calendars = calendars.filter((c) => c.id !== cal.id);
      calendarEvents = calendarEvents.filter((e) => e.calendarId !== cal.id);
      saveCalendars();
      renderCalendars();
      renderReminders();
    });

    chip.append(colorInput, dot, toggleBtn, removeBtn);
    calendarListEl.appendChild(chip);
  }
}

async function syncAppleCalendars() {
  const enabledCalendars = calendars.filter((c) => c.enabled && c.url);
  if (!enabledCalendars.length) {
    calendarEvents = [];
    renderReminders();
    return;
  }

  if (!invoke) {
    console.warn("Tauri invoke unavailable for iCloud sync");
    return;
  }

  const results = await Promise.allSettled(
    enabledCalendars.map(async (cal) => {
      const text = await invoke("fetch_ics", { url: cal.url });
      return parseIcsForCalendar(text, cal);
    })
  );

  const merged = [];
  results.forEach((res, idx) => {
    const cal = enabledCalendars[idx];
    if (res.status === "fulfilled") {
      merged.push(...res.value);
    } else {
      console.warn(`iCloud sync failed for ${cal.name}:`, res.reason);
      const previous = calendarEvents.filter((e) => e.calendarId === cal.id);
      merged.push(...previous);
    }
  });

  calendarEvents = merged;
  renderReminders();
}

async function syncWindowHeight() {
  if (!invoke || !notch) return;
  const needed = Math.ceil(notch.scrollHeight) + 6;
  if (Math.abs(needed - lastHeight) < 2) return;
  lastHeight = needed;
  try {
    await invoke("resize_notch", { height: needed });
  } catch (_) {}
}

function parseReminderInput(text) {
  const trimmed = text.trim();
  if (!trimmed) return null;

  const now = new Date();
  let dayOffset = 0;
  let working = trimmed;

  if (/\bpoimaine\b/i.test(working)) {
    dayOffset = 2;
    working = working.replace(/\bpoimaine\b/i, "").trim();
  } else if (/\bmaine\b|\bmâine\b/i.test(working)) {
    dayOffset = 1;
    working = working.replace(/\bmaine\b|\bmâine\b/i, "").trim();
  }

  const timeMatch = working.match(/\b([01]?\d|2[0-3]):([0-5]\d)\b/);
  let dueAt = null;

  if (timeMatch) {
    const hours = Number(timeMatch[1]);
    const minutes = Number(timeMatch[2]);
    const target = new Date(now);
    target.setDate(target.getDate() + dayOffset);
    target.setHours(hours, minutes, 0, 0);

    if (dayOffset === 0 && target.getTime() <= now.getTime()) {
      target.setDate(target.getDate() + 1);
    }
    dueAt = target.getTime();
    working = working.replace(timeMatch[0], "").trim();
  }

  return {
    id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    title: working || trimmed,
    dueAt,
    fired: false,
    source: "local",
  };
}

function formatDue(dueAt) {
  if (!dueAt) return "fără oră";
  const d = new Date(dueAt);
  const time = d.toLocaleTimeString("ro-RO", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
  const today = new Date();
  const sameDay =
    d.getFullYear() === today.getFullYear() &&
    d.getMonth() === today.getMonth() &&
    d.getDate() === today.getDate();
  if (sameDay) return time;
  return `${d.toLocaleDateString("ro-RO", { day: "2-digit", month: "2-digit" })} ${time}`;
}

function formatCountdown(ms) {
  const mins = Math.round(ms / 60000);
  if (mins <= 0) return "acum";
  if (mins < 60) return `în ${mins}m`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return m ? `în ${h}h ${m}m` : `în ${h}h`;
}

function playBeep() {
  try {
    const ctx = new (window.AudioContext || window.webkitAudioContext)();
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    osc.frequency.value = 880;
    gain.gain.value = 0.06;
    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start();
    setTimeout(() => {
      osc.stop();
      ctx.close();
    }, 220);
  } catch (_) {}
}

function renderReminders() {
  const activeCalIds = new Set(calendars.filter((c) => c.enabled).map((c) => c.id));
  const visibleCalEvents = calendarEvents.filter((e) => activeCalIds.has(e.calendarId));

  const combined = [...reminders, ...visibleCalEvents];
  const sorted = combined.sort((a, b) => {
    if (a.dueAt && b.dueAt) return a.dueAt - b.dueAt;
    if (a.dueAt) return -1;
    if (b.dueAt) return 1;
    return 0;
  });

  const now = Date.now();
  const upcoming = sorted.find((r) => r.dueAt && r.dueAt >= now - 60000);
  nextCountdownEl.textContent = upcoming
    ? `${upcoming.title} · ${formatCountdown(upcoming.dueAt - now)}`
    : `${sorted.length} active`;

  const alertItem = reminders.find((r) => r.id === activeAlertId);
  if (alertItem) {
    alertText.textContent = `Reminder: ${alertItem.title}`;
    alertBox.classList.remove("hidden");
  } else {
    alertBox.classList.add("hidden");
  }

  reminderListEl.innerHTML = "";
  for (const item of sorted) {
    const li = document.createElement("li");
    li.className = `reminder-item${item.dueAt && item.dueAt <= now ? " due" : ""}`;

    const main = document.createElement("div");
    main.className = "reminder-main";

    const timeSpan = document.createElement("span");
    timeSpan.className = "reminder-time";
    timeSpan.textContent = formatDue(item.dueAt);

    const titleSpan = document.createElement("span");
    titleSpan.className = "reminder-title";
    titleSpan.textContent = item.title;

    main.append(timeSpan, titleSpan);

    if (item.source === "icloud") {
      const cal = calendars.find((c) => c.id === item.calendarId);
      const calColor = cal?.color || item.calendarColor;
      const tag = document.createElement("span");
      tag.className = "reminder-tag";
      tag.textContent = cal?.name || item.calendarName || "iCloud";
      if (calColor) {
        tag.style.borderColor = calColor;
        tag.style.color = calColor;
      }
      main.appendChild(tag);
    }

    const delBtn = document.createElement("button");
    delBtn.type = "button";
    delBtn.className = "reminder-del";
    delBtn.textContent = "✓";
    delBtn.title = "Marchează rezolvat";
    delBtn.addEventListener("click", () => {
      if (item.source === "icloud") {
        dismissedIcsIds.add(item.id);
        saveDismissedIcs();
        calendarEvents = calendarEvents.filter((e) => e.id !== item.id);
      } else {
        reminders = reminders.filter((r) => r.id !== item.id);
        if (activeAlertId === item.id) activeAlertId = null;
        saveReminders();
      }
      renderReminders();
    });

    li.append(main, delBtn);
    reminderListEl.appendChild(li);
  }

  requestAnimationFrame(syncWindowHeight);
}

function checkDueReminders() {
  const now = Date.now();
  let changed = false;

  for (const item of reminders) {
    if (item.dueAt && !item.fired && now >= item.dueAt) {
      item.fired = true;
      activeAlertId = item.id;
      changed = true;
      playBeep();
      openForAlert();
    }
  }

  if (changed) saveReminders();
  renderReminders();
}

function snoozeActive(minutes) {
  const item = reminders.find((r) => r.id === activeAlertId);
  if (!item) return;
  item.dueAt = Date.now() + minutes * 60000;
  item.fired = false;
  activeAlertId = null;
  saveReminders();
  renderReminders();
  syncState();
}

snooze5Btn.addEventListener("click", () => snoozeActive(5));
snooze15Btn.addEventListener("click", () => snoozeActive(15));
doneAlertBtn.addEventListener("click", () => {
  if (!activeAlertId) return;
  reminders = reminders.filter((r) => r.id !== activeAlertId);
  activeAlertId = null;
  saveReminders();
  renderReminders();
  syncState();
});

reminderForm.addEventListener("submit", (e) => {
  e.preventDefault();
  const parsed = parseReminderInput(noteInput.value);
  if (!parsed) return;
  reminders.push(parsed);
  saveReminders();
  noteInput.value = "";
  renderReminders();
});

icsForm.addEventListener("submit", (e) => {
  e.preventDefault();
  const url = icsInput.value.trim();
  if (!url) return;
  const name = icsNameInput.value.trim() || `Cal ${calendars.length + 1}`;
  const color = icsColorInput?.value || CAL_COLORS[calendars.length % CAL_COLORS.length];

  calendars.push({
    id: `cal-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    name,
    url,
    color,
    enabled: true,
  });

  saveCalendars();
  icsNameInput.value = "";
  icsInput.value = "";
  renderCalendars();
  syncAppleCalendars();
});

syncAllBtn.addEventListener("click", () => {
  syncAppleCalendars();
});

async function setClickThrough(ignore) {
  if (!invoke) return;
  try {
    await invoke("set_click_through", { ignore });
  } catch (_) {}
}

async function openForAlert() {
  await setClickThrough(false);
  notch.classList.add("open");
}

async function syncState() {
  const shouldOpen =
    pinned ||
    hoverInsideNotch ||
    hoverInTaskbar ||
    Boolean(activeAlertId);

  clearTimeout(closeTimer);

  if (shouldOpen) {
    await setClickThrough(false);
    notch.classList.add("open");
    syncWindowHeight();
    refreshSystemGlance();
  } else {
    closeTimer = setTimeout(async () => {
      if (pinned || hoverInsideNotch || hoverInTaskbar || Boolean(activeAlertId)) {
        return;
      }
      if (
        document.activeElement === noteInput ||
        document.activeElement === icsInput ||
        document.activeElement === icsNameInput ||
        document.activeElement === icsColorInput ||
        document.activeElement === launchLabelInput ||
        document.activeElement === launchTargetInput
      ) {
        document.activeElement.blur();
      }
      notch.classList.remove("open");
      await setClickThrough(true);
    }, 220);
  }
}

notch.addEventListener("mouseenter", () => {
  hoverInsideNotch = true;
  syncState();
});

notch.addEventListener("mouseleave", () => {
  hoverInsideNotch = false;
  syncState();
});

window.addEventListener("blur", () => {
  hoverInsideNotch = false;
  syncState();
});

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    pinned = false;
    activeAlertId = null;
    hoverInsideNotch = false;
    hoverInTaskbar = false;
    pinBtn.textContent = "Pin: Off";
    noteInput.blur();
    icsInput.blur();
    icsNameInput.blur();
    icsColorInput?.blur();
    launchLabelInput.blur();
    launchTargetInput.blur();
    syncState();
  }
});

pinBtn.addEventListener("click", () => {
  pinned = !pinned;
  pinBtn.textContent = pinned ? "Pin: On" : "Pin: Off";
  syncState();
});

if (listen) {
  listen("taskbar-hover", (event) => {
    const inside = Boolean(event.payload);
    clearTimeout(taskbarTimer);
    if (inside) {
      hoverInTaskbar = true;
      syncState();
    } else {
      taskbarTimer = setTimeout(() => {
        hoverInTaskbar = false;
        syncState();
      }, 260);
    }
  });

  listen("clipboard-update", (event) => {
    pushClipboardItem(event.payload);
  });

  listen("media-update", (event) => {
    const { title, artist, source, isPlaying: playing, thumbnail } = event.payload || {};
    isPlaying = Boolean(playing);
    trackTitle.textContent = title || "Nothing playing";
    trackArtist.textContent = artist || "";
    if (sourceBadge) sourceBadge.textContent = source || "Media";
    playBtn.textContent = isPlaying ? "❚❚" : "▶";

    if (artwork) {
      if (thumbnail) {
        artwork.style.backgroundImage = `url("${thumbnail}")`;
        artwork.style.backgroundSize = "cover";
        artwork.style.backgroundPosition = "center";
        artwork.textContent = "";
      } else {
        artwork.style.backgroundImage = "";
        artwork.style.backgroundSize = "";
        artwork.style.backgroundPosition = "";
        artwork.textContent = "♪";
      }
    }
  });
}

function updateClock() {
  const now = new Date();
  clockEl.textContent = now.toLocaleTimeString("ro-RO", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
  dateEl.textContent = now.toLocaleDateString("ro-RO", {
    weekday: "short",
    month: "short",
    day: "numeric",
  });
}
updateClock();
renderCustomLaunches();
renderCalendars();
renderReminders();
renderClipboard();
refreshSystemGlance();
checkDueReminders();
syncAppleCalendars();
setInterval(updateClock, 1000);
setInterval(checkDueReminders, 5000);
setInterval(refreshSystemGlance, 30000);
setInterval(syncAppleCalendars, 15 * 60 * 1000);

async function sendMediaAction(action) {
  if (!invoke) return;
  try {
    await invoke("media_action", { action });
  } catch (_) {}
}

playBtn.addEventListener("click", () => sendMediaAction("play_pause"));
prevBtn.addEventListener("click", () => sendMediaAction("prev"));
nextBtn.addEventListener("click", () => sendMediaAction("next"));