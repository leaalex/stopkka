const home = document.querySelector("#home");
const apps = document.querySelector("#apps");
const editor = document.querySelector("#editor");
const editorForm = document.querySelector("#editor-form");
const editorTitle = document.querySelector("#editor-title");
const addButton = document.querySelector("#add-button");
const backButton = document.querySelector("#back");
const signOutButton = document.querySelector("#sign-out");
const removeButton = document.querySelector("#remove");
const saveButton = document.querySelector("#save");
const status = document.querySelector("#status");

let editingId = null;

function setStatus(message) {
  status.textContent = message;
}

async function invoke(command, args) {
  try {
    return await window.__TAURI__.core.invoke(command, args);
  } catch (error) {
    setStatus(typeof error === "string" ? error : "Не удалось выполнить команду");
    throw error;
  }
}

function field(name) {
  return editorForm.elements.namedItem(name);
}

function readForm() {
  return {
    name: field("name").value,
    url: field("url").value,
    width: Number(field("width").value),
    height: Number(field("height").value),
    zoom: Number(field("zoom").value),
    hideOnClose: field("hideOnClose").checked,
  };
}

function fillForm(entry) {
  field("name").value = entry?.name ?? "";
  field("url").value = entry?.url ?? "";
  field("width").value = entry?.width ?? 1280;
  field("height").value = entry?.height ?? 800;
  field("zoom").value = entry?.zoom ?? 1;
  field("hideOnClose").checked = entry?.hideOnClose ?? true;
}

function showHome() {
  editingId = null;
  home.hidden = false;
  editor.hidden = true;
  setStatus("");
}

function showEditor(entry) {
  editingId = entry?.id ?? null;
  const creating = editingId === null;
  editorTitle.textContent = creating ? "Новое приложение" : entry.name;
  saveButton.textContent = creating ? "Добавить" : "Сохранить";
  signOutButton.hidden = creating;
  removeButton.hidden = creating;
  fillForm(creating ? null : entry);
  home.hidden = true;
  editor.hidden = false;
  setStatus("");
  field("name").focus();
}

function render(list) {
  apps.replaceChildren();
  if (list.length === 0) {
    const empty = document.createElement("p");
    empty.className = "empty";
    empty.textContent = "Пока нет приложений";
    apps.append(empty);
    return;
  }

  for (const entry of list) {
    const row = document.createElement("div");
    row.className = "app";

    const open = document.createElement("button");
    open.type = "button";
    open.className = "launch";
    open.dataset.id = entry.id;
    const icon = document.createElement("img");
    icon.alt = "";
    const label = document.createElement("span");
    label.textContent = entry.name;
    open.append(icon, label);
    open.addEventListener("click", () => {
      setStatus("");
      invoke("open_app", { id: entry.id });
    });

    const settings = document.createElement("button");
    settings.type = "button";
    settings.className = "settings";
    settings.setAttribute("aria-label", "Настройка");
    settings.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M19.14 12.94c.04-.31.06-.63.06-.94s-.02-.63-.06-.94l2.03-1.58a.5.5 0 0 0 .12-.64l-1.92-3.32a.5.5 0 0 0-.6-.22l-2.39.96a7.1 7.1 0 0 0-1.63-.94l-.36-2.54a.5.5 0 0 0-.5-.42h-3.84a.5.5 0 0 0-.5.42l-.36 2.54c-.58.23-1.12.54-1.63.94l-2.39-.96a.5.5 0 0 0-.6.22L2.71 8.48a.5.5 0 0 0 .12.64l2.03 1.58c-.04.31-.06.63-.06.94s.02.63.06.94l-2.03 1.58a.5.5 0 0 0-.12.64l1.92 3.32c.13.23.4.32.64.22l2.39-.96c.5.4 1.05.72 1.63.94l.36 2.54c.05.24.26.42.5.42h3.84c.24 0 .45-.18.5-.42l.36-2.54c.58-.22 1.12-.54 1.63-.94l2.39.96c.24.1.51 0 .64-.22l1.92-3.32a.5.5 0 0 0-.12-.64l-2.03-1.58ZM12 15.5A3.5 3.5 0 1 1 12 8a3.5 3.5 0 0 1 0 7.5Z"/></svg>`;
    settings.addEventListener("click", () => showEditor(entry));

    row.append(open, settings);
    apps.append(row);
  }
}

function applyIcons(icons) {
  for (const item of icons) {
    if (!item.icon) continue;
    const image = document.querySelector(`.launch[data-id="${CSS.escape(item.id)}"] img`);
    if (!image) continue;
    image.src = item.icon;
  }
}

async function refresh() {
  render(await invoke("list_apps"));
  applyIcons(await invoke("app_icons"));
}

addButton.addEventListener("click", () => showEditor(null));
backButton.addEventListener("click", showHome);

editorForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  setStatus("");
  const next = readForm();
  if (editingId === null) {
    await invoke("add_app", next);
  } else {
    await invoke("update_app", { id: editingId, ...next });
  }
  await refresh();
  showHome();
});

signOutButton.addEventListener("click", async () => {
  if (editingId === null) return;
  setStatus("");
  await invoke("sign_out_app", { id: editingId });
  setStatus("Вход с этого сайта стёрт");
});

removeButton.addEventListener("click", async () => {
  if (editingId === null) return;
  setStatus("");
  await invoke("remove_app", { id: editingId });
  await refresh();
  showHome();
});

refresh();
