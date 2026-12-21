const $ = (id) => document.getElementById(id);
let tables = [], current = "", plan = null, busy = false, ready = false;

async function api(route, value) {
  const response = await fetch(`/schema-api/${route}`, value === undefined ? {} : {
    method: "POST",
    headers: {"Content-Type": "application/json"},
    body: JSON.stringify(value),
  });
  const result = await response.json();
  if (!response.ok) throw new Error(result.error || "Publisher unavailable");
  return result;
}

function message(text, kind = "") {
  $("message").textContent = text;
  $("message").dataset.kind = kind;
}

async function perform(status, fn) {
  if (busy) return;
  busy = true;
  $("workspace").inert = true;
  $("unlock").inert = true;
  message(status);
  try { await fn(); }
  catch (error) { message(error.message, "error"); }
  finally {
    busy = false;
    $("workspace").inert = false;
    $("unlock").inert = false;
  }
}

function input(name, value = "") {
  const element = document.createElement("input");
  element.name = name;
  element.value = value;
  element.required = true;
  return element;
}
function label(name, element) {
  const wrapper = document.createElement("label");
  wrapper.append(name, element);
  return wrapper;
}
function select(name, choices, value) {
  const element = document.createElement("select");
  element.name = name;
  for (const [id, text] of choices) element.add(new Option(text, id));
  element.value = value;
  return element;
}
function field(name = "", kind = "text", role = "") {
  const group = document.createElement("fieldset");
  const key = input("key", name);
  key.pattern = "[a-z][a-z0-9_]{0,23}";
  const type = select("type", [["text", "Text"], ["u32", "u32"], ["u64", "u64"], ["bool", "Boolean"]], kind);
  const use = select("role", [["", "Extra field"], ["title", "Row title"], ["detail", "Row detail"], ["stock", "Stock quantity"]], role);
  const remove = document.createElement("button");
  remove.type = "button";
  remove.textContent = "Remove field";
  remove.onclick = () => { group.remove(); $("field").disabled = false; };
  group.append(label("Field identifier", key), label("Type", type), label("Builder role", use), remove);
  $("fields").append(group);
  $("field").disabled = $("fields").children.length >= 8;
}

function installed(next, selection = current) {
  tables = next;
  current = tables.some(table => table.name === selection) ? selection : (tables[0]?.name || "");
  $("tables").replaceChildren();
  for (const table of tables) {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = table.label;
    button.setAttribute("aria-pressed", table.name === current);
    button.onclick = () => installed(tables, table.name);
    $("tables").append(button);
  }
  const table = tables.find(table => table.name === current);
  $("values").replaceChildren();
  $("row").hidden = !table;
  $("widen").hidden = true;
  if (!table) {
    $("tables").textContent = "No native tables installed yet.";
    return;
  }
  const fields = table.fields.filter(field => field.type === "u32");
  const options = $("widen").elements.field;
  options.replaceChildren(...fields.map(field => new Option(field.name, field.name)));
  $("widen").hidden = !fields.length;
  for (const field of table.fields) {
    const element = field.type === "bool"
      ? select(field.name, [["false", "False"], ["true", "True"]], "false")
      : input(field.name);
    if (field.type === "text") element.required = field.role === "title";
    if (field.type.startsWith("u")) {
      element.inputMode = "numeric";
      element.pattern = "[0-9]{1,20}";
    }
    $("values").append(label(`${field.name} (${field.type})`, element));
  }
}

function dismiss() {
  plan = null;
  $("review").hidden = true;
}

async function review(body) {
  dismiss();
  const result = await api("review", body);
  plan = result.plan;
  $("summary").textContent = result.summary;
  $("rust").textContent = result.rust;
  $("copy").textContent = result.migration;
  $("migration").hidden = !result.migration;
  $("review").hidden = false;
  $("review").scrollIntoView({block: "start"});
  message("Built successfully. Nothing has been deployed yet.");
}

async function open() {
  const state = await api("state");
  ready = true;
  $("unlock").hidden = true;
  $("workspace").hidden = false;
  installed(state.tables);
}

field("name", "text", "title");
field("description", "text", "detail");
field("quantity", "u32", "stock");
$("field").onclick = () => field();
$("unlock").onsubmit = (event) => {
  event.preventDefault();
  perform("Unlocking…", async () => {
    await api("unlock", {code: $("unlock").elements.code.value});
    $("unlock").reset();
    await open();
    message("Publisher unlocked.");
  });
};
$("builder").onclick = () => perform("Preparing layout-admin session…", async () => {
  const session = await api("builder-session", {});
  localStorage.setItem(session.key, session.token);
  $("builder-link").hidden = false;
  message("Open the authorized Builder tab. An already-open reader stays read-only until reopened.");
});
$("create").onsubmit = (event) => {
  event.preventDefault();
  const form = event.currentTarget;
  perform("Compiling the proposed native table…", () => review({
    mode: "create", table: {
      name: form.elements.name.value, label: form.elements.label.value,
      fields: [...$("fields").children].map(group => Object.fromEntries(
        [["name", "key"], ["type", "type"], ["role", "role"]].map(
          ([key, name]) => [key, group.querySelector(`[name=${name}]`).value]
        )
      )),
    },
  }));
};
$("widen").onsubmit = (event) => {
  event.preventDefault();
  const field = event.currentTarget.elements.field.value;
  perform("Generating and compiling the migration…", () => review({mode: "widen", name: current, field}));
};
$("row").onsubmit = (event) => {
  event.preventDefault();
  const form = event.currentTarget;
  const table = tables.find(table => table.name === current);
  const values = table.fields.map(field => {
    const raw = form.elements.namedItem(field.name).value;
    return field.type === "bool" ? raw === "true" : raw;
  });
  perform("Adding row…", async () => {
    const result = await api("add", {name: table.name, values});
    form.reset();
    message(result.message);
  });
};
$("apply").onclick = () => perform("Publishing reviewed module…", async () => {
  const reviewed = plan;
  dismiss();
  const result = await api("apply", {plan: reviewed});
  installed(result.tables, result.name);
  message("Module published. The open Builder will discover its bindings.");
});
$("cancel").onclick = () => perform("Discarding review…", async () => {
  await api("discard", {plan});
  dismiss();
  message("Review discarded. Nothing was deployed.");
});
open().catch((error) => {
  if (!ready) $("unlock").hidden = false;
  message(error.message);
});
