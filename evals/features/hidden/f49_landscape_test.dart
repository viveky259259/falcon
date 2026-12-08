import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('landscape', (t) async {
    t.view.physicalSize = const Size(3200, 1600);
    t.view.devicePixelRatio = 2.0;
    addTearDown(t.view.reset);
    await t.pumpWidget(const CalcApp());
    await t.pumpAndSettle();
    await tapKey(t, 'btn_scientific');
    expect(t.takeException(), isNull);
    expect(find.byKey(const Key('btn_sin')).hitTestable(), findsOneWidget);
  });
}
