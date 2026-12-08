import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('50 %', (t) async {
    expect(await run(t, ['btn_5', 'btn_0', 'btn_percent']), '0.5');
  });
  testWidgets('200 %', (t) async {
    expect(await run(t, ['btn_2', 'btn_0', 'btn_0', 'btn_percent']), '2');
  });
}
