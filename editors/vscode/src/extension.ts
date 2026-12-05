import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";
import {
  LanguageClient,
  LanguageClientOptions,
  ServerOptions,
  TransportKind,
} from "vscode-languageclient/node";
import { registerFalconChatParticipant } from "./chatParticipant";
import { buildHandleDiagnosticsMiddleware } from "./diagnosticsMiddleware";
import { ScoreLensProvider } from "./scoreLens";

// Server-side command ids sent with workspace/executeCommand. falcon-lsp
// 0.7.0 only understands these legacy ids; later servers advertise
// `falcon.server.*` but still accept them, so they work with every server.
//
// vscode-languageclient registers an editor command for every id a server
// advertises (0.7.0 advertises these two). The extension must therefore never
// register `falcon.fixAll` or `falcon.analyze` itself, or client start-up
// fails with "command already exists".
const SERVER_CMD_FIX_ALL = "falcon.fixAll";
const SERVER_CMD_ANALYZE = "falcon.analyze";

let client: LanguageClient | undefined;
let statusBarItem: vscode.StatusBarItem;
let outputChannel: vscode.OutputChannel;

export function activate(context: vscode.ExtensionContext) {
  outputChannel = vscode.window.createOutputChannel("Falcon");

  const config = vscode.workspace.getConfiguration("falcon");
  if (!config.get<boolean>("enable", true)) {
    outputChannel.appendLine("Falcon is disabled in settings.");
    return;
  }

  statusBarItem = vscode.window.createStatusBarItem(
    vscode.StatusBarAlignment.Left,
    -100
  );
  statusBarItem.command = "falcon.showOutput";
  context.subscriptions.push(statusBarItem);

  startServer(context);
  registerFalconChatParticipant(context, outputChannel);

  const scoreLensProvider = new ScoreLensProvider(context, outputChannel);
  context.subscriptions.push(
    vscode.languages.registerCodeLensProvider(
      { scheme: "file", language: "dart" },
      scoreLensProvider
    )
  );

  context.subscriptions.push(
    vscode.commands.registerCommand("falcon.analyzeWorkspace", () => {
      if (client) {
        client.sendRequest("workspace/executeCommand", {
          command: SERVER_CMD_ANALYZE,
        });
        vscode.window.showInformationMessage("Falcon: Re-analyzing workspace...");
      }
    })
  );

  context.subscriptions.push(
    vscode.commands.registerCommand("falcon.fixAllIssues", () => {
      if (client) {
        client.sendRequest("workspace/executeCommand", {
          command: SERVER_CMD_FIX_ALL,
        });
      }
    })
  );

  context.subscriptions.push(
    vscode.commands.registerCommand("falcon.quickFix", async () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor || editor.document.languageId !== "dart") {
        vscode.window.showInformationMessage("Falcon: Open a Dart file to apply a quick fix.");
        return;
      }

      const applied = await applyPreferredFalconFixes(
        editor.document,
        editor.selection
      );
      if (applied === 0) {
        vscode.window.showInformationMessage("Falcon: No safe quick fixes available here.");
      }
    })
  );

  context.subscriptions.push(
    vscode.commands.registerCommand("falcon.restart", async () => {
      if (client) {
        await client.stop();
      }
      startServer(context);
      vscode.window.showInformationMessage("Falcon: Language server restarted.");
    })
  );

  context.subscriptions.push(
    vscode.commands.registerCommand("falcon.showOutput", () => {
      outputChannel.show();
    })
  );

  if (config.get<boolean>("autoFixOnSave", false)) {
    context.subscriptions.push(
      vscode.workspace.onWillSaveTextDocument((event) => {
        if (event.document.languageId !== "dart") return;
        event.waitUntil(applyAutoFixes(event.document));
      })
    );
  }

  context.subscriptions.push(
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (e.affectsConfiguration("falcon")) {
        scoreLensProvider.refresh();
        if (client) {
          client.sendNotification("workspace/didChangeConfiguration", {
            settings: { falcon: vscode.workspace.getConfiguration("falcon") },
          });
        }
      }
    })
  );

  context.subscriptions.push(
    vscode.workspace.onDidSaveTextDocument((document) => {
      if (document.languageId === "dart") {
        scoreLensProvider.refresh();
      }
    })
  );
}

function startServer(context: vscode.ExtensionContext) {
  const config = vscode.workspace.getConfiguration("falcon");
  const serverPath = resolveFalconLspPath(context, config);

  const serverOptions: ServerOptions = {
    run: { command: serverPath, transport: TransportKind.stdio },
    debug: { command: serverPath, transport: TransportKind.stdio },
  };

  const clientOptions: LanguageClientOptions = {
    documentSelector: [{ scheme: "file", language: "dart" }],
    synchronize: {
      fileEvents: vscode.workspace.createFileSystemWatcher("**/*.dart"),
    },
    outputChannel,
    traceOutputChannel: outputChannel,
    initializationOptions: {
      settings: vscode.workspace.getConfiguration("falcon"),
    },
    middleware: {
      // Stamp every Falcon diagnostic with `source: "falcon"` and a
      // namespaced `code: "falcon/<rule-id>"`, then drop diagnostics on
      // lines already claimed by the Dart analyzer (Dart-Code) so the two
      // extensions coexist without duplicate squiggles. See
      // `diagnosticsMiddleware.ts` for the full contract.
      handleDiagnostics: buildHandleDiagnosticsMiddleware(),
    },
  };

  client = new LanguageClient(
    "falcon",
    "Falcon Language Server",
    serverOptions,
    clientOptions
  );

  client.onDidChangeState((event) => {
    if (event.newState === 1) {
      outputChannel.appendLine("Falcon LSP server starting...");
    } else if (event.newState === 2) {
      outputChannel.appendLine("Falcon LSP server running.");
      updateStatusBar();
    } else if (event.newState === 3) {
      outputChannel.appendLine("Falcon LSP server stopped.");
      statusBarItem.hide();
    }
  });

  client.start().then(() => {
    setupDiagnosticsListener();
  });

  context.subscriptions.push({
    dispose: () => {
      if (client) {
        client.stop();
      }
    },
  });
}

function resolveFalconLspPath(
  context: vscode.ExtensionContext,
  config: vscode.WorkspaceConfiguration
): string {
  const configured = config.get<string>("executablePath", "");
  if (configured) {
    return configured;
  }

  return (
    findExecutableOnPath("falcon-lsp") ??
    bundledFalconLspPath(context) ??
    "falcon-lsp"
  );
}

function bundledFalconLspPath(
  context: vscode.ExtensionContext
): string | undefined {
  const executable =
    process.platform === "win32" ? "falcon-lsp.exe" : "falcon-lsp";
  const platformArch = `${process.platform}-${process.arch}`;
  const candidate = context.asAbsolutePath(
    path.join("bin", platformArch, executable)
  );

  return isExecutableFile(candidate) ? candidate : undefined;
}

function findExecutableOnPath(command: string): string | undefined {
  const pathValue = process.env.PATH ?? "";
  const extensions =
    process.platform === "win32"
      ? (process.env.PATHEXT ?? ".EXE;.CMD;.BAT;.COM").split(";")
      : [""];

  for (const directory of pathValue.split(path.delimiter)) {
    if (!directory) continue;
    for (const extension of extensions) {
      const candidate = path.join(directory, command + extension.toLowerCase());
      if (isExecutableFile(candidate)) {
        return candidate;
      }
    }
  }

  return undefined;
}

function isExecutableFile(candidate: string): boolean {
  try {
    const stat = fs.statSync(candidate);
    return stat.isFile();
  } catch {
    return false;
  }
}

function setupDiagnosticsListener() {
  vscode.languages.onDidChangeDiagnostics(() => {
    updateStatusBar();
  });
}

function updateStatusBar() {
  const config = vscode.workspace.getConfiguration("falcon");
  if (!config.get<boolean>("showStatusBar", true)) {
    statusBarItem.hide();
    return;
  }

  let errors = 0;
  let warnings = 0;
  let infos = 0;

  for (const [_uri, diagnostics] of vscode.languages.getDiagnostics()) {
    for (const d of diagnostics) {
      if (d.source !== "falcon") continue;
      switch (d.severity) {
        case vscode.DiagnosticSeverity.Error:
          errors++;
          break;
        case vscode.DiagnosticSeverity.Warning:
          warnings++;
          break;
        case vscode.DiagnosticSeverity.Information:
        case vscode.DiagnosticSeverity.Hint:
          infos++;
          break;
      }
    }
  }

  const total = errors + warnings + infos;

  if (total === 0) {
    statusBarItem.text = "$(check) Falcon";
    statusBarItem.tooltip = "Falcon: No issues found";
    statusBarItem.backgroundColor = undefined;
  } else {
    const parts: string[] = [];
    if (errors > 0) parts.push(`$(error) ${errors}`);
    if (warnings > 0) parts.push(`$(warning) ${warnings}`);
    if (infos > 0) parts.push(`$(info) ${infos}`);

    statusBarItem.text = `Falcon: ${parts.join(" ")}`;
    statusBarItem.tooltip = `Falcon: ${errors} errors, ${warnings} warnings, ${infos} info`;

    if (errors > 0) {
      statusBarItem.backgroundColor = new vscode.ThemeColor(
        "statusBarItem.errorBackground"
      );
    } else if (warnings > 0) {
      statusBarItem.backgroundColor = new vscode.ThemeColor(
        "statusBarItem.warningBackground"
      );
    } else {
      statusBarItem.backgroundColor = undefined;
    }
  }

  statusBarItem.show();
}

async function applyAutoFixes(
  document: vscode.TextDocument
): Promise<vscode.TextEdit[]> {
  const diagnostics = vscode.languages.getDiagnostics(document.uri);
  const falconDiags = diagnostics.filter((d) => d.source === "falcon");

  if (falconDiags.length === 0) return [];

  const actions = await preferredFalconFixes(
    document,
    new vscode.Range(0, 0, document.lineCount, 0)
  );
  return actions.flatMap((action) => action.edit?.get(document.uri) ?? []);
}

async function applyPreferredFalconFixes(
  document: vscode.TextDocument,
  range: vscode.Range
): Promise<number> {
  const actions = await preferredFalconFixes(document, range);
  const action =
    actions.length === 1
      ? actions[0]
      : (
          await vscode.window.showQuickPick(
            actions.map((candidate) => ({
              label: candidate.title,
              description: "Falcon safe fix",
              action: candidate,
            })),
            {
              placeHolder: "Select a Falcon safe quick fix",
              matchOnDescription: true,
            }
          )
        )?.action;

  if (!action?.edit) {
    return 0;
  }

  const applied = await vscode.workspace.applyEdit(action.edit);
  if (applied) {
    await document.save();
  }

  return applied ? 1 : 0;
}

async function preferredFalconFixes(
  document: vscode.TextDocument,
  range: vscode.Range
): Promise<vscode.CodeAction[]> {
  const codeActions = await vscode.commands.executeCommand<vscode.CodeAction[]>(
    "vscode.executeCodeActionProvider",
    document.uri,
    range,
    vscode.CodeActionKind.QuickFix.value
  );

  if (!codeActions) return [];

  return codeActions.filter(
    (action) =>
      action.isPreferred &&
      action.edit &&
      (action.diagnostics ?? []).some((diagnostic) => diagnostic.source === "falcon")
  );
}

export function deactivate(): Thenable<void> | undefined {
  if (!client) {
    return undefined;
  }
  return client.stop();
}
