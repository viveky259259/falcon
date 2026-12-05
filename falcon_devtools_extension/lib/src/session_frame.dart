import 'package:flutter/widgets.dart';
import 'package:web/web.dart' as web;

/// Shows the Falcon session page (served by the session server) in an iframe.
///
/// The page is the same one `falcon x session report` writes, in live mode:
/// it polls the server and adds new tool calls as the agent makes them.
class SessionFrame extends StatelessWidget {
  const SessionFrame({super.key, required this.uri});

  final Uri uri;

  @override
  Widget build(BuildContext context) {
    return HtmlElementView.fromTagName(
      // A new key per URL recreates the iframe when the session or theme changes.
      key: ValueKey(uri.toString()),
      tagName: 'iframe',
      onElementCreated: (element) {
        final frame = element as web.HTMLIFrameElement;
        frame
          ..src = uri.toString()
          ..title = 'Falcon session'
          ..style.border = '0'
          ..style.width = '100%'
          ..style.height = '100%';
      },
    );
  }
}
