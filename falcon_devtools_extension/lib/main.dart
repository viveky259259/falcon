import 'package:devtools_extensions/devtools_extensions.dart';
import 'package:flutter/material.dart';

import 'src/sessions_screen.dart';

void main() => runApp(const FalconDevToolsExtension());

/// The Falcon tab in Flutter DevTools: every step an agent took through
/// falcon-mcp or the falcon CLI, with arguments, results, timing and
/// screenshots.
class FalconDevToolsExtension extends StatelessWidget {
  const FalconDevToolsExtension({super.key});

  @override
  Widget build(BuildContext context) {
    // config.yaml sets `requiresConnection: false`: recorded sessions are
    // useful without a running app (e.g. after a CI run).
    return const DevToolsExtension(child: SessionsScreen());
  }
}
