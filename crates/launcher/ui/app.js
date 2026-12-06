const { invoke } = window.__TAURI__.core;
const dialog = window.__TAURI__.dialog;
const { getCurrentWebview } = window.__TAURI__.webview;

const $ = (id) => document.getElementById(id);

let view = null;
/** Nombre de textures par chemin de mod : nombre, erreur `{ code, … }` ou "loading". */
const textureCounts = new Map();
/** Recherche automatique du jeu : "searching", "not-found" ou null. */
let searchState = null;

const DLL_STATUS = {
  installed: { cls: "ok", key: "dllInstalled" },
  missing: { cls: "warn", key: "dllMissing" },
  outdated: { cls: "warn", key: "dllOutdated" },
  foreign: { cls: "warn", key: "dllForeign" },
};

const MOD_EXTENSIONS = [".tpf", ".zip"];
/** Nom enregistré du profil créé automatiquement ; affiché traduit. */
const DEFAULT_PROFILE_NAME = "Default";

// ---------------------------------------------------------------------------

async function call(command, args) {
  try {
    const result = await invoke(command, args);
    if (result && typeof result === "object" && "mods" in result) render(result);
    return result;
  } catch (error) {
    toast(errorText(error), true);
    return undefined;
  }
}

let toastTimer;
function toast(message, isError = false) {
  const el = $("toast");
  el.textContent = message;
  el.classList.toggle("error", isError);
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (el.hidden = true), isError ? 7000 : 3500);
}

function formatSize(bytes) {
  if (bytes == null) return t("fileMissing");
  if (bytes >= 1024 * 1024) {
    const size = (bytes / 1024 / 1024).toLocaleString(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
    return `${size} ${t("megabytes")}`;
  }
  return `${Math.max(1, Math.round(bytes / 1024)).toLocaleString(lang)} ${t("kilobytes")}`;
}

function profileLabel(name) {
  return name === DEFAULT_PROFILE_NAME ? t("defaultProfile") : name;
}

/** Un nom tapé égal au nom traduit du profil par défaut, dans une langue quelconque, le désigne. */
function storedProfileName(typed) {
  const lower = typed.trim().toLowerCase();
  const isDefault = LANGUAGES.some((l) => STRINGS[l].defaultProfile.toLowerCase() === lower);
  return isDefault ? DEFAULT_PROFILE_NAME : typed;
}

// ---------------------------------------------------------------------------

/** Textes fixes de la page, dans la langue courante. */
function applyLanguage() {
  document.documentElement.lang = lang;
  for (const el of document.querySelectorAll("[data-i18n]")) el.textContent = t(el.dataset.i18n);
  for (const el of document.querySelectorAll("[data-i18n-label]")) el.setAttribute("aria-label", t(el.dataset.i18nLabel));
  $("language").value = lang;
  if (view) render(view);
}

function render(next) {
  view = next;
  for (const warning of next.warnings) toast(errorText(warning), true);
  next.warnings = [];

  const hasGame = Boolean(next.game_dir);
  $("setup").hidden = hasGame;
  $("main").hidden = !hasGame;
  $("footer").hidden = !hasGame;
  $("status").hidden = !hasGame;
  $("setup-searching").hidden = searchState !== "searching";
  $("setup-not-found").hidden = searchState !== "not-found";
  if (!hasGame) return;

  $("game-dir").textContent = next.game_dir;
  $("game-dir").title = next.game_dir;

  const status = DLL_STATUS[next.dll];
  $("status").className = `status ${status.cls}`;
  $("status-text").textContent = t(status.key);

  const toggle = $("toggle-dll");
  const installed = next.dll === "installed" || next.dll === "outdated";
  toggle.textContent = t(installed ? "disableMods" : "enableMods");
  const hint =
    next.dll === "foreign" ? "hintForeign"
    : !installed ? "hintMissing"
    : next.chained ? "hintChained"
    : "hintInstalled";
  $("footer-hint").textContent = t(hint);

  renderProfiles();
  renderMods();
}

function renderProfiles() {
  const list = $("profile-list");
  list.replaceChildren(
    ...view.profiles.map((name, index) => {
      const button = document.createElement("button");
      button.className = "profile";
      button.textContent = profileLabel(name);
      button.title = profileLabel(name);
      button.setAttribute("aria-pressed", String(index === view.active_profile));
      button.onclick = () => index !== view.active_profile && call("select_profile", { index });
      return button;
    }),
  );
  list.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
  $("profile-delete").disabled = view.profiles.length < 2;
}

function renderMods() {
  const list = $("mods");
  list.replaceChildren();
  const mods = view.mods;
  const active = mods.filter((m) => m.enabled).length;
  $("mods-summary").textContent = mods.length ? t("modsSummary", mods.length, active) : "";
  $("empty").hidden = mods.length > 0;

  mods.forEach((mod, index) => {
    const row = document.createElement("li");
    row.className = `mod${mod.enabled ? "" : " off"}`;

    const number = document.createElement("span");
    number.className = "mod-index";
    number.textContent = String(index + 1).padStart(2, "0");

    const toggle = document.createElement("button");
    toggle.className = "switch";
    toggle.setAttribute("role", "switch");
    toggle.setAttribute("aria-checked", String(mod.enabled));
    toggle.setAttribute("aria-label", t("toggleMod", mod.name));
    toggle.onclick = () => updateMods((list) => (list[index].enabled = !list[index].enabled));

    const info = document.createElement("div");
    info.style.minWidth = "0";
    const name = document.createElement("div");
    name.className = "mod-name";
    name.textContent = mod.name;
    name.title = mod.path;
    const meta = document.createElement("div");
    meta.className = "mod-meta";
    const count = textureCounts.get(mod.path);
    if (typeof count === "number") {
      meta.textContent = `${t("textures", count)} · ${formatSize(mod.size)}`;
    } else if (count && count !== "loading") {
      meta.textContent = t("unreadable");
      meta.title = errorText(count);
      meta.classList.add("error");
    } else {
      meta.textContent = `${t("analyzing")} · ${formatSize(mod.size)}`;
    }
    info.append(name, meta);

    const actions = document.createElement("div");
    actions.className = "mod-actions";
    actions.append(
      iconButton("▲", t("moveUp", mod.name), index === 0, () => updateMods((l) => swap(l, index, index - 1))),
      iconButton("▼", t("moveDown", mod.name), index === mods.length - 1, () =>
        updateMods((l) => swap(l, index, index + 1)),
      ),
      iconButton("✕", t("removeMod", mod.name), false, () => updateMods((l) => l.splice(index, 1)), true),
    );

    row.append(number, toggle, info, actions);
    list.append(row);

    if (!textureCounts.has(mod.path) && mod.size != null) inspect(mod.path);
  });
}

function iconButton(label, ariaLabel, disabled, onClick, danger = false) {
  const button = document.createElement("button");
  button.className = `icon-btn${danger ? " danger" : ""}`;
  button.textContent = label;
  button.title = ariaLabel;
  button.setAttribute("aria-label", ariaLabel);
  button.disabled = disabled;
  button.onclick = onClick;
  return button;
}

function swap(list, a, b) {
  [list[a], list[b]] = [list[b], list[a]];
}

async function inspect(path) {
  textureCounts.set(path, "loading");
  try {
    textureCounts.set(path, await invoke("inspect_mod", { path }));
  } catch (error) {
    textureCounts.set(path, error);
  }
  if (view) renderMods();
}

/** Applique `change` à une copie de la liste puis l'enregistre. */
function updateMods(change) {
  const mods = view.mods.map((m) => ({ path: m.path, enabled: m.enabled }));
  change(mods);
  call("set_mods", { mods });
}

// ---------------------------------------------------------------------------
// Profils

/** Mode du formulaire de nom : "new", "copy" ou "rename". */
let profileFormMode = null;

function openProfileForm(mode) {
  profileFormMode = mode;
  const input = $("profile-name");
  const current = profileLabel(view.profiles[view.active_profile]);
  input.value = mode === "rename" ? current : mode === "copy" ? t("profileCopyName", current) : "";
  input.placeholder = t(mode === "rename" ? "profileNewName" : "profileName");
  $("profile-form").hidden = false;
  $("profile-actions").hidden = true;
  input.focus();
  input.select();
}

function closeProfileForm() {
  profileFormMode = null;
  $("profile-form").hidden = true;
  $("profile-actions").hidden = false;
}

$("profile-new").onclick = () => openProfileForm("new");
$("profile-copy").onclick = () => openProfileForm("copy");
$("profile-rename").onclick = () => openProfileForm("rename");
$("profile-cancel").onclick = closeProfileForm;
$("profile-name").addEventListener("keydown", (event) => {
  if (event.key === "Escape") closeProfileForm();
});

$("profile-form").onsubmit = async (event) => {
  event.preventDefault();
  const name = storedProfileName($("profile-name").value);
  const result =
    profileFormMode === "rename"
      ? await call("rename_profile", { index: view.active_profile, name })
      : await call("create_profile", { name, copy: profileFormMode === "copy" });
  if (result) closeProfileForm();
};

$("profile-delete").onclick = async () => {
  const name = profileLabel(view.profiles[view.active_profile]);
  const confirmed = await dialog.ask(t("deleteText", name), {
    title: t("deleteTitle"),
    kind: "warning",
    okLabel: t("profileDelete"),
    cancelLabel: t("cancel"),
  });
  if (confirmed) call("delete_profile", { index: view.active_profile });
};

// ---------------------------------------------------------------------------
// Jeu, mods, lancement

async function pickGameDir() {
  const path = await dialog.open({ directory: true, title: t("pickGameTitle") });
  if (path) call("set_game_dir", { path });
}

async function findGame() {
  searchState = "searching";
  render(view);
  const result = await call("find_game");
  searchState = result && !result.game_dir ? "not-found" : null;
  if (view) render(view);
}

async function addMods(paths) {
  const accepted = paths.filter((p) => MOD_EXTENSIONS.some((ext) => p.toLowerCase().endsWith(ext)));
  if (accepted.length < paths.length) toast(t("onlyPacks"), true);
  if (accepted.length) {
    const before = view.mods.length;
    const result = await call("add_mods", { paths: accepted });
    if (result && !result.warnings.length) {
      const added = result.mods.length - before;
      toast(added ? t("added", added) : t("alreadyListed"));
    }
  }
}

$("pick-game").onclick = pickGameDir;
$("change-game").onclick = pickGameDir;

$("add-mods").onclick = async () => {
  const paths = await dialog.open({
    multiple: true,
    title: t("addModsTitle"),
    filters: [{ name: t("packsFilter"), extensions: ["tpf", "zip"] }],
  });
  if (paths) addMods(Array.isArray(paths) ? paths : [paths]);
};

$("toggle-dll").onclick = () => {
  const installed = view.dll === "installed" || view.dll === "outdated";
  call("set_dll_installed", { installed: !installed });
};

$("launch").onclick = async () => {
  const button = $("launch");
  button.disabled = true;
  const result = await call("launch_game");
  if (result) toast(t("launching"));
  setTimeout(() => (button.disabled = false), 4000);
};

$("language").append(
  ...LANGUAGES.map((code) => {
    const option = new Option(STRINGS[code].name, code);
    option.lang = code;
    return option;
  }),
);
$("language").onchange = (event) => {
  setLanguage(event.target.value);
  applyLanguage();
};

getCurrentWebview().onDragDropEvent(({ payload }) => {
  if (!view?.game_dir) return;
  if (payload.type === "enter" || payload.type === "over") {
    $("drop").hidden = false;
  } else {
    $("drop").hidden = true;
    if (payload.type === "drop") addMods(payload.paths);
  }
});

// ---------------------------------------------------------------------------

async function start() {
  applyLanguage();
  const state = await call("get_state");
  if (state && !state.game_dir) findGame();
}

start();
