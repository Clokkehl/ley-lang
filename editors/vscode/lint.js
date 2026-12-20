// Project-wide problems as squiggles: names that are not defined anywhere (typos), calls to scenes that do not exist,
// setup-table mistakes, and the scene-graph warnings. It runs `ley lint PROJECT --json` when a Ley file is opened or
// saved (it reads the files on disk, so it sees saved text; the live grammar check in extension.js covers typing).
const vscode = require("vscode");
const cp = require("child_process");
const path = require("path");
const { cli, projectOf } = require("./refactor");

let collection;
const shown = new Map(); // project -> the file paths it last put squiggles on
const timers = new Map();

function lint(file) {
  const c = cli();
  if (!c) return;
  const project = projectOf(file);
  const child = cp.spawn(c.cmd, c.args.concat(["lint", project, "--json"]), { cwd: c.cwd });
  let out = "";
  child.stdout.on("data", (d) => (out += d));
  child.on("error", () => {});
  child.on("close", () => {
    let problems = [];
    try { problems = JSON.parse(out).problems || []; } catch (e) { return; }
    for (const f of shown.get(project) || []) collection.delete(vscode.Uri.file(f));
    const byFile = new Map();
    for (const p of problems) {
      if (!p.file) continue;
      const full = path.join(project, p.file);
      const range = new vscode.Range(Math.max(0, p.line - 1), 0, Math.max(0, p.line - 1), 1000);
      const d = new vscode.Diagnostic(range, p.message, p.severity === "error" ? vscode.DiagnosticSeverity.Error : vscode.DiagnosticSeverity.Warning);
      d.source = "ley";
      d.code = p.code;
      if (!byFile.has(full)) byFile.set(full, []);
      byFile.get(full).push(d);
    }
    for (const [f, list] of byFile) collection.set(vscode.Uri.file(f), list);
    shown.set(project, [...byFile.keys()]);
  });
}

function relevant(doc) {
  return doc.languageId === "ley" || /[\\/]setup[\\/][^\\/]+\.(csv|toml)$/.test(doc.uri.fsPath);
}

function later(doc) {
  if (!relevant(doc)) return;
  const key = projectOf(doc.uri.fsPath);
  clearTimeout(timers.get(key));
  timers.set(key, setTimeout(() => lint(doc.uri.fsPath), 300));
}

function register(context) {
  collection = vscode.languages.createDiagnosticCollection("ley-project");
  context.subscriptions.push(
    collection,
    vscode.workspace.onDidOpenTextDocument(later),
    vscode.workspace.onDidSaveTextDocument(later),
    vscode.commands.registerCommand("ley.lintProject", () => {
      const ed = vscode.window.activeTextEditor;
      if (ed) lint(ed.document.uri.fsPath);
    })
  );
  vscode.workspace.textDocuments.forEach(later);
}

module.exports = { register };
