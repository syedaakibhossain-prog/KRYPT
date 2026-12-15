const vscode = require('vscode');
const cp = require('child_process');
const fs = require('fs');
const path = require('path');

let client = null;
let statusBar = null;
let output = null;

function quotePosix(arg) {
    return `'${String(arg).replace(/'/g, `'\\''`)}'`;
}

function toWslPath(winPath) {
    const m = /^([A-Za-z]):[\\/](.*)$/.exec(winPath);
    if (!m) return winPath.replace(/\\/g, '/');
    return `/mnt/${m[1].toLowerCase()}/${m[2].replace(/\\/g, '/')}`;
}

function toServerUri(docUri, isWsl) {
    const raw = docUri.toString();
    if (!isWsl) return raw;
    if (docUri.scheme === 'file') {
        const fsPath = docUri.fsPath;
        if (/^[A-Za-z]:[\\/]/.test(fsPath)) {
            return 'file://' + encodeURI(toWslPath(fsPath));
        }
    }
    return raw;
}

function toClientUri(serverUri, isWsl) {
    if (!isWsl || !serverUri.startsWith('file:///mnt/')) {
        return vscode.Uri.parse(serverUri);
    }
    try {
        const parsed = vscode.Uri.parse(serverUri);
        const m = /^\/mnt\/([a-z])\/(.*)$/i.exec(parsed.path);
        if (m) {
            return vscode.Uri.file(`${m[1].toUpperCase()}:/${m[2]}`);
        }
    } catch (_) {}
    return vscode.Uri.parse(serverUri);
}

function checkCmdExistsSync(cmd, args = ['--version']) {
    try {
        const r = cp.spawnSync(cmd, args, { encoding: 'utf8', timeout: 2500, windowsHide: true });
        return r.status === 0;
    } catch (_) {
        return false;
    }
}

function resolveKryptc() {
    const cfg = vscode.workspace.getConfiguration('krypt');
    const configured = (cfg.get('serverPath') || '').trim();
    const useWslFallback = cfg.get('useWslFallback', true);
    const isWin = process.platform === 'win32';
    const exeName = isWin ? 'kryptc.exe' : 'kryptc';

    if (configured) {
        if (configured.startsWith('wsl:')) {
            return { cmd: 'wsl', prefixArgs: [configured.slice(4)], isWsl: true, label: configured };
        }
        return { cmd: configured, prefixArgs: [], isWsl: false, label: configured };
    }

    const candidates = [];
    for (const folder of vscode.workspace.workspaceFolders || []) {
        candidates.push(path.join(folder.uri.fsPath, 'target', 'release', exeName));
        candidates.push(path.join(folder.uri.fsPath, 'target', 'debug', exeName));
    }
    const home = process.env.USERPROFILE || process.env.HOME || '';
    if (home) {
        candidates.push(path.join(home, '.krypt', 'bin', exeName));
        candidates.push(path.join(home, '.cargo', 'bin', exeName));
    }

    for (const cand of candidates) {
        if (fs.existsSync(cand)) {
            return { cmd: cand, prefixArgs: [], isWsl: false, label: cand };
        }
    }

    if (checkCmdExistsSync(exeName)) {
        return { cmd: exeName, prefixArgs: [], isWsl: false, label: exeName };
    }

    if (isWin && useWslFallback) {
        for (const folder of vscode.workspace.workspaceFolders || []) {
            for (const prof of ['release', 'debug']) {
                const wslBin = toWslPath(path.join(folder.uri.fsPath, 'target', prof, 'kryptc'));
                if (checkCmdExistsSync('wsl', ['bash', '-lc', `test -x ${quotePosix(wslBin)}`])) {
                    return {
                        cmd: 'wsl',
                        prefixArgs: [wslBin],
                        isWsl: true,
                        label: `wsl:${wslBin}`
                    };
                }
            }
        }
        if (checkCmdExistsSync('wsl', ['bash', '-lc', 'command -v kryptc >/dev/null 2>&1'])) {
            return { cmd: 'wsl', prefixArgs: ['kryptc'], isWsl: true, label: 'wsl:kryptc' };
        }
    }

    return null;
}

class KryptLspClient {
    constructor(resolved, diagCollection, out) {
        this.resolved = resolved;
        this.diags = diagCollection;
        this.out = out;
        this.proc = null;
        this.nextId = 1;
        this.pending = new Map();
        this.buffer = Buffer.alloc(0);
        this.ready = false;
        this.uriMap = new Map();
    }

    start() {
        const args = [...this.resolved.prefixArgs, 'lsp'];
        this.out.appendLine(`[krypt-lsp] starting: ${this.resolved.cmd} ${args.join(' ')}`);
        this.proc = cp.spawn(this.resolved.cmd, args, {
            stdio: ['pipe', 'pipe', 'pipe'],
            windowsHide: true
        });

        this.proc.stdout.on('data', (chunk) => this.onData(chunk));
        this.proc.stderr.on('data', (chunk) => {
            this.out.appendLine(`[stderr] ${chunk.toString('utf8').trimEnd()}`);
        });
        this.proc.on('exit', (code, sig) => {
            this.out.appendLine(`[krypt-lsp] exited (code=${code}, sig=${sig})`);
            this.ready = false;
            for (const [, p] of this.pending) {
                p.reject(new Error('Language server exited'));
            }
            this.pending.clear();
            updateStatus('$(warning) Krypt LSP stopped', 'Click to restart Krypt Language Server');
        });
        this.proc.on('error', (err) => {
            this.out.appendLine(`[krypt-lsp] spawn error: ${err.message}`);
            updateStatus('$(error) Krypt LSP error', err.message);
        });

        const rootUri = (vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0])
            ? toServerUri(vscode.workspace.workspaceFolders[0].uri, this.resolved.isWsl)
            : null;

        return this.sendRequest('initialize', {
            processId: process.pid,
            rootUri,
            capabilities: {
                textDocument: {
                    hover: { contentFormat: ['markdown', 'plaintext'] },
                    publishDiagnostics: {}
                }
            }
        }).then(() => {
            this.sendNotification('initialized', {});
            this.ready = true;
            updateStatus('$(check) Krypt', `Krypt LSP active (${this.resolved.label})`);
            for (const doc of vscode.workspace.textDocuments) {
                if (doc.languageId === 'krypt') {
                    this.didOpen(doc);
                }
            }
        });
    }

    stop() {
        if (!this.proc) return;
        try {
            this.sendNotification('exit', {});
        } catch (_) {}
        try {
            this.proc.kill();
        } catch (_) {}
        this.proc = null;
        this.ready = false;
    }

    writeMessage(obj) {
        if (!this.proc || !this.proc.stdin.writable) return;
        const json = JSON.stringify(obj);
        const payload = Buffer.from(json, 'utf8');
        const header = Buffer.from(`Content-Length: ${payload.length}\r\n\r\n`, 'ascii');
        this.proc.stdin.write(Buffer.concat([header, payload]));
    }

    sendRequest(method, params) {
        return new Promise((resolve, reject) => {
            if (!this.proc || !this.proc.stdin.writable) {
                reject(new Error('Krypt LSP not running'));
                return;
            }
            const id = this.nextId++;
            this.pending.set(id, { resolve, reject });
            this.writeMessage({ jsonrpc: '2.0', id, method, params });
        });
    }

    sendNotification(method, params) {
        this.writeMessage({ jsonrpc: '2.0', method, params });
    }

    onData(chunk) {
        this.buffer = Buffer.concat([this.buffer, chunk]);
        while (true) {
            const sepIdx = this.buffer.indexOf('\r\n\r\n');
            if (sepIdx === -1) break;
            const headerStr = this.buffer.slice(0, sepIdx).toString('ascii');
            const m = /Content-Length:\s*(\d+)/i.exec(headerStr);
            if (!m) {
                this.buffer = this.buffer.slice(sepIdx + 4);
                continue;
            }
            const len = parseInt(m[1], 10);
            const total = sepIdx + 4 + len;
            if (this.buffer.length < total) break;
            const body = this.buffer.slice(sepIdx + 4, total).toString('utf8');
            this.buffer = this.buffer.slice(total);
            this.handleMessage(body);
        }
    }

    handleMessage(raw) {
        let msg;
        try {
            msg = JSON.parse(raw);
        } catch (err) {
            this.out.appendLine(`[krypt-lsp] invalid JSON: ${err.message}`);
            return;
        }
        if (Object.prototype.hasOwnProperty.call(msg, 'id') && this.pending.has(msg.id)) {
            const { resolve, reject } = this.pending.get(msg.id);
            this.pending.delete(msg.id);
            if (msg.error) {
                reject(new Error(msg.error.message || 'LSP error'));
            } else {
                resolve(msg.result);
            }
            return;
        }
        if (msg.method === 'textDocument/publishDiagnostics' && msg.params) {
            const rawUri = msg.params.uri;
            const targetUri = this.uriMap.get(rawUri) || toClientUri(rawUri, this.resolved.isWsl);
            const list = (msg.params.diagnostics || []).map((d) => {
                const start = new vscode.Position(d.range.start.line, d.range.start.character);
                const end = new vscode.Position(d.range.end.line, d.range.end.character);
                const sev = d.severity === 2
                    ? vscode.DiagnosticSeverity.Warning
                    : vscode.DiagnosticSeverity.Error;
                const diag = new vscode.Diagnostic(new vscode.Range(start, end), d.message, sev);
                diag.source = d.source || 'kryptc';
                return diag;
            });
            this.diags.set(targetUri, list);
        }
    }

    didOpen(doc) {
        const uri = toServerUri(doc.uri, this.resolved.isWsl);
        this.uriMap.set(uri, doc.uri);
        this.sendNotification('textDocument/didOpen', {
            textDocument: {
                uri,
                languageId: 'krypt',
                version: doc.version,
                text: doc.getText()
            }
        });
    }

    didChange(doc) {
        const uri = toServerUri(doc.uri, this.resolved.isWsl);
        this.uriMap.set(uri, doc.uri);
        this.sendNotification('textDocument/didChange', {
            textDocument: { uri, version: doc.version },
            contentChanges: [{ text: doc.getText() }]
        });
    }

    didSave(doc) {
        const uri = toServerUri(doc.uri, this.resolved.isWsl);
        this.sendNotification('textDocument/didSave', {
            textDocument: { uri },
            text: doc.getText()
        });
    }

    didClose(doc) {
        const uri = toServerUri(doc.uri, this.resolved.isWsl);
        this.sendNotification('textDocument/didClose', {
            textDocument: { uri }
        });
        this.diags.delete(doc.uri);
    }

    async hover(doc, pos) {
        if (!this.ready) return null;
        const res = await this.sendRequest('textDocument/hover', {
            textDocument: { uri: toServerUri(doc.uri, this.resolved.isWsl) },
            position: { line: pos.line, character: pos.character }
        });
        if (!res || !res.contents) return null;
        const val = typeof res.contents === 'string' ? res.contents : res.contents.value;
        if (!val) return null;
        return new vscode.Hover(new vscode.MarkdownString(val));
    }

    async formatDocument(doc) {
        if (!this.ready) return null;
        const edits = await this.sendRequest('textDocument/formatting', {
            textDocument: { uri: toServerUri(doc.uri, this.resolved.isWsl) },
            options: { tabSize: 4, insertSpaces: true }
        });
        if (!Array.isArray(edits)) return null;
        return edits.map((e) => new vscode.TextEdit(
            new vscode.Range(
                new vscode.Position(e.range.start.line, e.range.start.character),
                new vscode.Position(e.range.end.line, e.range.end.character)
            ),
            e.newText
        ));
    }
}

function updateStatus(text, tooltip) {
    if (!statusBar) return;
    statusBar.text = text;
    statusBar.tooltip = tooltip;
    statusBar.show();
}

function runCliInTerminal(subcmd) {
    const editor = vscode.window.activeTextEditor;
    if (!editor || editor.document.languageId !== 'krypt') {
        vscode.window.showWarningMessage('Open a .kr file first.');
        return;
    }
    const resolved = resolveKryptc();
    if (!resolved) {
        vscode.window.showErrorMessage('Could not find kryptc executable. Configure "krypt.serverPath" in Settings.');
        return;
    }
    editor.document.save().then(() => {
        const fsPath = editor.document.uri.fsPath;
        const termName = `Krypt: ${subcmd}`;
        let term = vscode.window.terminals.find((t) => t.name === termName);
        if (!term) term = vscode.window.createTerminal(termName);
        term.show(true);

        if (resolved.isWsl) {
            const wslFile = toWslPath(fsPath);
            const bin = resolved.prefixArgs[0] || 'kryptc';
            const line = `wsl ${quotePosix(bin)} ${subcmd} ${quotePosix(wslFile)}`;
            term.sendText(line, true);
        } else {
            const cmdLine = process.platform === 'win32'
                ? `& "${resolved.cmd}" ${subcmd} "${fsPath}"`
                : `${quotePosix(resolved.cmd)} ${subcmd} ${quotePosix(fsPath)}`;
            term.sendText(cmdLine, true);
        }
    });
}

function startServer(diagCollection) {
    if (client) {
        client.stop();
        client = null;
    }
    const cfg = vscode.workspace.getConfiguration('krypt');
    if (!cfg.get('lsp.enabled', true)) {
        updateStatus('$(circle-slash) Krypt LSP off', 'LSP disabled by krypt.lsp.enabled');
        return;
    }
    const resolved = resolveKryptc();
    if (!resolved) {
        updateStatus('$(warning) Krypt (syntax only)', 'kryptc not found — set krypt.serverPath for live diagnostics & hover');
        output.appendLine('[krypt-lsp] kryptc binary not found; running with syntax highlighting only.');
        return;
    }
    client = new KryptLspClient(resolved, diagCollection, output);
    client.start().catch((err) => {
        output.appendLine(`[krypt-lsp] failed to start: ${err.message}`);
    });
}

function activate(context) {
    output = vscode.window.createOutputChannel('Krypt Language Server');
    const diagCollection = vscode.languages.createDiagnosticCollection('krypt');
    statusBar = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 100);
    statusBar.command = 'krypt.restartServer';

    context.subscriptions.push(output, diagCollection, statusBar);

    startServer(diagCollection);

    const pendingTimers = new Map();
    context.subscriptions.push(
        vscode.workspace.onDidOpenTextDocument((doc) => {
            if (doc.languageId === 'krypt' && client && client.ready) client.didOpen(doc);
        }),
        vscode.workspace.onDidChangeTextDocument((ev) => {
            if (ev.document.languageId !== 'krypt' || !client || !client.ready) return;
            const key = ev.document.uri.toString();
            if (pendingTimers.has(key)) clearTimeout(pendingTimers.get(key));
            pendingTimers.set(key, setTimeout(() => {
                pendingTimers.delete(key);
                if (client && client.ready) client.didChange(ev.document);
            }, 150));
        }),
        vscode.workspace.onDidSaveTextDocument((doc) => {
            if (doc.languageId === 'krypt' && client && client.ready) client.didSave(doc);
        }),
        vscode.workspace.onDidCloseTextDocument((doc) => {
            if (doc.languageId === 'krypt' && client) client.didClose(doc);
        }),
        vscode.languages.registerHoverProvider('krypt', {
            provideHover(doc, pos) {
                return client ? client.hover(doc, pos) : null;
            }
        }),
        vscode.languages.registerDocumentFormattingEditProvider('krypt', {
            provideDocumentFormattingEdits(doc) {
                return client ? client.formatDocument(doc) : null;
            }
        }),
        vscode.commands.registerCommand('krypt.runFile', () => runCliInTerminal('run')),
        vscode.commands.registerCommand('krypt.testFile', () => runCliInTerminal('test')),
        vscode.commands.registerCommand('krypt.checkFile', () => runCliInTerminal('check')),
        vscode.commands.registerCommand('krypt.formatFile', () => {
            vscode.commands.executeCommand('editor.action.formatDocument');
        }),
        vscode.commands.registerCommand('krypt.restartServer', () => startServer(diagCollection)),
        vscode.workspace.onDidChangeConfiguration((e) => {
            if (e.affectsConfiguration('krypt')) startServer(diagCollection);
        })
    );
}

function deactivate() {
    if (client) {
        client.stop();
        client = null;
    }
}

module.exports = { activate, deactivate };
