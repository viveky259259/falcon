import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('2^10', (t) async {
    expect(await run(t, ['btn_2', 'btn_power', 'btn_1', 'btn_0', 'btn_equals']), '1024');
  });
  testWidgets('9^0.5', (t) async {
    expect(await run(t, ['btn_9', 'btn_power', 'btn_0', 'btn_dot', 'btn_5', 'btn_equals']), '3');
  });
}
