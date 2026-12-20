// Ley for VS Code: highlighting comes from syntaxes/ley.tmLanguage.json; this file adds error squiggles.
// It needs no build step and no npm packages. It runs the Ley checker on the text in the editor (through stdin, so
// unsaved changes are checked too) and turns `error -: line N: message` into a red underline on that line.
const vscode = require("vscode");
const cp = require("child_process");
const fs = require("fs");
const path = require("path");
const panel = require("./panel");
const refactor = require("./refactor");
const lintProject = require("./lint");

let diagnostics;
const timers = new Map();

function findChecker(folder) {
  const cfg = vscode.workspace.getConfiguration("ley");
  const set = cfg.get("checker");
  if (set) return { cmd: set, args: ["-"], cwd: folder };
  if (folder) {
    const rust = path.join(folder, "core", "target", "release", process.platform === "win32" ? "ley-check.exe" : "ley-check");
    if (fs.existsSync(rust)) return { cmd: rust, args: ["-"], cwd: folder };
    const py = path.join(folder, "tools", "check_grammar.py");
    if (fs.existsSync(py)) return { cmd: cfg.get("python") || "python3", args: ["-I", py, "-"], cwd: folder };
  }
  return null;
}

function check(doc) {
  if (doc.languageId !== "ley") return;
  const folder = (vscode.workspace.getWorkspaceFolder(doc.uri) || {}).uri;
  const checker = findChecker(folder && folder.fsPath);
  if (!checker) {
    diagnostics.set(doc.uri, []);
    return;
  }
  const child = cp.spawn(checker.cmd, checker.args, { cwd: checker.cwd });
  let out = "";
  child.stdout.on("data", (d) => (out += d));
  child.on("error", () => diagnostics.set(doc.uri, []));
  child.on("close", () => {
    const list = [];
    for (const line of out.split("\n")) {
      const m = /^error [^:]*: line (\d+): (.*)$/.exec(line);
      if (!m) continue;
      const n = Math.max(0, Math.min(parseInt(m[1], 10) - 1, doc.lineCount - 1));
      const range = doc.lineAt(n).range;
      const d = new vscode.Diagnostic(range, m[2], vscode.DiagnosticSeverity.Error);
      d.source = "ley";
      list.push(d);
    }
    diagnostics.set(doc.uri, list);
  });
  child.stdin.on("error", () => {});
  child.stdin.end(doc.getText());
}

function later(doc) {
  const key = doc.uri.toString();
  clearTimeout(timers.get(key));
  timers.set(key, setTimeout(() => check(doc), 250));
}

function activate(context) {
  diagnostics = vscode.languages.createDiagnosticCollection("ley");
  context.subscriptions.push(
    diagnostics,
    vscode.workspace.onDidOpenTextDocument(check),
    vscode.workspace.onDidSaveTextDocument(check),
    vscode.workspace.onDidChangeTextDocument((e) => {
      if (vscode.workspace.getConfiguration("ley").get("checkOnType")) later(e.document);
    }),
    vscode.workspace.onDidCloseTextDocument((d) => diagnostics.delete(d.uri)),
    vscode.commands.registerCommand("ley.checkNow", () => {
      const ed = vscode.window.activeTextEditor;
      if (ed) check(ed.document);
    })
  );
  panel.register(context);
  refactor.register(context);
  lintProject.register(context);
  vscode.workspace.textDocuments.forEach(check);
}

function deactivate() {}

module.exports = { activate, deactivate };
