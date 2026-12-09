// Needs a browser: the screen uses package:web. Run with
// `flutter test --platform chrome` (set CHROME_EXECUTABLE for another Chromium).
@TestOn('browser')
library;

import 'package:falcon_devtools_extension/src/session_client.dart';
import 'package:falcon_devtools_extension/src/sessions_screen.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

/// Counts scans; finds no servers, the common state when no agent runs.
class _CountingClient extends SessionClient {
  int discovers = 0;
  int reads = 0;

  @override
  Future<List<Uri>> discover() async {
    discovers += 1;
    return const [];
  }

  @override
  Future<List<SessionSummary>> sessions(List<Uri> servers) async {
    reads += 1;
    return const [];
  }
}

void main() {
  testWidgets('probes all ports every 4th tick, not on every 4 s tick', (
    tester,
  ) async {
    final client = _CountingClient();
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SessionsScreen(client: client, darkTheme: ValueNotifier(false)),
        ),
      ),
    );
    await tester.pump();
    expect(client.discovers, 1); // first look on open

    // 60 s of ticks: 15 refreshes, full port scans only on ticks 4, 8, 12.
    for (var i = 0; i < 15; i++) {
      await tester.pump(const Duration(seconds: 4));
    }
    expect(client.reads, 16);
    expect(client.discovers, 4);
    expect(find.text('No Falcon session server found'), findsOneWidget);

    await tester.pumpWidget(const SizedBox()); // disposes the poll timer
  });
}
