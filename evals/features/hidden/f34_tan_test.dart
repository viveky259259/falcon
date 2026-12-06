import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('tan 45', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_4', 'btn_5', 'btn_tan']), '1');
  });
  testWidgets('tan 90', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_9', 'btn_0', 'btn_tan']), 'Error');
  });
}
