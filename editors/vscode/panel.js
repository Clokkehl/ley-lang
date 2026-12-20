// The Ley control panel: buttons for every `ley` command, an output area, and the branch map (like Twine's story map).
// No build step and no npm packages. The map is drawn as SVG inside a webview.
const vscode = require("vscode");
const cp = require("child_process");
const fs = require("fs");
const path = require("path");

let current = null; // the open panel

function workspaceRoot() {
  const f = vscode.workspace.workspaceFolders;
  return f && f.length ? f[0].uri.fsPath : null;
}

// The project is the nearest folder (going up) that has a ley.toml, starting at the open file.
function findProject() {
  const set = vscode.workspace.getConfiguration("ley").get("project");
  const root = workspaceRoot();
  if (set) return path.isAbsolute(set) ? set : path.join(root || "", set);
  const ed = vscode.window.activeTextEditor;
  if (ed && ed.document.languageId === "ley") {
    let d = path.dirname(ed.document.uri.fsPath);
    while (true) {
      if (fs.existsSync(path.join(d, "ley.toml"))) return d;
      const up = path.dirname(d);
      if (up === d || (root && !d.startsWith(root))) break;
      d = up;
    }
    return path.dirname(ed.document.uri.fsPath);
  }
  return root;
}

function cliBase() {
  const root = workspaceRoot();
  const set = vscode.workspace.getConfiguration("ley").get("cli");
  if (set) {
    const parts = set.match(/(?:[^\s"]+|"[^"]*")+/g).map((s) => s.replace(/^"|"$/g, ""));
    return { cmd: parts[0], args: parts.slice(1), cwd: root };
  }
  const py = root && path.join(root, "proto", "ley.py");
  if (py && fs.existsSync(py)) return { cmd: vscode.workspace.getConfiguration("ley").get("python") || "python3", args: ["-I", py], cwd: root };
  return null;
}

function runLey(args, onDone) {
  const base = cliBase();
  if (!base) return onDone(2, "", "Could not find the ley tool. Set `ley.cli` in settings, or open the folder that has proto/ley.py.");
  const child = cp.spawn(base.cmd, base.args.concat(args), { cwd: base.cwd });
  let out = "", err = "";
  child.stdout.on("data", (d) => (out += d));
  child.stderr.on("data", (d) => (err += d));
  child.on("error", (e) => onDone(2, out, String(e.message)));
  child.on("close", (code) => onDone(code, out, err));
}

function post(msg) {
  if (current) current.webview.postMessage(msg);
}

function handle(msg) {
  const project = msg.project || findProject();
  const q = (s) => String(s);
  const done = (title) => (code, out, err) => post({ type: "output", title, code, text: (out + (err ? (out ? "\n" : "") + err : "")).trim() });
  switch (msg.type) {
    case "ready":
      post({ type: "project", project: project || "" });
      break;
    case "check":
      post({ type: "busy", title: "check" });
      runLey(["graph", project], (code, out, err) => {
        let text = "";
        try {
          const g = JSON.parse(out);
          text = g.warnings.length ? g.warnings.map((w) => `${w.code} line ${w.line}: ${w.message}`).join("\n") : "No problems found.";
        } catch (e) {
          text = (out + err).trim() || "Check failed.";
        }
        post({ type: "output", title: "check", code, text });
      });
      break;
    case "test":
      post({ type: "busy", title: "test" });
      runLey(["test", project, "--runs", q(msg.runs || 200)], done("test"));
      break;
    case "goal":
      post({ type: "busy", title: "goal test" });
      runLey(["test", project, "--goal", q(msg.goal), "--seeds", q(msg.seeds || 5)], done("goal test"));
      break;
    case "run": {
      post({ type: "busy", title: "run" });
      const a = ["run", project];
      if (msg.seed !== "" && msg.seed != null) a.push("--seed", q(msg.seed));
      if (msg.choices) a.push("--choices", q(msg.choices));
      runLey(a, done("run"));
      break;
    }
    case "format":
    case "fix": {
      post({ type: "busy", title: msg.type });
      const a = [msg.type, project];
      if (msg.check) a.push("--check");
      runLey(a, (code, out, err) => {
        done(msg.type + (msg.check ? " (check only)" : ""))(code, out, err);
      });
      break;
    }
    case "map":
      post({ type: "busy", title: "branch map" });
      runLey(["graph", project], (code, out, err) => {
        try {
          post({ type: "graph", graph: JSON.parse(out), root: workspaceRoot() || "" });
        } catch (e) {
          post({ type: "output", title: "branch map", code: code || 2, text: (out + err).trim() || "Could not build the map." });
        }
      });
      break;
    case "terminal":
      playInTerminal(project, msg);
      break;
    case "variables":
      post({ type: "busy", title: "variables" });
      runLey(["symbols", project, "--json"], (code, out, err) => {
        try {
          post({ type: "variables", rows: JSON.parse(out).variables });
        } catch (e) {
          post({ type: "output", title: "variables", code: code || 2, text: (out + err).trim() || "Could not list the variables." });
        }
      });
      break;
    case "rename":
      vscode.window.showInputBox({ prompt: `Rename the global variable \`${msg.name}\` everywhere in the project to:`, value: msg.name }).then((nn) => {
        if (!nn || nn === msg.name) return;
        runLey(["rename", project, msg.name, nn, "--json"], (code, out, err) => {
          let text = (out + err).trim();
          try {
            const r = JSON.parse(out);
            text = r.error ? "Not renamed: " + r.error : `Renamed \`${msg.name}\` to \`${nn}\` on ${r.changes.length} lines.`;
          } catch (e) {}
          post({ type: "output", title: "rename", code: 0, text });
          handle({ type: "variables", project });
        });
      });
      break;
    case "open": {
      const file = path.isAbsolute(msg.file) ? msg.file : path.join(workspaceRoot() || "", msg.file);
      vscode.workspace.openTextDocument(file).then((doc) =>
        vscode.window.showTextDocument(doc, { viewColumn: vscode.ViewColumn.One, selection: new vscode.Range(Math.max(0, msg.line - 1), 0, Math.max(0, msg.line - 1), 0) })
      );
      break;
    }
  }
}

// The Rust binary only plays games (`run`), so it is used for the player terminal when it has been built and the
// `ley.cli` setting is empty; test, graph, symbols and rename stay on the Python tool.
function playBase() {
  const root = workspaceRoot();
  if (!vscode.workspace.getConfiguration("ley").get("cli") && root) {
    const rust = path.join(root, "core", "target", "release", process.platform === "win32" ? "ley.exe" : "ley");
    if (fs.existsSync(rust)) return { cmd: rust, args: [], cwd: root };
  }
  return cliBase();
}

function playInTerminal(project, msg) {
  const base = playBase();
  if (!base) return vscode.window.showErrorMessage("Could not find the ley tool. Set `ley.cli` in settings.");
  const t = vscode.window.createTerminal({ name: "Ley", cwd: base.cwd });
  const quote = (s) => (/[\s"]/.test(s) ? `"${s.replace(/"/g, '\\"')}"` : s);
  const parts = [base.cmd, ...base.args, "run", project, "--play"];
  if (msg && msg.save) parts.push("--save", msg.save);
  if (msg && msg.load) parts.push("--load", msg.load);
  t.show();
  t.sendText(parts.map(quote).join(" "));
}

function openPanel(context, goMap) {
  if (current && current._ley) {
    current.reveal();
    if (goMap) post({ type: "gotoMap" });
    return;
  }
  const p = vscode.window.createWebviewPanel("leyPanel", "Ley", vscode.ViewColumn.Beside, { enableScripts: true, retainContextWhenHidden: true });
  p._ley = true;
  current = p;
  const nonce = Math.random().toString(36).slice(2) + Math.random().toString(36).slice(2);
  p.webview.html = html(nonce);
  p.webview.onDidReceiveMessage(handle, null, context.subscriptions);
  p.onDidDispose(() => (current = null), null, context.subscriptions);
  if (goMap) setTimeout(() => post({ type: "gotoMap" }), 300);
}

function register(context) {
  context.subscriptions.push(
    vscode.commands.registerCommand("ley.openPanel", () => openPanel(context, false)),
    vscode.commands.registerCommand("ley.branchMap", () => openPanel(context, true)),
    vscode.commands.registerCommand("ley.playTerminal", () => playInTerminal(findProject(), {}))
  );
  const bar = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 0);
  bar.text = "$(type-hierarchy) Ley";
  bar.tooltip = "Open the Ley control panel and branch map";
  bar.command = "ley.openPanel";
  bar.show();
  context.subscriptions.push(bar);
}

function html(nonce) {
  return `<!DOCTYPE html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-${nonce}';">
<style>
body{font-family:var(--vscode-font-family);color:var(--vscode-foreground);margin:0;padding:0;display:flex;flex-direction:column;height:100vh}
.bar{padding:8px;border-bottom:1px solid var(--vscode-panel-border);display:flex;flex-wrap:wrap;gap:6px;align-items:center}
.bar input{background:var(--vscode-input-background);color:var(--vscode-input-foreground);border:1px solid var(--vscode-input-border,#555);padding:3px 5px}
button{background:var(--vscode-button-background);color:var(--vscode-button-foreground);border:0;padding:4px 10px;cursor:pointer;border-radius:2px}
button.s{background:var(--vscode-button-secondaryBackground);color:var(--vscode-button-secondaryForeground)}
button:hover{opacity:.85}
.tabs{display:flex;border-bottom:1px solid var(--vscode-panel-border)}
.tab{padding:6px 14px;cursor:pointer;opacity:.7}.tab.on{opacity:1;border-bottom:2px solid var(--vscode-focusBorder)}
#out{white-space:pre-wrap;font-family:var(--vscode-editor-font-family);padding:10px;overflow:auto;flex:1;margin:0}
#mapwrap{flex:1;display:none;position:relative;overflow:hidden}
#svg{width:100%;height:100%;cursor:grab}
.leg{position:absolute;left:8px;top:8px;background:var(--vscode-editorWidget-background);border:1px solid var(--vscode-panel-border);padding:6px 8px;font-size:12px;border-radius:3px}
.leg label{display:block}
#warn{position:absolute;right:8px;bottom:8px;max-width:45%;max-height:35%;overflow:auto;background:var(--vscode-editorWidget-background);border:1px solid var(--vscode-panel-border);padding:6px 8px;font-size:12px;border-radius:3px;display:none}
#warn div{cursor:pointer;margin:2px 0}
.bad{color:var(--vscode-errorForeground)}
g.n rect,g.n polygon{stroke-width:1.5}
g.n text{pointer-events:none;font-size:12px;fill:var(--vscode-editor-foreground)}
</style></head><body>
<div class="bar">
 <input id="project" size="34" placeholder="project folder (blank = open file's project)">
 <button id="b-check">Check</button>
 <button id="b-map">Branch map</button>
 <span>seed <input id="seed" size="5"></span><button id="b-run">Run</button>
 <button id="b-play" class="s">Play in terminal</button>
 <span><input id="runs" size="4" value="200"> runs</span><button id="b-test">Test</button>
 <span>goal <input id="goal" size="14" placeholder="e.g. ending == &quot;win&quot;"></span><button id="b-goal">Find goal</button>
 <button id="b-fmt" class="s">Format</button><button id="b-fmtc" class="s">Format check</button>
 <button id="b-fix" class="s">Fix</button><button id="b-fixc" class="s">Fix check</button>
</div>
<div class="tabs"><div class="tab on" id="t-out">Output</div><div class="tab" id="t-map">Branch map</div><div class="tab" id="t-var">Variables</div></div>
<pre id="out">Pick a command above. Branch map shows how your scenes connect.</pre>
<div id="varwrap" style="display:none;flex:1;overflow:auto;padding:8px"><table id="vartable" style="border-collapse:collapse;width:100%"></table></div>
<div id="mapwrap"><svg id="svg"></svg>
 <div class="leg" id="leg"></div><div id="warn"></div></div>
<script nonce="${nonce}">
const vs = acquireVsCodeApi();
const $ = (i) => document.getElementById(i);
const proj = () => $("project").value.trim() || undefined;
const send = (m) => vs.postMessage(Object.assign({ project: proj() }, m));
function tab(which){ $("out").style.display = which==="out"?"block":"none"; $("mapwrap").style.display = which==="map"?"block":"none"; $("varwrap").style.display = which==="var"?"block":"none"; $("t-out").className="tab"+(which==="out"?" on":""); $("t-map").className="tab"+(which==="map"?" on":""); $("t-var").className="tab"+(which==="var"?" on":""); }
$("t-var").onclick=()=>{tab("var"); send({type:"variables"});};
let VARS=[], sortKey="name", sortDir=1;
function drawVars(){
 const rows=VARS.slice().sort((a,b)=>{const x=a[sortKey],y=b[sortKey]; return (x>y?1:x<y?-1:0)*sortDir;});
 const cols=[["name","Name"],["type","Type"],["value","Start"],["reads","Reads"],["changes","Changes"],["file","Declared"]];
 let h="<tr>"+cols.map(c=>"<th data-k='"+c[0]+"' style='text-align:left;cursor:pointer;padding:3px 8px;border-bottom:1px solid var(--vscode-panel-border)'>"+c[1]+(sortKey===c[0]?(sortDir>0?" ▲":" ▼"):"")+"</th>").join("")+"<th></th><th>Notes</th></tr>";
 rows.forEach((r,i)=>{ h+="<tr>"+["name","type","value","reads","changes"].map(k=>"<td style='padding:3px 8px'>"+esc(r[k])+"</td>").join("")+"<td style='padding:3px 8px'><a href='#' data-go='"+i+"'>"+esc(r.file+":"+r.line)+"</a></td><td><button class='s' data-ren='"+i+"'>Rename…</button></td><td class='"+(r.warnings.length?"bad":"")+"' style='padding:3px 8px'>"+esc(r.warnings.join("; "))+"</td></tr>"; });
 $("vartable").innerHTML=h; $("vartable").dataset.rows=JSON.stringify(rows.map(r=>[r.name,r.file,r.line]));
}
$("vartable").addEventListener("click",(e)=>{ const t=e.target; const rows=JSON.parse($("vartable").dataset.rows||"[]");
 if(t.dataset.k){ if(sortKey===t.dataset.k) sortDir=-sortDir; else {sortKey=t.dataset.k; sortDir=1;} drawVars(); }
 else if(t.dataset.go){ e.preventDefault(); const r=rows[+t.dataset.go]; send({type:"open",file:r[1],line:r[2]}); }
 else if(t.dataset.ren){ const r=rows[+t.dataset.ren]; send({type:"rename",name:r[0]}); } });
$("t-out").onclick=()=>tab("out"); $("t-map").onclick=()=>{tab("map"); if(!G) send({type:"map"});};
$("b-check").onclick=()=>{tab("out");send({type:"check"})};
$("b-map").onclick=()=>{tab("map");send({type:"map"})};
$("b-run").onclick=()=>{tab("out");send({type:"run",seed:$("seed").value.trim()})};
$("b-play").onclick=()=>send({type:"terminal"});
$("b-test").onclick=()=>{tab("out");send({type:"test",runs:$("runs").value})};
$("b-goal").onclick=()=>{tab("out");send({type:"goal",goal:$("goal").value})};
$("b-fmt").onclick=()=>{tab("out");send({type:"format"})};
$("b-fmtc").onclick=()=>{tab("out");send({type:"format",check:true})};
$("b-fix").onclick=()=>{tab("out");send({type:"fix"})};
$("b-fixc").onclick=()=>{tab("out");send({type:"fix",check:true})};
let G=null, ROOT="", pos={}, view={x:20,y:20,k:1}, show={call:true,force:true,fire:true,unlock:true}, hidden={};
const COL={call:"#4fa3ff",force:"#e5534b",fire:"#c58af9",unlock:"#57ab5a"};
window.addEventListener("message",(e)=>{
 const m=e.data;
 if(m.type==="project"){ if(!$("project").value) $("project").placeholder=m.project||$("project").placeholder; }
 else if(m.type==="busy"){ $("out").textContent="Running "+m.title+"…"; }
 else if(m.type==="output"){ tab("out"); $("out").textContent="$ ley "+m.title+(m.code?"   (exit "+m.code+")":"")+"\\n\\n"+m.text; $("out").className=m.code?"bad":""; }
 else if(m.type==="graph"){ G=m.graph; ROOT=m.root; layout(); draw(); tab("map"); }
 else if(m.type==="variables"){ VARS=m.rows; drawVars(); tab("var"); }
 else if(m.type==="gotoMap"){ tab("map"); send({type:"map"}); }
});
function esc(s){return String(s).replace(/[&<>"]/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;"}[c]));}
function layout(){
 const nodes=G.nodes.filter(n=>n.kind==="scene"||n.kind==="rule"); const ids=new Set(nodes.map(n=>n.id));
 const edges=G.edges.filter(e=>ids.has(e.from)&&ids.has(e.to)&&e.from!==e.to);
 const out={},inn={}; nodes.forEach(n=>{out[n.id]=[];inn[n.id]=0});
 edges.forEach(e=>{out[e.from].push(e.to); inn[e.to]++;});
 const layer={}; const state={};
 function dfs(id,d){ if(state[id]===1) return; if(state[id]===2 && layer[id]>=d) return; state[id]=1; layer[id]=Math.max(layer[id]||0,d); out[id].forEach(t=>{ if(state[t]!==1) dfs(t,d+1); }); state[id]=2; }
 const roots=nodes.filter(n=>!inn[n.id]); (roots.length?roots:nodes.slice(0,1)).forEach(n=>dfs(n.id,0));
 nodes.forEach(n=>{ if(layer[n.id]===undefined) dfs(n.id,0); });
 const cols={}; nodes.forEach(n=>{ (cols[layer[n.id]]=cols[layer[n.id]]||[]).push(n); });
 const saved=(vs.getState()||{}).pos||{};
 Object.keys(cols).forEach(c=>cols[c].forEach((n,i)=>{ pos[n.id]=saved[n.id]||{x:c*220, y:i*64}; }));
 G._n=nodes; G._e=edges;
 $("leg").innerHTML=Object.keys(COL).map(k=>'<label><input type="checkbox" data-k="'+k+'" '+(show[k]?"checked":"")+'><span style="color:'+COL[k]+'">━</span> '+k+'</label>').join("")+'<div style="opacity:.7;margin-top:4px">drag boxes · scroll to zoom · click to open</div><button class="s" id="relayout" style="margin-top:4px">Reset layout</button>';
 $("leg").querySelectorAll("input").forEach(i=>i.onchange=()=>{show[i.dataset.k]=i.checked;draw();});
 $("relayout").onclick=()=>{vs.setState({});pos={};layout();draw();};
 const w=G.warnings||[]; const wb=$("warn"); wb.style.display=w.length?"block":"none";
 wb.innerHTML="<b>"+w.length+" warning"+(w.length===1?"":"s")+"</b>"+w.map(x=>'<div data-f="'+esc(x.file||"")+'" data-l="'+x.line+'">'+esc(x.code)+" line "+x.line+": "+esc(x.message)+"</div>").join("");
}
function size(n){ return Math.max(90, n.name.length*7.5+24); }
function draw(){
 const svg=$("svg"); let h='<defs>'+Object.keys(COL).map(k=>'<marker id="a-'+k+'" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0L10 5L0 10z" fill="'+COL[k]+'"/></marker>').join("")+'</defs>';
 h+='<g id="vp" transform="translate('+view.x+','+view.y+') scale('+view.k+')">';
 const byId={}; G._n.forEach(n=>byId[n.id]=n);
 G._e.forEach((e,i)=>{ if(!show[e.kind]) return; const a=byId[e.from],b=byId[e.to],pa=pos[e.from],pb=pos[e.to]; const wa=size(a),wb=size(b);
  const x1=pa.x+wa, y1=pa.y+22, x2=pb.x, y2=pb.y+22; const back=x2<=x1;
  const d=back? "M"+(pa.x+wa/2)+" "+(pa.y+44)+" C "+(pa.x+wa/2)+" "+(pa.y+100)+" "+(pb.x+wb/2)+" "+(pb.y+100)+" "+(pb.x+wb/2)+" "+(pb.y+44)
              : "M"+x1+" "+y1+" C "+(x1+60)+" "+y1+" "+(x2-60)+" "+y2+" "+x2+" "+y2;
  const dash=e.certainty==="possible"?' stroke-dasharray="5 4"':'';
  h+='<path d="'+d+'" fill="none" stroke="'+COL[e.kind]+'" stroke-width="1.6"'+dash+' marker-end="url(#a-'+e.kind+')"><title>'+esc(e.kind+(e.via?" via "+e.via:"")+(e.event?" "+e.event:""))+'</title></path>'; });
 G._n.forEach(n=>{ const p=pos[n.id], w=size(n); const isR=n.kind==="rule";
  const fill=isR?"#5b3d8a":(n.ends_game?"#2f6f3e":(n.call_only?"#555":"#2b5b9a"));
  const shape=isR? '<polygon points="12,0 '+(w-12)+',0 '+w+',22 '+(w-12)+',44 12,44 0,22" fill="'+fill+'" stroke="#fff" stroke-opacity=".5"/>'
   : '<rect width="'+w+'" height="44" rx="6" fill="'+fill+'" stroke="#fff" stroke-opacity="'+(n.once?1:.4)+'"'+(n.trigger?' stroke-dasharray="4 3"':'')+'/>';
  const sub=isR?"rule":[n.has_hub?"hub":"",n.once?"once":"",n.trigger?"trigger":"",n.ends_game?"ends":"",n.call_only?"call only":""].filter(Boolean).join(" · ");
  h+='<g class="n" data-id="'+esc(n.id)+'" transform="translate('+p.x+','+p.y+')" style="cursor:pointer">'+shape+'<text x="'+w/2+'" y="19" text-anchor="middle" style="fill:#fff;font-weight:600">'+esc(n.name)+'</text><text x="'+w/2+'" y="34" text-anchor="middle" style="fill:#fff;opacity:.75;font-size:10px">'+esc(sub)+'</text><title>'+esc(n.id+(n.file?"  "+n.file+":"+n.line:""))+'</title></g>'; });
 svg.innerHTML=h+'</g>';
}
let drag=null, pan=null, moved=false;
$("svg").addEventListener("mousedown",(e)=>{ const g=e.target.closest("g.n"); moved=false;
 if(g){ const id=g.dataset.id; drag={id,sx:e.clientX,sy:e.clientY,ox:pos[id].x,oy:pos[id].y}; } else pan={sx:e.clientX,sy:e.clientY,ox:view.x,oy:view.y}; });
window.addEventListener("mousemove",(e)=>{
 if(drag){ moved=true; pos[drag.id]={x:drag.ox+(e.clientX-drag.sx)/view.k,y:drag.oy+(e.clientY-drag.sy)/view.k}; draw(); }
 else if(pan){ view.x=pan.ox+e.clientX-pan.sx; view.y=pan.oy+e.clientY-pan.sy; $("vp").setAttribute("transform","translate("+view.x+","+view.y+") scale("+view.k+")"); } });
window.addEventListener("mouseup",()=>{
 if(drag){ if(!moved){ const n=G._n.find(x=>x.id===drag.id); if(n&&n.file) send({type:"open",file:n.file,line:n.line}); } else vs.setState({pos}); }
 drag=null; pan=null; });
$("svg").addEventListener("wheel",(e)=>{ e.preventDefault(); const k=Math.max(.2,Math.min(3,view.k*(e.deltaY<0?1.1:.9))); const r=$("svg").getBoundingClientRect(); const mx=e.clientX-r.left,my=e.clientY-r.top;
 view.x=mx-(mx-view.x)*k/view.k; view.y=my-(my-view.y)*k/view.k; view.k=k; $("vp").setAttribute("transform","translate("+view.x+","+view.y+") scale("+view.k+")"); },{passive:false});
$("warn").addEventListener("click",(e)=>{ const d=e.target.closest("div[data-f]"); if(d&&d.dataset.f) send({type:"open",file:d.dataset.f,line:+d.dataset.l}); });
vs.postMessage({type:"ready"});
</script></body></html>`;
}

module.exports = { register };
