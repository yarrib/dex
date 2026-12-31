// The docs sandbox page. espal-core does the work; this draws the form and the panel.
import { zip } from "./zip.js";

let espal;

/** Create an element. Text is always set as text, never as HTML. */
function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

const LANGUAGES = {
  py: "python", toml: "ini", yml: "yaml", yaml: "yaml", json: "json", sql: "sql",
  sh: "bash", md: "markdown", ts: "typescript", js: "javascript", css: "css", html: "xml",
};

function code(text, language) {
  const block = el("code", { textContent: text, className: `language-${language}` });
  if (window.hljs?.getLanguage(language)) {
    (window.hljs.highlightElement ?? window.hljs.highlightBlock).call(window.hljs, block);
  }
  return el("pre", { tabIndex: 0 }, block);
}

function problemBox() {
  const box = el("p", { className: "problem", hidden: true });
  box.setAttribute("role", "alert");
  return box;
}

/** The panel that slides out with the project's files. */
function projectPanel() {
  const title = el("h2", { id: "project-name" });
  const download = el("button", { type: "button", className: "main", textContent: "Download .zip" });
  const close = el("button", { type: "button", textContent: "Close" });
  const tree = el("nav", { className: "tree" });
  tree.setAttribute("aria-label", "Project files");
  const view = el("div", { className: "view" });
  const next = el("p", { className: "next" });
  const panel = el("dialog", { className: "sandbox project-panel" },
    el("header", {}, title, download, close), el("div", { className: "browse" }, tree, view), next);
  panel.setAttribute("aria-labelledby", "project-name");
  document.body.append(panel);

  close.addEventListener("click", () => panel.close());
  // A click on the dialog itself, not its contents, is a click outside the panel.
  panel.addEventListener("click", (event) => {
    if (event.target === panel) panel.close();
  });

  function open(path, bytes, button) {
    tree.querySelector("[aria-current]")?.removeAttribute("aria-current");
    button.setAttribute("aria-current", "true");
    const text = new TextDecoder().decode(bytes);
    view.replaceChildren(el("p", { className: "path", textContent: path }),
      text ? code(text, LANGUAGES[path.split(".").pop()] ?? "plaintext")
        : el("p", { className: "path", textContent: "This file is empty." }));
  }

  return function show(name, files) {
    title.textContent = `${name}/`;
    next.replaceChildren("Unzip it and run ", el("code", { textContent: "git init" }),
      ". It's a full Espalier project, so ", el("code", { textContent: "espal update" }),
      " works on it later.");
    download.onclick = () => {
      const link = el("a", { href: URL.createObjectURL(zip(files, name)), download: `${name}.zip` });
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
    };

    // Turn paths into nested folders.
    const root = { folders: new Map(), files: [] };
    for (const path of Object.keys(files).sort()) {
      const parts = path.split("/");
      const file = parts.pop();
      let at = root;
      for (const part of parts) {
        if (!at.folders.has(part)) at.folders.set(part, { folders: new Map(), files: [] });
        at = at.folders.get(part);
      }
      at.files.push([file, path]);
    }
    const buttons = {};
    const draw = (node) => [
      ...[...node.folders].map(([folder, inside]) =>
        // Folders like .espal/ are for tools, so they start closed.
        el("details", { open: !folder.startsWith(".") },
          el("summary", { textContent: `${folder}/` }), ...draw(inside))),
      ...node.files.map(([file, path]) => {
        const button = el("button", { type: "button", textContent: file });
        button.addEventListener("click", () => open(path, files[path], button));
        buttons[path] = button;
        return button;
      }),
    ];
    tree.replaceChildren(...draw(root));
    const first = "README.md" in files ? "README.md" : Object.keys(buttons)[0];
    open(first, files[first], buttons[first]);
    panel.showModal();
  };
}

function tryTemplates(root) {
  const all = espal("templates").result;
  const asked = new URLSearchParams(location.search).get("template");
  const picker = el("select", {}, ...all.map((t) => el("option", { value: t.name, textContent: t.name })));
  picker.value = all.some((t) => t.name === asked) ? asked : "default";

  const about = el("p", { className: "about" });
  const questions = el("div", { className: "questions" });
  const problem = problemBox();
  const button = el("button", { type: "submit", className: "main" });
  const command = el("div");
  const form = el("form", {}, el("label", {}, el("span", { textContent: "Template" }), picker),
    about, questions, problem, button);
  root.replaceChildren(form, el("p", { textContent: "Or make it on your computer:" }), command);

  const show = projectPanel();
  let fields = [];
  let project = null;

  function field(v) {
    const start = v.required && v.default === null ? "demo" : v.default ?? "";
    let input;
    if (v.type === "bool") {
      input = el("input", { type: "checkbox", checked: start !== "false" });
    } else if (v.type === "choice") {
      input = el("select", {}, ...v.choices.map((c) => el("option", { value: c, textContent: c })));
      input.value = start || v.choices[0];
    } else {
      input = el("input", { type: "text", value: start });
    }
    const read = () => (v.type === "bool" ? input.checked : input.value);
    const prompt = el("span", { textContent: v.prompt });
    const label = v.type === "bool"
      ? el("label", { className: "check" }, input, prompt)
      : el("label", {}, prompt, input);
    input.addEventListener("input", update);
    questions.append(label);
    return { name: v.name, label, read, start: read() };
  }

  function update() {
    // A hidden question doesn't apply, so its answer is left out.
    const shown = fields.filter((f) => !f.label.hidden);
    const answers = Object.fromEntries(shown.map((f) => [f.name, f.read()]));
    try {
      const { result, files } = espal("new", picker.value, JSON.stringify(answers), "/project");
      project = { name: answers.project_name || picker.value, files };
      for (const f of fields) f.label.hidden = result.skipped.includes(f.name);
      problem.hidden = true;
      button.textContent = `See the project (${Object.keys(files).length} files)`;
    } catch (error) {
      project = null;
      problem.textContent = error.message;
      problem.hidden = false;
    }
    button.disabled = !project;
    if (project) showCommand(answers);
  }

  function showCommand(answers) {
    const changed = fields.filter((f) => f.name !== "project_name" && f.name in answers
      && (f.read() !== f.start || f.start === "demo"));
    let text = `espal init --template ${picker.value} --dir ${project.name}`;
    if (changed.length) {
      // JSON strings and booleans are also valid TOML.
      const saved = changed.map((f) => `${f.name} = ${JSON.stringify(f.read())}`).join("\n");
      text = `cat > answers.toml <<'EOF'\n[values]\n${saved}\nEOF\n${text} --answers answers.toml`;
    }
    command.replaceChildren(code(text, "bash"));
  }

  function choose() {
    about.textContent = all.find((t) => t.name === picker.value).description;
    questions.replaceChildren();
    fields = espal("variables", picker.value).result.map(field);
    update();
  }
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    if (project) show(project.name, project.files);
  });
  picker.addEventListener("change", choose);
  choose();
}

function writeTemplates(root) {
  const source = el("textarea", { rows: 14, spellcheck: false, value: `# {{ project_name }}

Loads {{ tables | length }} tables into \`{{ catalog }}\`.
{% for table in tables %}
- {{ catalog }}.raw.{{ table }}
{%- endfor %}
{% if include_ci %}
Every pull request is tested.
{% endif %}` });
  const values = el("textarea", { rows: 14, spellcheck: false, value: `project_name = "sales"
catalog = "dev"
tables = ["orders", "customers"]
include_ci = true` });
  const problem = problemBox();
  const output = el("div");
  const update = () => {
    try {
      output.replaceChildren(code(espal("render", source.value, values.value).result, "markdown"));
      problem.hidden = true;
    } catch (error) {
      problem.textContent = error.message;
      problem.hidden = false;
    }
  };
  source.addEventListener("input", update);
  values.addEventListener("input", update);
  root.replaceChildren(
    el("div", { className: "columns" },
      el("label", {}, el("span", { textContent: "Template (README.md.j2)" }), source),
      el("label", {}, el("span", { textContent: "Answers" }), values)),
    problem, el("p", { textContent: "Result:" }), output,
  );
  update();
}

const sandbox = document.getElementById("try-template");
const editor = document.getElementById("write-template");
try {
  ({ espal } = await import("./espal.js"));
  tryTemplates(sandbox);
  writeTemplates(editor);
  // The book turns pages on arrow keys, even while you type.
  for (const node of document.querySelectorAll(".sandbox")) {
    node.addEventListener("keydown", (event) => event.stopPropagation());
  }
} catch (error) {
  console.error(error);
  const text = "The sandbox couldn't start. It needs a recent browser with WebAssembly turned on.";
  sandbox.replaceChildren(el("p", { className: "problem", textContent: text }));
}
