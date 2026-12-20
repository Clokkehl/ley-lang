// F2 rename for Ley global variables: asks `ley rename --dry-run --json` what would change, then hands VS Code a
// WorkspaceEdit so the rename shows up in the editor's own preview and undo history.
const vscode = require("vscode");
const cp = require("child_process");
const fs = require("fs");
const path = require("path");

function cli() {
  const folders = vscode.workspace.workspaceFolders;
  const root = folders && folders.length ? folders[0].uri.fsPath : null;
  const cfg = vscode.workspace.getConfiguration("ley");
  const set = cfg.get("cli");
  if (set) {
    const parts = set.match(/(?:[^\s"]+|"[^"]*")+/g).map((s) => s.replace(/^"|"$/g, ""));
    return { cmd: parts[0], args: parts.slice(1), cwd: root };
  }
  const py = root && path.join(root, "proto", "ley.py");
  if (py && fs.existsSync(py)) return { cmd: cfg.get("python") || "python3", args: ["-I", py], cwd: root };
  return null;
}

function projectOf(file) {
  let d = path.dirname(file);
  while (true) {
    if (fs.existsSync(path.join(d, "ley.toml"))) return d;
    const up = path.dirname(d);
    if (up === d) return path.dirname(file);
    d = up;
  }
}

function run(args) {
  return new Promise((resolve) => {
    const c = cli();
    if (!c) return resolve({ error: "Could not find the ley tool. Set `ley.cli` in settings." });
    const child = cp.spawn(c.cmd, c.args.concat(args), { cwd: c.cwd });
    let out = "";
    child.stdout.on("data", (d) => (out += d));
    child.on("error", (e) => resolve({ error: String(e.message) }));
    child.on("close", () => {
      try { resolve(JSON.parse(out)); } catch (e) { resolve({ error: out.trim() || "no answer from the ley tool" }); }
    });
  });
}

const provider = {
  prepareRename(doc, pos) {
    const r = doc.getWordRangeAtPosition(pos, /[A-Za-z_][A-Za-z0-9_]*/);
    if (!r) throw new Error("Put the cursor on a variable name.");
    return r;
  },
  async provideRenameEdits(doc, pos, newName) {
    const r = doc.getWordRangeAtPosition(pos, /[A-Za-z_][A-Za-z0-9_]*/);
    const old = doc.getText(r);
    const res = await run(["rename", projectOf(doc.uri.fsPath), old, newName, "--dry-run", "--json"]);
    if (res.error) throw new Error(res.error);
    const edit = new vscode.WorkspaceEdit();
    for (const c of res.changes) {
      const uri = vscode.Uri.file(c.path);
      edit.replace(uri, new vscode.Range(c.line - 1, 0, c.line - 1, c.old_line.length), c.new_line);
    }
    return edit;
  },
};

function register(context) {
  context.subscriptions.push(vscode.languages.registerRenameProvider({ language: "ley" }, provider));
}

module.exports = { register, cli, projectOf };
